//! Slicing placed parts into .amprint layers: per layer the cut contours, a hatch fill
//! (even/odd rule) and then the contours; layer 0 is the first layer that cuts a part.

use crate::amprint::{Job, Rec, POWER_OFF, POWER_ON, TYPE_CONTOUR, TYPE_HATCH};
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

/// Height of the cut plane of global layer `k` (planes through the middle of each layer).
pub fn plane_z(k: i64, h: f64) -> f64 {
    (k as f64 + 0.5) * h
}

pub fn slice(parts: &[Mesh], s: &Settings, name: &str, cancel: &AtomicBool, progress: &mut dyn FnMut(f32)) -> Option<SliceResult> {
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
        let mut out: Vec<Vec<(usize, (Vec<Rec>, Vec<u16>, f64, f64))>> = Vec::new();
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
        let mut flat: Vec<(usize, (Vec<Rec>, Vec<u16>, f64, f64))> = out.into_iter().flatten().collect();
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
    let mut last: Option<P2> = None;
    let mut push = |p: P2, power: i32, speed: i32, typ: i32, part: u16, recs: &mut Vec<Rec>, owner: &mut Vec<u16>| {
        if let Some(l) = last {
            let d = ((p.0 - l.0).powi(2) + (p.1 - l.1).powi(2)).sqrt();
            if power == POWER_ON { burn += d } else { jump += d }
        }
        last = Some(p);
        recs.push(Rec { x: unit(p.0, s.origin_x_um), y: unit(p.1, s.origin_y_um), power, speed, typ });
        owner.push(part);
    };

    // Hatch: scan lines perpendicular to `nrm`, spaced on a global grid, filled even/odd.
    let ang = if layer % 2 == 0 { s.hatch_angle_even } else { s.hatch_angle_odd }.to_radians();
    let dir = (ang.cos(), ang.sin());
    let nrm = (-dir.1, dir.0);
    let sp = s.hatch_spacing.max(0.001);
    let mut lines: HashMap<i64, Vec<(f64, u16)>> = HashMap::new();
    for (part, lp) in loops {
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
            push(at(s1), POWER_ON, speed_n, TYPE_HATCH, part, &mut recs, &mut owner);
            first = false;
        }
    }
    for (part, lp) in loops {
        let sp0 = if first { speed_j } else { speed_n };
        first = false;
        push(lp[0], POWER_OFF, sp0, TYPE_CONTOUR, *part, &mut recs, &mut owner);
        for p in &lp[1..] {
            push(*p, POWER_ON, speed_n, TYPE_CONTOUR, *part, &mut recs, &mut owner);
        }
    }
    (recs, owner, burn, jump)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geom::{v3, M3};

    #[test]
    fn cube_slices_into_hatch_then_closed_contour() {
        let cube = crate::geom::cube(10.0).transformed(&M3::IDENTITY, v3(-5.0, -5.0, 3.0));
        let s = Settings::default();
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
        // 10 mm square at 0.128 mm spacing: about 110 hatch lines along the diagonal.
        let hatch_lines = l0[..first_contour].len() / 2;
        assert!((100..125).contains(&hatch_lines), "{hatch_lines}");
    }
}
