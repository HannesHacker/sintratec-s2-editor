//! Slicing placed parts into .amprint layers: per layer the cut contours, a hatch fill
//! (even/odd rule) and then the contours; layer 0 is the first layer that cuts a part.

use crate::amprint::{Job, Rec, POWER_OFF, TYPE_CONTOUR, TYPE_HATCH};
use crate::geom::{tri_normal, Mesh, V3};
use crate::orient::cut;
use crate::settings::Settings;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};

pub struct SliceResult {
    pub job: Job,
    /// Part (index into the sliced list) of every record, for "colour by part".
    pub owner: Vec<Vec<u16>>,
    /// Height of the cut plane of layer 0 in mm.
    pub z0: f64,
    pub layer_h: f64,
    pub burn_mm: f64,
}

type P2 = (f64, f64);

/// One sliced layer: laser records, part index per record, and two layer figures.
type LayerOut = (Vec<Rec>, Vec<u16>, f64, f64);

/// Height of the cut plane of global layer `k` (planes through the middle of each layer).
pub fn plane_z(k: i64, h: f64) -> f64 {
    (k as f64 + 0.5) * h
}

/// Shrink compensation: every part grows around its own centre in X/Y and from its bottom in Z,
/// so it stays where it was placed.
pub fn scale_part(m: &Mesh, s: &Settings) -> Mesh {
    if (s.scale_xy - 1.0).abs() < 1e-12 && (s.scale_z - 1.0).abs() < 1e-12 {
        return m.clone();
    }
    let (lo, hi) = m.bounds();
    let (cx, cy) = ((lo.x + hi.x) / 2.0, (lo.y + hi.y) / 2.0);
    let f = |p: V3| V3 { x: cx + (p.x - cx) * s.scale_xy, y: cy + (p.y - cy) * s.scale_xy, z: lo.z + (p.z - lo.z) * s.scale_z };
    Mesh { tris: m.tris.iter().map(|t| [f(t[0]), f(t[1]), f(t[2])]).collect() }
}

/// Shrink compensation around the bounding-box centre, for nesting the grown part (the placed
/// part then grows in place; the exact check afterwards uses `scale_part`).
pub fn scale_centered(m: &Mesh, s: &Settings) -> Mesh {
    if (s.scale_xy - 1.0).abs() < 1e-12 && (s.scale_z - 1.0).abs() < 1e-12 {
        return m.clone();
    }
    let (lo, hi) = m.bounds();
    let c = (lo + hi) * 0.5;
    let f = |p: V3| V3 { x: c.x + (p.x - c.x) * s.scale_xy, y: c.y + (p.y - c.y) * s.scale_xy, z: c.z + (p.z - c.z) * s.scale_z };
    Mesh { tris: m.tris.iter().map(|t| [f(t[0]), f(t[1]), f(t[2])]).collect() }
}

pub fn slice(parts: &[Mesh], s: &Settings, name: &str, cancel: &AtomicBool, progress: &mut dyn FnMut(f32)) -> Option<SliceResult> {
    let scaled: Vec<Mesh> = parts.iter().map(|m| scale_part(m, s)).collect();
    let parts = &scaled[..];
    let h = s.layer_thickness.max(0.005);
    let (mut zmin, mut zmax) = (f64::MAX, f64::MIN);
    for m in parts {
        let (lo, hi) = m.bounds();
        zmin = zmin.min(lo.z);
        zmax = zmax.max(hi.z);
    }
    let empty = || SliceResult {
        job: Job { name: name.into(), material_id: s.material_id as u32, layers: vec![] },
        owner: vec![],
        z0: 0.0,
        layer_h: h,
        burn_mm: 0.0,
    };
    if parts.is_empty() || zmin > zmax {
        return Some(empty());
    }
    let k0 = (zmin / h - 0.5).ceil() as i64;
    let k1 = (zmax / h - 0.5).floor() as i64;
    if k1 < k0 {
        return Some(empty());
    }
    let n = (k1 - k0 + 1) as usize;
    // Triangles bucketed by the layers they cross.
    let mut buckets: Vec<Vec<(u32, u32)>> = vec![Vec::new(); n];
    for (pi, m) in parts.iter().enumerate() {
        for (ti, t) in m.tris.iter().enumerate() {
            let lo = t[0].z.min(t[1].z).min(t[2].z);
            let hi = t[0].z.max(t[1].z).max(t[2].z);
            let a = ((lo / h - 0.5).ceil() as i64).max(k0);
            let b = ((hi / h - 0.5).floor() as i64).min(k1);
            for k in a..=b {
                buckets[(k - k0) as usize].push((pi as u32, ti as u32));
            }
        }
    }
    let threads = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4).min(16);
    let mut layers: Vec<(Vec<Rec>, Vec<u16>, f64, f64)> = Vec::with_capacity(n);
    let batch = (threads * 8).max(1);
    let mut start = 0;
    while start < n {
        if cancel.load(Ordering::Relaxed) {
            return None;
        }
        progress(start as f32 / n as f32);
        let end = (start + batch).min(n);
        let chunk: Vec<usize> = (start..end).collect();
        let per = chunk.len().div_ceil(threads);
        let mut out: Vec<Vec<(usize, LayerOut)>> = Vec::new();
        std::thread::scope(|sc| {
            let hs: Vec<_> = chunk
                .chunks(per.max(1))
                .map(|c| {
                    let buckets = &buckets;
                    sc.spawn(move || {
                        c.iter()
                            .map(|&li| {
                                let k = k0 + li as i64;
                                let segs = layer_segments(parts, &buckets[li], plane_z(k, h));
                                (li, layer_records(&segs, li, s))
                            })
                            .collect::<Vec<_>>()
                    })
                })
                .collect();
            for hnd in hs {
                out.push(hnd.join().unwrap_or_default());
            }
        });
        let mut flat: Vec<(usize, LayerOut)> = out.into_iter().flatten().collect();
        flat.sort_by_key(|x| x.0);
        layers.extend(flat.into_iter().map(|x| x.1));
        start = end;
    }
    // Drop leading/trailing layers without geometry (layer 0 = first layer that cuts a part).
    let first = layers.iter().position(|l| !l.0.is_empty()).unwrap_or(layers.len());
    let last = layers.iter().rposition(|l| !l.0.is_empty()).map(|i| i + 1).unwrap_or(first);
    let kept: Vec<_> = layers.drain(first..last).collect();
    let burn: f64 = kept.iter().map(|l| l.2).sum();
    progress(1.0);
    let (recs, owner): (Vec<Vec<Rec>>, Vec<Vec<u16>>) = kept.into_iter().map(|l| (l.0, l.1)).unzip();
    Some(SliceResult {
        job: Job { name: name.into(), material_id: s.material_id as u32, layers: recs },
        owner,
        z0: plane_z(k0 + first as i64, h),
        layer_h: h,
        burn_mm: burn,
    })
}

/// Closed loops (in mm) per part at height z.
fn layer_segments(parts: &[Mesh], tris: &[(u32, u32)], z: f64) -> Vec<(u16, Vec<P2>)> {
    let mut by_part: HashMap<u32, Vec<(P2, P2)>> = HashMap::new();
    for &(pi, ti) in tris {
        let t = &parts[pi as usize].tris[ti as usize];
        let hz = [t[0].z, t[1].z, t[2].z];
        if let Some((p, q)) = cut(t, &hz, z) {
            // Orient each segment so outer loops run counter-clockwise (normal × Z).
            let d = tri_normal(t).cross(V3 { x: 0.0, y: 0.0, z: 1.0 });
            let (p, q) = if (q.x - p.x) * d.x + (q.y - p.y) * d.y < 0.0 { (q, p) } else { (p, q) };
            by_part.entry(pi).or_default().push(((p.x, p.y), (q.x, q.y)));
        }
    }
    let mut out = Vec::new();
    let mut keys: Vec<u32> = by_part.keys().copied().collect();
    keys.sort();
    for pi in keys {
        for l in stitch(&by_part[&pi]) {
            out.push((pi as u16, l));
        }
    }
    out
}

fn stitch(segs: &[(P2, P2)]) -> Vec<Vec<P2>> {
    let q = |p: P2| ((p.0 * 1e4).round() as i64, (p.1 * 1e4).round() as i64);
    let mut starts: HashMap<(i64, i64), Vec<usize>> = HashMap::new();
    for (i, s) in segs.iter().enumerate() {
        starts.entry(q(s.0)).or_default().push(i);
    }
    let mut used = vec![false; segs.len()];
    let mut loops = Vec::new();
    for i in 0..segs.len() {
        if used[i] {
            continue;
        }
        used[i] = true;
        let mut lp = vec![segs[i].0, segs[i].1];
        let first = q(segs[i].0);
        let mut cur = segs[i].1;
        loop {
            if q(cur) == first {
                break;
            }
            let next = starts.get(&q(cur)).and_then(|v| v.iter().copied().find(|&j| !used[j]));
            match next {
                Some(j) => {
                    used[j] = true;
                    cur = segs[j].1;
                    lp.push(cur);
                }
                None => break, // open chain (mesh not watertight): kept as it is
            }
        }
        if lp.len() >= 3 {
            *lp.last_mut().unwrap() = lp[0]; // closed: last point = first point
            loops.push(lp);
        }
    }
    loops
}

/// Hatch first (type 200), then contours (type 300). Returns records, owners, burn and jump length.
fn layer_records(loops: &[(u16, Vec<P2>)], layer: usize, s: &Settings) -> (Vec<Rec>, Vec<u16>, f64, f64) {
    let mut recs = Vec::new();
    let mut owner = Vec::new();
    let (mut burn, mut jump) = (0.0, 0.0);
    if loops.is_empty() {
        return (recs, owner, 0.0, 0.0);
    }
    let unit = |v: f64, origin: f64| ((v * 1000.0 + origin) / s.scale_um_per_unit).round() as i32;
    let speed_n = s.speed_normal as i32;
    let speed_j = s.speed_jump as i32;
    let speed_c = s.contour_speed as i32;
    let hatch_p = s.hatch_power.round().clamp(0.0, 100.0) as i32;
    let contour_p = s.contour_power.round().clamp(0.0, 100.0) as i32;
    let mut last: Option<P2> = None;
    let mut push = |p: P2, power: i32, speed: i32, typ: i32, part: u16, recs: &mut Vec<Rec>, owner: &mut Vec<u16>| {
        if let Some(l) = last {
            let d = ((p.0 - l.0).powi(2) + (p.1 - l.1).powi(2)).sqrt();
            if power > 0 { burn += d } else { jump += d }
        }
        last = Some(p);
        recs.push(Rec { x: unit(p.0, s.origin_x_um), y: unit(p.1, s.origin_y_um), power, speed, typ });
        owner.push(part);
    };

    // Hatch: scan lines perpendicular to `nrm`, spaced on a global grid, filled even/odd.
    let ang = if layer.is_multiple_of(2) { s.hatch_angle_even } else { s.hatch_angle_odd }.to_radians();
    let dir = (ang.cos(), ang.sin());
    let nrm = (-dir.1, dir.0);
    let sp = s.hatch_spacing.max(0.001);
    let mut lines: HashMap<i64, Vec<(f64, u16)>> = HashMap::new();
    let hatch_loops = offset_all(loops, s.hatch_inset);
    for (part, lp) in &hatch_loops {
        for w in lp.windows(2) {
            let (a, b) = (w[0], w[1]);
            let (ca, cb) = (a.0 * nrm.0 + a.1 * nrm.1, b.0 * nrm.0 + b.1 * nrm.1);
            if (ca - cb).abs() < 1e-12 {
                continue;
            }
            let (lo, hi) = (ca.min(cb), ca.max(cb));
            let i0 = (lo / sp).ceil() as i64;
            let i1 = (hi / sp).ceil() as i64 - 1; // half-open [lo, hi) so shared vertices count once
            for i in i0..=i1 {
                let c = i as f64 * sp;
                let f = (c - ca) / (cb - ca);
                let p = (a.0 + (b.0 - a.0) * f, a.1 + (b.1 - a.1) * f);
                lines.entry(i).or_default().push((p.0 * dir.0 + p.1 * dir.1, *part));
            }
        }
    }
    let mut keys: Vec<i64> = lines.keys().copied().collect();
    keys.sort();
    let mut first = true;
    for (n, i) in keys.iter().enumerate() {
        let mut xs = lines.remove(i).unwrap();
        xs.sort_by(|a, b| a.0.total_cmp(&b.0));
        let c = *i as f64 * sp;
        let mut segs: Vec<(f64, f64, u16)> = xs.chunks(2).filter(|p| p.len() == 2).map(|p| (p[0].0, p[1].0, p[0].1)).collect();
        if n % 2 == 1 {
            // boustrophedon: every other scan line runs backwards
            segs.reverse();
            for sg in &mut segs {
                std::mem::swap(&mut sg.0, &mut sg.1);
            }
        }
        for (s0, s1, part) in segs {
            let at = |t: f64| (c * nrm.0 + t * dir.0, c * nrm.1 + t * dir.1);
            push(at(s0), POWER_OFF, speed_j, TYPE_HATCH, part, &mut recs, &mut owner);
            push(at(s1), hatch_p, speed_n, TYPE_HATCH, part, &mut recs, &mut owner);
            first = false;
        }
    }
    let mut offsets = vec![s.contour_offset_1];
    if s.contour2 {
        offsets.push(s.contour_offset_2);
    }
    for off in offsets {
        for (part, lp) in offset_all(loops, off) {
            let sp0 = if first { speed_j } else { speed_c };
            first = false;
            push(lp[0], POWER_OFF, sp0, TYPE_CONTOUR, part, &mut recs, &mut owner);
            for p in &lp[1..] {
                push(*p, contour_p, speed_c, TYPE_CONTOUR, part, &mut recs, &mut owner);
            }
        }
    }
    (recs, owner, burn, jump)
}

fn area(lp: &[P2]) -> f64 {
    lp.windows(2).map(|w| w[0].0 * w[1].1 - w[1].0 * w[0].1).sum::<f64>() / 2.0
}

fn inside(p: P2, lp: &[P2]) -> bool {
    let mut c = false;
    for w in lp.windows(2) {
        let (a, b) = (w[0], w[1]);
        if (a.1 > p.1) != (b.1 > p.1) && p.0 < a.0 + (b.0 - a.0) * (p.1 - a.1) / (b.1 - a.1) {
            c = !c;
        }
    }
    c
}

/// Offsets every loop into the material. Orientation is taken from nesting, not from the mesh:
/// a loop inside an even number of other loops of its part is an outline (made counter-
/// clockwise), otherwise a hole (made clockwise).
fn offset_all(loops: &[(u16, Vec<P2>)], d: f64) -> Vec<(u16, Vec<P2>)> {
    loops
        .iter()
        .enumerate()
        .filter_map(|(i, (part, lp))| {
            let depth = loops.iter().enumerate().filter(|(j, (q, other))| *j != i && q == part && inside(lp[0], other)).count();
            let want_ccw = depth % 2 == 0;
            let mut l = lp.clone();
            if (area(&l) > 0.0) != want_ccw {
                l.reverse();
            }
            offset_loop(&l, d).map(|l| (*part, l))
        })
        .collect()
}

/// Moves a closed loop `d` mm into the material (to the left of its direction: outer loops run
/// counter-clockwise, holes clockwise). Loops that vanish or turn inside out are dropped.
/// ponytail: miter offset per vertex, no self-intersection cleanup; fine for insets well below
/// the feature size (Central uses 0.13–0.45 mm).
pub fn offset_loop(lp: &[P2], d: f64) -> Option<Vec<P2>> {
    let mut pts: Vec<P2> = Vec::with_capacity(lp.len());
    for &p in lp {
        if pts.last().is_none_or(|q: &P2| (p.0 - q.0).hypot(p.1 - q.1) > 1e-6) {
            pts.push(p);
        }
    }
    if pts.len() > 1 && (pts[0].0 - pts[pts.len() - 1].0).hypot(pts[0].1 - pts[pts.len() - 1].1) <= 1e-6 {
        pts.pop();
    }
    // Drop collinear points (the cut of a triangulated face has many) and back-and-forth spikes.
    let mut changed = true;
    while changed && pts.len() >= 3 {
        changed = false;
        let mut i = 0;
        while i < pts.len() && pts.len() >= 3 {
            let n = pts.len();
            let (a, b, c) = (pts[(i + n - 1) % n], pts[i], pts[(i + 1) % n]);
            let cross = (b.0 - a.0) * (c.1 - b.1) - (b.1 - a.1) * (c.0 - b.0);
            let scale = (b.0 - a.0).hypot(b.1 - a.1) * (c.0 - b.0).hypot(c.1 - b.1);
            if cross.abs() <= 1e-9 * scale.max(1e-12) || (b.0 - a.0).hypot(b.1 - a.1) < 1e-4 {
                pts.remove(i);
                changed = true;
            } else {
                i += 1;
            }
        }
    }
    let n = pts.len();
    if n < 3 {
        return None;
    }
    if d.abs() < 1e-9 {
        let mut out = pts;
        out.push(out[0]);
        return Some(out);
    }
    let left = |a: P2, b: P2| {
        let (dx, dy) = (b.0 - a.0, b.1 - a.1);
        let l = dx.hypot(dy);
        (-dy / l, dx / l)
    };
    let mut out = Vec::with_capacity(n + 1);
    for i in 0..n {
        let (prev, cur, next) = (pts[(i + n - 1) % n], pts[i], pts[(i + 1) % n]);
        let (n1, n2) = (left(prev, cur), left(cur, next));
        let (mx, my) = (n1.0 + n2.0, n1.1 + n2.1);
        let ml = mx.hypot(my);
        let (mx, my) = if ml < 1e-9 { n1 } else { (mx / ml, my / ml) };
        let cos = (mx * n1.0 + my * n1.1).max(0.25); // limit spikes at sharp corners
        out.push((cur.0 + mx * d / cos, cur.1 + my * d / cos));
    }
    out.push(out[0]);
    let mut closed = pts.clone();
    closed.push(pts[0]);
    let (a0, a1) = (area(&closed), area(&out));
    // Into the material the signed area must fall (outer loops shrink, holes grow), and the
    // loop must keep its orientation.
    if a0.signum() != a1.signum() || (d > 0.0) != (a1 < a0) || a1.abs() < 1e-6 {
        return None;
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geom::{v3, M3};

    #[test]
    fn cube_slices_into_hatch_then_closed_contour() {
        let cube = crate::geom::cube(10.0).transformed(&M3::IDENTITY, v3(-5.0, -5.0, 3.0));
        let mut s = Settings::default();
        (s.scale_xy, s.scale_z) = (1.0, 1.0);
        let cancel = AtomicBool::new(false);
        let r = slice(&[cube], &s, "T", &cancel, &mut |_| {}).unwrap();
        assert_eq!(r.job.layers.len(), 100);
        assert!((r.z0 - 3.05).abs() < 1e-9);
        let l0 = &r.job.layers[0];
        let first_contour = l0.iter().position(|p| p.typ == TYPE_CONTOUR).unwrap();
        assert!(l0[..first_contour].iter().all(|p| p.typ == TYPE_HATCH));
        assert!(l0[first_contour..].iter().all(|p| p.typ == TYPE_CONTOUR));
        assert_eq!(l0[0].speed, 30_000_000);
        assert_eq!(l0[0].power, 0);
        let c = &l0[first_contour..];
        assert_eq!((c[0].x, c[0].y), (c[c.len() - 1].x, c[c.len() - 1].y));
        // Layer 0 hatches at 45°: dx == dy.
        assert!(((l0[1].x - l0[0].x).abs() - (l0[1].y - l0[0].y).abs()).abs() <= 1);
        assert!((l0[1].x - l0[0].x) * (l0[1].y - l0[0].y) > 0);
        // 10 mm square minus 0.25 mm inset at 0.130 mm spacing: about 105 lines along the diagonal.
        let hatch_lines = l0[..first_contour].len() / 2;
        assert!((95..115).contains(&hatch_lines), "{hatch_lines}");
        // Contour 0.19 mm inside the 10 mm square, hatch ends 0.25 mm inside.
        let max_c = c.iter().map(|p| p.x).max().unwrap();
        assert!((max_c - 4810).abs() <= 2, "{max_c}");
        let max_h = l0[..first_contour].iter().map(|p| p.x).max().unwrap();
        assert!(max_h <= 4750 + 2, "{max_h}");
    }

    #[test]
    fn shrink_scaling_and_profile_powers() {
        let cube = crate::geom::cube(10.0).transformed(&M3::IDENTITY, v3(-5.0, -5.0, 0.0));
        let mut s = Settings::default();
        crate::profiles::by_id(230125).unwrap().apply(&mut s); // UFD: 50 µm, contour 80 %
        let cancel = AtomicBool::new(false);
        let r = slice(&[cube], &s, "T", &cancel, &mut |_| {}).unwrap();
        // 10 mm × 1.020 at 0.05 mm layers = 204 layers.
        assert_eq!(r.job.layers.len(), 204);
        let l0 = &r.job.layers[0];
        assert!(l0.iter().any(|p| p.typ == TYPE_CONTOUR && p.power == 80 && p.speed == 4_800_000));
        assert!(l0.iter().any(|p| p.typ == TYPE_HATCH && p.power == 100 && p.speed == 7_000_000));
        // X/Y grows by 4.6 %: contour at 5.23 mm − 0.145 mm.
        let max_c = l0.iter().filter(|p| p.typ == TYPE_CONTOUR).map(|p| p.x).max().unwrap();
        assert!((max_c - 5085).abs() <= 3, "{max_c}");
    }

    #[test]
    fn offset_drops_tiny_loops_and_keeps_holes_apart() {
        let sq = |c: f64, ccw: bool| {
            let mut v = vec![(-c, -c), (c, -c), (c, c), (-c, c), (-c, -c)];
            if !ccw {
                v.reverse();
            }
            v
        };
        assert!(offset_loop(&sq(0.1, true), 0.2).is_none());
        let outer = offset_loop(&sq(5.0, true), 0.5).unwrap();
        assert!((area(&outer) - 81.0).abs() < 1e-6);
        // A hole (clockwise) grows when offset into the material.
        let hole = offset_loop(&sq(2.0, false), 0.5).unwrap();
        assert!((area(&hole) + 25.0).abs() < 1e-6);
    }
}
