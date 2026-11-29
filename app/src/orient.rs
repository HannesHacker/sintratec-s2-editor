//! SLS auto-orientation: no supports, so it scores build height, large flat faces parallel to the
//! layers (warping), jumps of the cross-section area between layers and the staircase effect
//! (round bores parallel to Z score best). Lower score = better.

use crate::geom::{tri_normal, v3, Mesh, M3, V3};
use crate::settings::Settings;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct Orientation {
    pub rot: M3,
    pub score: f64,
    /// 0..100, 100 = best possible with the current weights.
    pub quality: f64,
    pub height: f64,
    pub terms: [f64; 4],
}

const LEVELS: usize = 32;

/// Up to 3 clearly different orientations, best first. None when cancelled.
pub fn orient(mesh: &Mesh, s: &Settings, cancel: &AtomicBool, progress: &mut dyn FnMut(f32)) -> Option<Vec<Orientation>> {
    let stride = (mesh.tris.len() / 20_000).max(1);
    let tris: Vec<_> = mesh.tris.iter().step_by(stride).copied().collect();
    let normals: Vec<(V3, f64)> = tris
        .iter()
        .map(|t| {
            let n = tri_normal(t);
            let a = n.len() * 0.5;
            (n.norm(), a)
        })
        .collect();
    let total_area: f64 = normals.iter().map(|n| n.1).sum::<f64>().max(1e-9);
    let (lo, hi) = mesh.bounds();
    let diag = (hi - lo).len().max(1e-9);

    // Planar regions ≈ faces of the hull/large flats: triangles grouped by (quantised) normal.
    let mut clusters: HashMap<(i32, i32, i32), (V3, f64)> = HashMap::new();
    for (n, a) in &normals {
        let k = ((n.x * 20.0).round() as i32, (n.y * 20.0).round() as i32, (n.z * 20.0).round() as i32);
        let e = clusters.entry(k).or_insert((V3::default(), 0.0));
        e.0 = e.0 + *n * *a;
        e.1 += a;
    }
    let mut regions: Vec<(V3, f64)> = clusters.into_values().map(|(n, a)| (n.norm(), a)).collect();
    regions.sort_by(|a, b| b.1.total_cmp(&a.1));
    let big: Vec<(V3, f64)> = regions.iter().copied().filter(|r| r.1 >= 0.05 * total_area).collect();

    // Candidates: the "down" direction. Largest planar regions face-down, plus a Fibonacci sphere.
    let mut cands: Vec<V3> = regions.iter().take(20).map(|r| r.0).collect();
    let n = s.orient_candidates.max(20.0) as usize;
    let golden = std::f64::consts::PI * (3.0 - 5f64.sqrt());
    for i in 0..n {
        let z = 1.0 - 2.0 * (i as f64 + 0.5) / n as f64;
        let r = (1.0 - z * z).sqrt();
        let a = golden * i as f64;
        cands.push(v3(r * a.cos(), r * a.sin(), z));
    }

    let w = s.weights();
    let tilt = s.warp_tilt_deg.max(1.0).to_radians();
    let mut scored: Vec<(f64, V3, [f64; 4], f64)> = Vec::with_capacity(cands.len());
    for (i, down) in cands.iter().enumerate() {
        if cancel.load(Ordering::Relaxed) {
            return None;
        }
        if i % 16 == 0 {
            progress(i as f32 / cands.len() as f32);
        }
        let up = -*down;
        let (mut tmin, mut tmax) = (f64::MAX, f64::MIN);
        for t in &tris {
            for p in t {
                let h = p.dot(up);
                tmin = tmin.min(h);
                tmax = tmax.max(h);
            }
        }
        let height = tmax - tmin;
        let flat: f64 = big
            .iter()
            .map(|(nr, a)| {
                let th = nr.dot(up).abs().min(1.0).acos();
                a / total_area * (1.0 - th / tilt).max(0.0)
            })
            .sum();
        let stairs: f64 = normals
            .iter()
            .map(|(nr, a)| {
                let c = nr.dot(up).abs().min(1.0);
                a * 2.0 * c * (1.0 - c * c).sqrt()
            })
            .sum::<f64>()
            / total_area;
        let jumps = section_jumps(&tris, up, tmin, tmax);
        let terms = [height / diag, flat, jumps, stairs];
        let score: f64 = terms.iter().zip(w).map(|(t, w)| t * w).sum();
        scored.push((score, *down, terms, height));
    }
    scored.sort_by(|a, b| a.0.total_cmp(&b.0));

    let mut picked: Vec<(f64, V3, [f64; 4], f64)> = Vec::new();
    for c in scored {
        if picked.iter().all(|p| p.1.dot(c.1) < (15f64).to_radians().cos()) {
            picked.push(c);
        }
        if picked.len() == 3 {
            break;
        }
    }
    let wsum: f64 = w.iter().sum::<f64>().max(1e-9);
    progress(1.0);
    Some(
        picked
            .into_iter()
            .map(|(score, down, terms, height)| {
                let r = M3::align(down, v3(0.0, 0.0, -1.0));
                let rot = M3::rot_z(-min_footprint_angle(mesh, &r)).mul(&r);
                Orientation { rot, score, quality: (100.0 * (1.0 - score / wsum)).clamp(0.0, 100.0), height, terms }
            })
            .collect(),
    )
}

/// Mean absolute change of the cross-section area between neighbouring levels, relative to the
/// largest section. Areas come straight from the oriented cut segments (no loop stitching).
fn section_jumps(tris: &[[V3; 3]], up: V3, tmin: f64, tmax: f64) -> f64 {
    let e1 = if up.x.abs() < 0.9 { v3(1.0, 0.0, 0.0) } else { v3(0.0, 1.0, 0.0) }.cross(up).norm();
    let e2 = up.cross(e1);
    let dz = (tmax - tmin) / LEVELS as f64;
    if dz <= 1e-9 {
        return 0.0;
    }
    let mut areas = [0.0f64; LEVELS];
    for t in tris {
        let h = [t[0].dot(up), t[1].dot(up), t[2].dot(up)];
        let lo = h[0].min(h[1]).min(h[2]);
        let hi = h[0].max(h[1]).max(h[2]);
        let k0 = (((lo - tmin) / dz - 0.5).ceil().max(0.0)) as usize;
        let k1 = (((hi - tmin) / dz - 0.5).floor().min(LEVELS as f64 - 1.0)) as isize;
        if (k1 as isize) < k0 as isize {
            continue;
        }
        let n = tri_normal(t);
        let d = n.cross(up);
        let dd = (d.dot(e1), d.dot(e2));
        for (k, area) in areas.iter_mut().enumerate().take(k1 as usize + 1).skip(k0) {
            let z = tmin + (k as f64 + 0.5) * dz;
            if let Some((p, q)) = cut(t, &h, z) {
                let (mut p, mut q) = ((p.dot(e1), p.dot(e2)), (q.dot(e1), q.dot(e2)));
                if (q.0 - p.0) * dd.0 + (q.1 - p.1) * dd.1 < 0.0 {
                    std::mem::swap(&mut p, &mut q);
                }
                *area += 0.5 * (p.0 * q.1 - q.0 * p.1);
            }
        }
    }
    let a: Vec<f64> = areas.iter().map(|a| a.abs()).collect();
    let max = a.iter().cloned().fold(0.0, f64::max);
    if max <= 1e-9 {
        return 0.0;
    }
    a.windows(2).map(|w| (w[1] - w[0]).abs()).sum::<f64>() / (LEVELS - 1) as f64 / max
}

/// Segment where the plane at height `z` cuts a triangle (heights `h` already computed).
pub fn cut(t: &[V3; 3], h: &[f64; 3], z: f64) -> Option<(V3, V3)> {
    let mut pts = [V3::default(); 2];
    let mut n = 0;
    for i in 0..3 {
        let j = (i + 1) % 3;
        let (a, b) = (h[i] - z, h[j] - z);
        if (a < 0.0) != (b < 0.0) {
            let f = a / (a - b);
            if n < 2 {
                pts[n] = t[i] + (t[j] - t[i]) * f;
            }
            n += 1;
        }
    }
    (n == 2).then_some((pts[0], pts[1]))
}

/// Z angle whose bounding rectangle of the projected part is smallest (rotating calipers on the 2D hull).
pub fn min_footprint_angle(mesh: &Mesh, r: &M3) -> f64 {
    let stride = (mesh.tris.len() / 3000).max(1);
    let pts: Vec<(f64, f64)> = mesh
        .tris
        .iter()
        .step_by(stride)
        .flat_map(|t| t.iter().map(|p| r.apply(*p)).map(|p| (p.x, p.y)).collect::<Vec<_>>())
        .collect();
    let hull = hull2d(pts);
    let mut best = (f64::MAX, 0.0);
    for i in 0..hull.len() {
        let (a, b) = (hull[i], hull[(i + 1) % hull.len()]);
        let phi = (b.1 - a.1).atan2(b.0 - a.0);
        let (s, c) = (-phi).sin_cos();
        let (mut x0, mut x1, mut y0, mut y1) = (f64::MAX, f64::MIN, f64::MAX, f64::MIN);
        for p in &hull {
            let (x, y) = (p.0 * c - p.1 * s, p.0 * s + p.1 * c);
            (x0, x1, y0, y1) = (x0.min(x), x1.max(x), y0.min(y), y1.max(y));
        }
        let area = (x1 - x0) * (y1 - y0);
        if area < best.0 {
            best = (area, phi);
        }
    }
    best.1
}

pub fn hull2d(mut p: Vec<(f64, f64)>) -> Vec<(f64, f64)> {
    p.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1)));
    p.dedup();
    if p.len() < 3 {
        return p;
    }
    let cross = |o: (f64, f64), a: (f64, f64), b: (f64, f64)| (a.0 - o.0) * (b.1 - o.1) - (a.1 - o.1) * (b.0 - o.0);
    let mut h: Vec<(f64, f64)> = Vec::new();
    for pass in 0..2 {
        let start = h.len();
        let iter: Box<dyn Iterator<Item = &(f64, f64)>> = if pass == 0 { Box::new(p.iter()) } else { Box::new(p.iter().rev()) };
        for &q in iter {
            while h.len() >= start + 2 && cross(h[h.len() - 2], h[h.len() - 1], q) <= 0.0 {
                h.pop();
            }
            h.push(q);
        }
        h.pop();
    }
    h
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geom::Mesh;

    #[test]
    fn flat_plate_is_tilted_in_quality_mode_and_flat_in_fast_mode() {
        // 80 × 80 × 2 mm plate.
        let c = crate::geom::cube(1.0);
        let plate = Mesh { tris: c.tris.iter().map(|t| t.map(|p| v3(p.x * 80.0, p.y * 80.0, p.z * 2.0))).collect() }.centered();
        let cancel = AtomicBool::new(false);
        let mut s = Settings::default();
        s.set_profile(crate::settings::OrientProfile::Fast);
        let fast = orient(&plate, &s, &cancel, &mut |_| {}).unwrap();
        assert!(fast[0].height < 5.0, "fast: {:?}", fast[0].height);
        s.set_profile(crate::settings::OrientProfile::Quality);
        let q = orient(&plate, &s, &cancel, &mut |_| {}).unwrap();
        assert!(q[0].height > 20.0, "quality keeps plate flat: {}", q[0].height);
        // Section area of a cube is constant: no jumps.
        let cube = crate::geom::cube(10.0).centered();
        let j = section_jumps(&cube.tris, v3(0.0, 0.0, 1.0), -5.0, 5.0);
        assert!(j < 1e-6, "{j}");
    }
}
