//! 3D nesting in a cylindrical build volume (parts may float in the powder) and an exact
//! mesh-level check for collisions, too-small gaps and parts outside the volume.

use crate::geom::{tri_normal, v3, Mesh, Tri, M3, V3};
use crate::settings::{NestRotation, Settings};
use std::collections::HashMap;
use std::f64::consts::PI;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Instant;

#[derive(Clone)]
pub struct NestPart {
    pub id: usize,
    pub def: usize,
    pub mesh: Arc<Mesh>,
    pub rot: M3,
    pub pos: V3,
    pub locked: bool,
}

#[derive(Clone, Debug)]
pub struct Placement {
    pub id: usize,
    pub rot: M3,
    pub pos: V3,
}

#[derive(Clone, Debug, Default)]
pub struct NestResult {
    pub placed: Vec<Placement>,
    pub unplaced: Vec<usize>,
    pub height: f64,
    pub density: f64,
    pub tries: usize,
}

/// A part as columns of voxel bits along Z (already thickened by half the part gap).
struct Vox {
    rot: M3,
    /// Rotated-mesh coordinates of the corner of voxel (0,0,0).
    origin: V3,
    dims: (usize, usize, usize),
    cols: Vec<(usize, usize, Vec<u64>)>,
    top: f64, // rotated mesh max z − origin.z
}

struct Grid {
    v: f64,
    r: f64,
    n: usize,
    nz: usize,
    w: usize,
    bits: Vec<u64>,
}

impl Grid {
    fn new(s: &Settings) -> Grid {
        let v = s.voxel_size.max(0.1);
        let r = s.build_diameter / 2.0;
        let n = (s.build_diameter / v).ceil() as usize;
        let nz = (s.build_height / v).ceil() as usize;
        let w = nz.div_ceil(64);
        let mut g = Grid { v, r, n, nz, w, bits: vec![0; n * n * w] };
        let half = s.part_gap / 2.0;
        let rmax = r - s.wall_gap + half;
        let (zlo, zhi) = (s.floor_gap - half, s.build_height - s.top_gap + half);
        for i in 0..n {
            for j in 0..n {
                let (x, y) = (-r + (i as f64 + 0.5) * v, -r + (j as f64 + 0.5) * v);
                let outside = (x * x + y * y).sqrt() > rmax;
                let in_keepout = s.keepout_enabled && s.keepout_diameter > 0.0
                    // + half a voxel diagonal: cells are tested at their centre
                    && ((x - s.keepout_x).powi(2) + (y - s.keepout_y).powi(2)).sqrt() < s.keepout_diameter / 2.0 + half + v * 0.71;
                for k in 0..nz {
                    let z = (k as f64 + 0.5) * v;
                    let keep = in_keepout && z > s.keepout_z_from - half && z < s.keepout_z_to + half;
                    if outside || keep || z < zlo || z > zhi {
                        g.set(i, j, k);
                    }
                }
                for k in nz..w * 64 {
                    g.set(i, j, k);
                }
            }
        }
        g
    }
    fn col(&self, i: usize, j: usize) -> &[u64] {
        let o = (i * self.n + j) * self.w;
        &self.bits[o..o + self.w]
    }
    fn set(&mut self, i: usize, j: usize, k: usize) {
        let o = (i * self.n + j) * self.w;
        self.bits[o + k / 64] |= 1 << (k % 64);
    }
    fn overlaps(&self, p: &Vox, gi: usize, gj: usize, gk: usize) -> bool {
        if gi + p.dims.0 > self.n || gj + p.dims.1 > self.n || gk + p.dims.2 > self.nz {
            return true;
        }
        p.cols.iter().any(|(ci, cj, bits)| shifted_and(self.col(gi + ci, gj + cj), bits, gk))
    }
    fn place(&mut self, p: &Vox, gi: usize, gj: usize, gk: usize) {
        for (ci, cj, bits) in &p.cols {
            let o = ((gi + ci) * self.n + gj + cj) * self.w;
            or_shifted(&mut self.bits[o..o + self.w], bits, gk);
        }
    }
}

fn shifted_and(world: &[u64], bits: &[u64], shift: usize) -> bool {
    let (ws, bs) = (shift / 64, shift % 64);
    for (k, &b) in bits.iter().enumerate() {
        if b == 0 {
            continue;
        }
        let t = k + ws;
        if t < world.len() && world[t] & (b << bs) != 0 {
            return true;
        }
        if bs > 0 && t + 1 < world.len() && world[t + 1] & (b >> (64 - bs)) != 0 {
            return true;
        }
    }
    false
}

fn or_shifted(world: &mut [u64], bits: &[u64], shift: usize) {
    let (ws, bs) = (shift / 64, shift % 64);
    for (k, &b) in bits.iter().enumerate() {
        let t = k + ws;
        if t < world.len() {
            world[t] |= b << bs;
        }
        if bs > 0 && t + 1 < world.len() {
            world[t + 1] |= b >> (64 - bs);
        }
    }
}

fn voxelize(mesh: &Mesh, rot: M3, s: &Settings) -> Vox {
    let v = s.voxel_size.max(0.1);
    let tris: Vec<Tri> = mesh.tris.iter().map(|t| t.map(|p| rot.apply(p))).collect();
    let m = Mesh { tris };
    let (lo, hi) = m.bounds();
    let rv = s.part_gap / 2.0 / v;
    let pad = rv.ceil() as usize + 1;
    let origin = lo - v3(pad as f64, pad as f64, pad as f64) * v;
    let dims = (
        ((hi.x - lo.x) / v).ceil() as usize + 2 * pad,
        ((hi.y - lo.y) / v).ceil() as usize + 2 * pad,
        ((hi.z - lo.z) / v).ceil() as usize + 2 * pad,
    );
    let w = dims.2.div_ceil(64).max(1);
    let mut grid = vec![0u64; dims.0 * dims.1 * w];
    let idx = |i: usize, j: usize| (i * dims.1 + j) * w;
    let cell = |p: V3| {
        (
            (((p.x - origin.x) / v) as usize).min(dims.0 - 1),
            (((p.y - origin.y) / v) as usize).min(dims.1 - 1),
            (((p.z - origin.z) / v) as usize).min(dims.2 - 1),
        )
    };
    // Bin triangles by the XY columns they cover, then fill between ray hits (parity).
    let mut bins: Vec<Vec<u32>> = vec![Vec::new(); dims.0 * dims.1];
    for (n, t) in m.tris.iter().enumerate() {
        let a = cell(t[0].min(t[1]).min(t[2]));
        let b = cell(t[0].max(t[1]).max(t[2]));
        for i in a.0..=b.0 {
            for j in a.1..=b.1 {
                bins[i * dims.1 + j].push(n as u32);
            }
        }
        // Surface samples keep walls thinner than a voxel.
        for p in [t[0], t[1], t[2], (t[0] + t[1] + t[2]) * (1.0 / 3.0)] {
            let c = cell(p);
            grid[idx(c.0, c.1) + c.2 / 64] |= 1 << (c.2 % 64);
        }
    }
    let mut hits = Vec::new();
    for i in 0..dims.0 {
        for j in 0..dims.1 {
            let (x, y) = (origin.x + (i as f64 + 0.5) * v + 1.3e-5, origin.y + (j as f64 + 0.5) * v + 0.7e-5);
            hits.clear();
            for &n in &bins[i * dims.1 + j] {
                if let Some(z) = vertical_hit(&m.tris[n as usize], x, y) {
                    hits.push(z);
                }
            }
            hits.sort_by(|a, b| a.total_cmp(b));
            for pair in hits.chunks(2) {
                if let [z0, z1] = pair {
                    let k0 = ((z0 - origin.z) / v - 0.5).ceil().max(0.0) as usize;
                    let k1 = (((z1 - origin.z) / v - 0.5).floor().max(-1.0) as isize).min(dims.2 as isize - 1);
                    for k in k0 as isize..=k1 {
                        let k = k as usize;
                        grid[idx(i, j) + k / 64] |= 1 << (k % 64);
                    }
                }
            }
        }
    }
    // Thicken by half the part gap (sphere): neighbour columns, smeared along Z.
    let r = rv.ceil() as isize;
    let mut out = vec![0u64; grid.len()];
    for i in 0..dims.0 {
        for j in 0..dims.1 {
            let src = &grid[idx(i, j)..idx(i, j) + w];
            if src.iter().all(|b| *b == 0) {
                continue;
            }
            for di in -r..=r {
                for dj in -r..=r {
                    let d2 = (di * di + dj * dj) as f64;
                    if d2 > rv * rv + 1e-9 {
                        continue;
                    }
                    let (ti, tj) = (i as isize + di, j as isize + dj);
                    if ti < 0 || tj < 0 || ti >= dims.0 as isize || tj >= dims.1 as isize {
                        continue;
                    }
                    let dz = (rv * rv - d2).sqrt().floor() as usize;
                    let o = idx(ti as usize, tj as usize);
                    for sft in 0..=dz {
                        for (k, &b) in src.iter().enumerate() {
                            // up
                            let (ws, bs) = (sft / 64, sft % 64);
                            if k + ws < w {
                                out[o + k + ws] |= b << bs;
                            }
                            if bs > 0 && k + ws + 1 < w {
                                out[o + k + ws + 1] |= b >> (64 - bs);
                            }
                            // down
                            if k >= ws {
                                out[o + k - ws] |= b >> bs;
                            }
                            if bs > 0 && k > ws {
                                out[o + k - ws - 1] |= b << (64 - bs);
                            }
                        }
                    }
                }
            }
        }
    }
    let cols = (0..dims.0)
        .flat_map(|i| (0..dims.1).map(move |j| (i, j)))
        .filter_map(|(i, j)| {
            let c = out[idx(i, j)..idx(i, j) + w].to_vec();
            c.iter().any(|b| *b != 0).then_some((i, j, c))
        })
        .collect();
    Vox { rot, origin, dims, cols, top: hi.z - origin.z }
}

fn vertical_hit(t: &Tri, x: f64, y: f64) -> Option<f64> {
    let (a, b, c) = (t[0], t[1], t[2]);
    let d = (b.y - c.y) * (a.x - c.x) + (c.x - b.x) * (a.y - c.y);
    if d.abs() < 1e-14 {
        return None;
    }
    let l1 = ((b.y - c.y) * (x - c.x) + (c.x - b.x) * (y - c.y)) / d;
    let l2 = ((c.y - a.y) * (x - c.x) + (a.x - c.x) * (y - c.y)) / d;
    let l3 = 1.0 - l1 - l2;
    (l1 >= 0.0 && l2 >= 0.0 && l3 >= 0.0).then_some(l1 * a.z + l2 * b.z + l3 * c.z)
}

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn below(&mut self, n: usize) -> usize {
        (self.next() % n.max(1) as u64) as usize
    }
}

fn rot_key(def: usize, m: &M3) -> (usize, [i64; 9]) {
    let mut k = [0i64; 9];
    for (n, v) in m.0.iter().flatten().enumerate() {
        k[n] = (v * 1e6).round() as i64;
    }
    (def, k)
}

/// Greedy "largest volume first, lowest Z, then closest to the centre" with several Z angles,
/// improved by random restarts until the time limit. None when cancelled.
pub fn nest(parts: &[NestPart], s: &Settings, cancel: &AtomicBool, progress: &mut dyn FnMut(f32, String)) -> Option<NestResult> {
    let start = Instant::now();
    let steps = ((360.0 / s.nest_angle_step.max(1.0)).round() as usize).max(1);
    let angles: Vec<f64> = (0..steps).map(|i| i as f64 * 2.0 * PI / steps as f64).collect();
    let bases = |r: M3| -> Vec<M3> {
        match s.nest_rotation {
            NestRotation::ZOnly => vec![r],
            NestRotation::Free => [
                M3::IDENTITY,
                M3::rot_x(PI / 2.0),
                M3::rot_x(-PI / 2.0),
                M3::rot_x(PI),
                M3::rot_y(PI / 2.0),
                M3::rot_y(-PI / 2.0),
            ]
            .iter()
            .map(|b| b.mul(&r))
            .collect(),
        }
    };
    // Voxel variants per (part shape, orientation), shared by copies.
    let mut cache: HashMap<(usize, [i64; 9]), Arc<Vec<Vox>>> = HashMap::new();
    let movable: Vec<usize> = (0..parts.len()).filter(|&i| !parts[i].locked).collect();
    for (n, &i) in movable.iter().enumerate() {
        if cancel.load(Ordering::Relaxed) {
            return None;
        }
        progress(0.3 * n as f32 / movable.len().max(1) as f32, format!("Voxelisieren {}/{}", n + 1, movable.len()));
        let p = &parts[i];
        let key = rot_key(p.def, &p.rot);
        cache.entry(key).or_insert_with(|| {
            let mut vs = Vec::new();
            for b in bases(p.rot) {
                for a in &angles {
                    vs.push(voxelize(&p.mesh, M3::rot_z(*a).mul(&b), s));
                }
            }
            Arc::new(vs)
        });
    }
    let mut base_grid = Grid::new(s);
    for p in parts.iter().filter(|p| p.locked) {
        let vx = voxelize(&p.mesh, p.rot, s);
        let c = p.pos + vx.origin;
        let gi = ((c.x + base_grid.r) / base_grid.v).round().max(0.0) as usize;
        let gj = ((c.y + base_grid.r) / base_grid.v).round().max(0.0) as usize;
        let gk = (c.z / base_grid.v).round().max(0.0) as usize;
        if gi + vx.dims.0 <= base_grid.n && gj + vx.dims.1 <= base_grid.n && gk + vx.dims.2 <= base_grid.w * 64 {
            base_grid.place(&vx, gi, gj, gk);
        }
    }

    let mut order = movable.clone();
    order.sort_by(|&a, &b| parts[b].mesh.volume().total_cmp(&parts[a].mesh.volume()));
    let mut rng = Rng(0x9E3779B97F4A7C15);
    let mut best: Option<NestResult> = None;
    let mut tries = 0;
    let limit = s.nest_time_limit.max(0.5);
    loop {
        let attempt = run_once(parts, &order, &cache, &base_grid, s, cancel, (start, limit), &mut |f| {
            if tries == 0 {
                progress(0.3 + 0.4 * f, "Erste Platzierung".into());
            }
        })?;
        tries += 1;
        let better = match &best {
            None => true,
            Some(b) => {
                (attempt.unplaced.len(), attempt.height) < (b.unplaced.len(), b.height - 1e-6)
                    || (attempt.unplaced.len() == b.unplaced.len() && (attempt.height - b.height).abs() < 1e-6 && attempt.density > b.density)
            }
        };
        if better {
            best = Some(attempt);
        }
        let el = start.elapsed().as_secs_f64();
        let b = best.as_ref().unwrap();
        progress(0.7 + 0.3 * (el / limit).min(1.0) as f32, format!("Verbessern: Versuch {tries}, Bauhöhe {:.1} mm", b.height));
        if el >= limit || order.len() < 2 || cancel.load(Ordering::Relaxed) {
            break;
        }
        // Perturb the order of the best known sequence a little (simulated-annealing style moves).
        let swaps = 1 + rng.below(3);
        for _ in 0..swaps {
            let i = rng.below(order.len());
            let j = (i + 1 + rng.below(3)).min(order.len() - 1);
            order.swap(i, j);
        }
    }
    if cancel.load(Ordering::Relaxed) {
        return None;
    }
    best.map(|mut b| {
        b.tries = tries;
        b
    })
}

#[allow(clippy::too_many_arguments)]
fn run_once(
    parts: &[NestPart],
    order: &[usize],
    cache: &HashMap<(usize, [i64; 9]), Arc<Vec<Vox>>>,
    base: &Grid,
    s: &Settings,
    cancel: &AtomicBool,
    (start, limit): (Instant, f64),
    progress: &mut dyn FnMut(f32),
) -> Option<NestResult> {
    let mut g = Grid { v: base.v, r: base.r, n: base.n, nz: base.nz, w: base.w, bits: base.bits.clone() };
    let step = s.nest_xy_step.max(1.0) as usize;
    let mut res = NestResult::default();
    let mut top_mm: f64 = parts.iter().filter(|p| p.locked).map(|p| p.pos.z + p.mesh.transformed(&p.rot, V3::default()).bounds().1.z).fold(0.0, f64::max);
    for (n, &i) in order.iter().enumerate() {
        if cancel.load(Ordering::Relaxed) {
            return None;
        }
        progress(n as f32 / order.len() as f32);
        let p = &parts[i];
        // Hard time limit, also for the first pass (filling the volume can mean hundreds of copies).
        if start.elapsed().as_secs_f64() > limit {
            res.unplaced.push(p.id);
            continue;
        }
        let variants = &cache[&rot_key(p.def, &p.rot)];
        // (top voxel, distance², variant, gi, gj, gk)
        let mut best: Option<(usize, f64, usize, usize, usize, usize)> = None;
        for (vi, vx) in variants.iter().enumerate() {
            if vx.dims.0 > g.n || vx.dims.1 > g.n || vx.dims.2 > g.nz {
                continue;
            }
            let c = g.n as f64 / 2.0;
            for gi in (0..=g.n - vx.dims.0).step_by(step) {
                for gj in (0..=g.n - vx.dims.1).step_by(step) {
                    let (cx, cy) = (gi as f64 + vx.dims.0 as f64 / 2.0 - c, gj as f64 + vx.dims.1 as f64 / 2.0 - c);
                    let d2 = cx * cx + cy * cy;
                    if d2 > c * c {
                        continue;
                    }
                    let limit = best.map(|b| b.0).unwrap_or(usize::MAX);
                    for gk in 0..=g.nz - vx.dims.2 {
                        let top = gk + vx.dims.2;
                        if top > limit || (top == limit && d2 >= best.unwrap().1) {
                            break;
                        }
                        if !g.overlaps(vx, gi, gj, gk) {
                            best = Some((top, d2, vi, gi, gj, gk));
                            break;
                        }
                    }
                }
            }
        }
        match best {
            None => res.unplaced.push(p.id),
            Some((_, _, vi, gi, gj, gk)) => {
                let vx = &variants[vi];
                g.place(vx, gi, gj, gk);
                let corner = v3(-g.r + gi as f64 * g.v, -g.r + gj as f64 * g.v, gk as f64 * g.v);
                let pos = corner - vx.origin;
                top_mm = top_mm.max(corner.z + vx.top);
                res.placed.push(Placement { id: p.id, rot: vx.rot, pos });
            }
        }
    }
    let vol: f64 = parts.iter().filter(|p| p.locked || res.placed.iter().any(|q| q.id == p.id)).map(|p| p.mesh.volume() * det(&p.rot).abs()).sum();
    res.height = top_mm;
    res.density = if top_mm > 0.0 { vol / (PI * (s.build_diameter / 2.0).powi(2) * top_mm) } else { 0.0 };
    Some(res)
}

pub fn det(m: &M3) -> f64 {
    let a = &m.0;
    a[0][0] * (a[1][1] * a[2][2] - a[1][2] * a[2][1]) - a[0][1] * (a[1][0] * a[2][2] - a[1][2] * a[2][0])
        + a[0][2] * (a[1][0] * a[2][1] - a[1][1] * a[2][0])
}

// ---------------------------------------------------------------- exact mesh check

#[derive(Clone, Debug)]
pub struct Issue {
    pub parts: Vec<usize>,
    pub at: V3,
    pub message: String,
    pub severe: bool,
}

fn aabb(m: &Mesh) -> (V3, V3) {
    m.bounds()
}

/// Exact checks on the placed meshes: triangle intersections (collision), vertex–triangle
/// distances below the part gap, and vertices outside the volume or its margins.
pub fn check(parts: &[(usize, Mesh)], s: &Settings, cancel: &AtomicBool) -> Option<Vec<Issue>> {
    let mut issues = Vec::new();
    let r = s.build_diameter / 2.0;
    for (id, m) in parts {
        let (mut worst_r, mut lo, mut hi) = (0.0f64, f64::MAX, f64::MIN);
        let mut at = V3::default();
        for p in m.tris.iter().flatten() {
            let rr = (p.x * p.x + p.y * p.y).sqrt();
            if rr > worst_r {
                worst_r = rr;
                at = *p;
            }
            lo = lo.min(p.z);
            hi = hi.max(p.z);
        }
        if worst_r > r + 1e-6 || lo < -1e-6 || hi > s.build_height + 1e-6 {
            issues.push(Issue { parts: vec![*id], at, message: "Teil liegt außerhalb des Bauraums".into(), severe: true });
        } else if worst_r > r - s.wall_gap + 1e-3 {
            issues.push(Issue { parts: vec![*id], at, message: format!("Abstand zur Zylinderwand unter {:.1} mm", s.wall_gap), severe: false });
        } else if lo < s.floor_gap - 1e-3 || hi > s.build_height - s.top_gap + 1e-3 {
            issues.push(Issue { parts: vec![*id], at, message: "Abstand zu Boden oder Oberkante unterschritten".into(), severe: false });
        }
    }
    if s.keepout_enabled && s.keepout_diameter > 0.0 {
        for (id, m) in parts {
            if let Some(i) = keepout_issue(*id, m, s) {
                issues.push(i);
            }
        }
    }
    let boxes: Vec<(V3, V3)> = parts.iter().map(|(_, m)| aabb(m)).collect();
    let gap = s.part_gap;
    for a in 0..parts.len() {
        for b in a + 1..parts.len() {
            if cancel.load(Ordering::Relaxed) {
                return None;
            }
            let (la, ha) = boxes[a];
            let (lb, hb) = boxes[b];
            let sep = la.x > hb.x + gap || lb.x > ha.x + gap || la.y > hb.y + gap || lb.y > ha.y + gap || la.z > hb.z + gap || lb.z > ha.z + gap;
            if sep {
                continue;
            }
            if let Some(i) = pair_issue(&parts[a], &parts[b], gap) {
                issues.push(i);
            }
        }
    }
    Some(issues)
}

fn pair_issue(a: &(usize, Mesh), b: &(usize, Mesh), gap: f64) -> Option<Issue> {
    let cs = gap.max(2.0);
    let key = |p: V3| ((p.x / cs).floor() as i64, (p.y / cs).floor() as i64, (p.z / cs).floor() as i64);
    let mut grid: HashMap<(i64, i64, i64), Vec<u32>> = HashMap::new();
    for (n, t) in b.1.tris.iter().enumerate() {
        let lo = key(t[0].min(t[1]).min(t[2]) - v3(gap, gap, gap));
        let hi = key(t[0].max(t[1]).max(t[2]) + v3(gap, gap, gap));
        for x in lo.0..=hi.0 {
            for y in lo.1..=hi.1 {
                for z in lo.2..=hi.2 {
                    grid.entry((x, y, z)).or_default().push(n as u32);
                }
            }
        }
    }
    let mut close: Option<V3> = None;
    for t in &a.1.tris {
        let lo = key(t[0].min(t[1]).min(t[2]));
        let hi = key(t[0].max(t[1]).max(t[2]));
        let mut seen = std::collections::HashSet::new();
        for x in lo.0..=hi.0 {
            for y in lo.1..=hi.1 {
                for z in lo.2..=hi.2 {
                    for &n in grid.get(&(x, y, z)).map(|v| v.as_slice()).unwrap_or(&[]) {
                        if !seen.insert(n) {
                            continue;
                        }
                        let u = &b.1.tris[n as usize];
                        if tri_tri(t, u) {
                            return Some(Issue {
                                parts: vec![a.0, b.0],
                                at: (t[0] + t[1] + t[2]) * (1.0 / 3.0),
                                message: "Kollision: Teile durchdringen sich".into(),
                                severe: true,
                            });
                        }
                        if close.is_none() && gap > 0.0 {
                            for p in t {
                                if point_tri_dist(*p, u) < gap - 0.05 {
                                    close = Some(*p);
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    close.map(|at| Issue { parts: vec![a.0, b.0], at, message: format!("Abstand Teil–Teil unter {gap:.1} mm"), severe: false })
}

/// The part against the keep-out cylinder: inside (severe) or closer than the part gap.
fn keepout_issue(id: usize, m: &Mesh, s: &Settings) -> Option<Issue> {
    let (cx, cy, r) = (s.keepout_x, s.keepout_y, s.keepout_diameter / 2.0);
    let mut nearest: Option<(f64, V3)> = None;
    for t in &m.tris {
        let zlo = t[0].z.min(t[1].z).min(t[2].z);
        let zhi = t[0].z.max(t[1].z).max(t[2].z);
        if zhi < s.keepout_z_from - s.part_gap || zlo > s.keepout_z_to + s.part_gap {
            continue;
        }
        let d = dist2d_tri((cx, cy), t);
        if nearest.is_none_or(|n| d < n.0) {
            nearest = Some((d, (t[0] + t[1] + t[2]) * (1.0 / 3.0)));
        }
    }
    let (d, at) = nearest?;
    if d < r - 1e-6 {
        Some(Issue { parts: vec![id], at, message: "Teil ragt in den Sensorfleck (Pyrometer)".into(), severe: true })
    } else if d < r + s.part_gap - 0.05 {
        Some(Issue { parts: vec![id], at, message: format!("Abstand zum Sensorfleck unter {:.1} mm", s.part_gap), severe: false })
    } else {
        None
    }
}

/// 2D distance from a point to a triangle seen from above (0 when the point lies under it).
fn dist2d_tri(p: (f64, f64), t: &Tri) -> f64 {
    let q: Vec<(f64, f64)> = t.iter().map(|v| (v.x, v.y)).collect();
    let cross = |a: (f64, f64), b: (f64, f64), c: (f64, f64)| (b.0 - a.0) * (c.1 - a.1) - (b.1 - a.1) * (c.0 - a.0);
    let (d1, d2, d3) = (cross(q[0], q[1], p), cross(q[1], q[2], p), cross(q[2], q[0], p));
    if (d1 >= 0.0 && d2 >= 0.0 && d3 >= 0.0) || (d1 <= 0.0 && d2 <= 0.0 && d3 <= 0.0) {
        return 0.0;
    }
    (0..3)
        .map(|i| {
            let (a, b) = (q[i], q[(i + 1) % 3]);
            let (dx, dy) = (b.0 - a.0, b.1 - a.1);
            let l2 = dx * dx + dy * dy;
            let t = if l2 > 0.0 { (((p.0 - a.0) * dx + (p.1 - a.1) * dy) / l2).clamp(0.0, 1.0) } else { 0.0 };
            ((a.0 + dx * t - p.0).powi(2) + (a.1 + dy * t - p.1).powi(2)).sqrt()
        })
        .fold(f64::MAX, f64::min)
}

/// Separating-axis test for two triangles (touching counts as intersecting).
pub fn tri_tri(a: &Tri, b: &Tri) -> bool {
    let na = tri_normal(a);
    let nb = tri_normal(b);
    let ea = [a[1] - a[0], a[2] - a[1], a[0] - a[2]];
    let eb = [b[1] - b[0], b[2] - b[1], b[0] - b[2]];
    let mut axes = vec![na, nb];
    for x in &ea {
        for y in &eb {
            axes.push(x.cross(*y));
        }
    }
    if na.cross(nb).len() < 1e-9 * na.len().max(1e-12) * nb.len().max(1e-12) {
        for e in ea.iter().chain(eb.iter()) {
            axes.push(na.cross(*e));
        }
    }
    for ax in axes {
        if ax.len() < 1e-12 {
            continue;
        }
        let pa = a.map(|p| p.dot(ax));
        let pb = b.map(|p| p.dot(ax));
        let (amin, amax) = (pa[0].min(pa[1]).min(pa[2]), pa[0].max(pa[1]).max(pa[2]));
        let (bmin, bmax) = (pb[0].min(pb[1]).min(pb[2]), pb[0].max(pb[1]).max(pb[2]));
        let eps = 1e-9 * ax.len();
        if amax < bmin - eps || bmax < amin - eps {
            return false;
        }
    }
    true
}

/// Distance from a point to a triangle (Ericson, Real-Time Collision Detection 5.1.5).
pub fn point_tri_dist(p: V3, t: &Tri) -> f64 {
    let (a, b, c) = (t[0], t[1], t[2]);
    let (ab, ac, ap) = (b - a, c - a, p - a);
    let (d1, d2) = (ab.dot(ap), ac.dot(ap));
    if d1 <= 0.0 && d2 <= 0.0 {
        return (p - a).len();
    }
    let bp = p - b;
    let (d3, d4) = (ab.dot(bp), ac.dot(bp));
    if d3 >= 0.0 && d4 <= d3 {
        return (p - b).len();
    }
    let vc = d1 * d4 - d3 * d2;
    if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 {
        let v = d1 / (d1 - d3);
        return (p - (a + ab * v)).len();
    }
    let cp = p - c;
    let (d5, d6) = (ab.dot(cp), ac.dot(cp));
    if d6 >= 0.0 && d5 <= d6 {
        return (p - c).len();
    }
    let vb = d5 * d2 - d1 * d6;
    if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
        let w = d2 / (d2 - d6);
        return (p - (a + ac * w)).len();
    }
    let va = d3 * d6 - d5 * d4;
    if va <= 0.0 && (d4 - d3) >= 0.0 && (d5 - d6) >= 0.0 {
        let w = (d4 - d3) / ((d4 - d3) + (d5 - d6));
        return (p - (b + (c - b) * w)).len();
    }
    let denom = 1.0 / (va + vb + vc);
    let (v, w) = (vb * denom, vc * denom);
    (p - (a + ab * v + ac * w)).len()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cubes_are_packed_apart_and_checked() {
        let cube = Arc::new(crate::geom::cube(20.0).centered());
        let parts: Vec<NestPart> =
            (0..6).map(|i| NestPart { id: i, def: 0, mesh: cube.clone(), rot: M3::IDENTITY, pos: V3::default(), locked: false }).collect();
        let mut s = Settings::default();
        s.nest_time_limit = 0.5;
        s.nest_angle_step = 90.0;
        let cancel = AtomicBool::new(false);
        let r = nest(&parts, &s, &cancel, &mut |_, _| {}).unwrap();
        assert!(r.unplaced.is_empty());
        // Six 20 mm cubes fit on the floor of a 130 mm cylinder: one layer high.
        assert!(r.height < 3.0 + 20.0 + 2.0, "height {}", r.height);
        let meshes: Vec<(usize, Mesh)> = r.placed.iter().map(|p| (p.id, cube.transformed(&p.rot, p.pos))).collect();
        let issues = check(&meshes, &s, &cancel).unwrap();
        assert!(issues.iter().all(|i| !i.severe), "{issues:?}");
        // Two overlapping cubes collide.
        let a = (0, cube.transformed(&M3::IDENTITY, v3(0.0, 0.0, 20.0)));
        let b = (1, cube.transformed(&M3::IDENTITY, v3(5.0, 0.0, 20.0)));
        assert!(check(&[a, b], &s, &cancel).unwrap().iter().any(|i| i.message.starts_with("Kollision")));
        // Nothing is placed in the keep-out cylinder, and a part in it is reported.
        for p in &r.placed {
            let m = cube.transformed(&p.rot, p.pos);
            assert!(keepout_issue(p.id, &m, &s).is_none_or(|i| !i.severe));
        }
        let centre = cube.transformed(&M3::IDENTITY, v3(s.keepout_x, s.keepout_y, 20.0));
        assert!(keepout_issue(0, &centre, &s).unwrap().severe);
    }
}
