//! 3D nesting in a cylindrical build volume (parts may float in the powder) and an exact
//! mesh-level check for collisions, too-small gaps and parts outside the volume.

use crate::geom::{tri_normal, v3, Mesh, Tri, M3, V3};
use crate::settings::{NestRotation, Settings};
use std::collections::HashMap;
use std::f64::consts::PI;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

mod ovl;

#[derive(Clone)]
pub struct NestPart {
    pub id: usize,
    pub def: usize,
    /// The part as designed (unscaled): the nesting grows it like the slicer does (`placed_shape`).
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
    /// False when "Weiter verbessern" found nothing lower than the current layout (keep it then).
    pub improved: bool,
    /// Sum of the part tops: tie-breaker between results of the same height (lower = more compact).
    sum_top: f64,
    /// Orientation variant chosen per part index (for the next search step).
    variant: Vec<Option<u16>>,
}

/// A part as columns of voxel bits along Z: `raw` holds every cell the part touches (that is what
/// a placed part leaves in the grid), `cols` all cells closer than the part gap (what must be free
/// to place it). Testing the grown shape against raw neighbours keeps the gap exact on the voxel
/// lattice; growing both parts by half the gap loses up to a voxel to rounding.
struct Vox {
    rot: M3,
    /// Rotated-mesh coordinates of the corner of voxel (0,0,0).
    origin: V3,
    dims: (usize, usize, usize),
    cols: Vec<(usize, usize, Vec<u64>)>,
    raw: Vec<(usize, usize, Vec<u64>)>,
    top: f64, // rotated mesh max z − origin.z
    /// Height of the (grown) part.
    h: f64,
    /// Index into `cols` of the column that collided last: tested first, since a blocked spot
    /// is usually blocked by the same neighbour as the one before.
    hint: AtomicUsize,
}

/// A part on the fine grid: its voxels and cell.
type Placed = (Arc<Vox>, (usize, usize, usize));

#[derive(Clone)]
struct Grid {
    v: f64,
    /// Coordinates of the corner of cell (0,0,0): the grid reaches a part's growth beyond the
    /// volume, so a part can sit right at the wall or floor.
    lo: V3,
    n: usize,
    nz: usize,
    w: usize,
    bits: Vec<u64>,
}

impl Grid {
    /// Empty volume with voxel size `v`, up to `height` (cells above are blocked).
    fn new(s: &Settings, v: f64, height: f64) -> Grid {
        let r = s.build_diameter / 2.0;
        let m = pad_cells(s, v);
        let n = (s.build_diameter / v).ceil() as usize + 2 * m;
        let nz = (height.min(s.build_height) / v).ceil().max(1.0) as usize + m;
        let w = nz.div_ceil(64);
        let lo = v3(-r - m as f64 * v, -r - m as f64 * v, -(m as f64) * v);
        let mut g = Grid { v, lo, n, nz, w, bits: vec![0; n * n * w] };
        // Parts are tested grown by the part gap (+ voxel slack), so the margins shrink by it.
        let gap = s.part_gap;
        let rmax = r - s.wall_gap + gap;
        let (zlo, zhi) = (s.floor_gap - gap, s.build_height - s.top_gap + gap);
        for i in 0..n {
            for j in 0..n {
                let (x, y) = (lo.x + (i as f64 + 0.5) * v, lo.y + (j as f64 + 0.5) * v);
                // − half a voxel diagonal: cells are tested at their centre
                let outside = (x * x + y * y).sqrt() > rmax - v * 0.71;
                let in_keepout = s.keepout_enabled && s.keepout_diameter > 0.0
                    // + half a voxel diagonal: cells are tested at their centre
                    && ((x - s.keepout_x).powi(2) + (y - s.keepout_y).powi(2)).sqrt() < s.keepout_diameter / 2.0 + v * 0.71;
                for k in 0..nz {
                    let z = lo.z + (k as f64 + 0.5) * v;
                    let keep = in_keepout && z > s.keepout_z_from - gap && z < s.keepout_z_to + gap;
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
    /// World position of the corner of cell (gi, gj, gk).
    fn corner(&self, gi: usize, gj: usize, gk: usize) -> V3 {
        self.lo + v3(gi as f64, gj as f64, gk as f64) * self.v
    }
    /// The cell whose corner is nearest to `c`, if it is inside the grid.
    fn cell_at(&self, c: V3) -> Option<(usize, usize, usize)> {
        let d = (c - self.lo) * (1.0 / self.v);
        let (i, j, k) = (d.x.round(), d.y.round(), d.z.round());
        (i >= 0.0 && j >= 0.0 && k >= 0.0).then_some((i as usize, j as usize, k as usize))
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
        self.collision(p, gi, gj, gk).is_some()
    }
    /// Index of a column of `p` that collides at (gi, gj, gk), the last collider tried first.
    fn collision(&self, p: &Vox, gi: usize, gj: usize, gk: usize) -> Option<usize> {
        let n = p.cols.len();
        let h = p.hint.load(Ordering::Relaxed).min(n.saturating_sub(1));
        let hit = (0..n).map(|k| (k + h) % n).find(|&k| {
            let (ci, cj, bits) = &p.cols[k];
            shifted_and(self.col(gi + ci, gj + cj), bits, gk)
        });
        if let Some(k) = hit {
            if k != h {
                p.hint.store(k, Ordering::Relaxed);
            }
        }
        hit
    }
    /// Lowest free cell height in the column (gi, gj), from `from` up to `max` (inclusive):
    /// jumps past each collision column by column instead of testing every height.
    fn lowest_free(&self, p: &Vox, gi: usize, gj: usize, from: usize, max: usize) -> Option<usize> {
        if gi + p.dims.0 > self.n || gj + p.dims.1 > self.n {
            return None;
        }
        let max = max.min(self.nz.checked_sub(p.dims.2)?);
        let mut k = from;
        while k <= max {
            match self.collision(p, gi, gj, k) {
                None => return Some(k),
                Some(c) => {
                    // Climb until this column is free, then test all columns again.
                    let (ci, cj, bits) = &p.cols[c];
                    let col = self.col(gi + ci, gj + cj);
                    k += 1;
                    while k <= max && shifted_and(col, bits, k) {
                        k += 1;
                    }
                }
            }
        }
        None
    }
    /// How many of the four XY neighbour positions `d` cells away are blocked (by parts or the wall).
    fn contact(&self, p: &Vox, gi: usize, gj: usize, gk: usize, d: usize) -> i32 {
        let blocked = |i: Option<usize>, j: Option<usize>| match (i, j) {
            (Some(i), Some(j)) => self.overlaps(p, i, j, gk),
            _ => true,
        };
        blocked(gi.checked_sub(d), Some(gj)) as i32
            + blocked(Some(gi + d), Some(gj)) as i32
            + blocked(Some(gi), gj.checked_sub(d)) as i32
            + blocked(Some(gi), Some(gj + d)) as i32
    }
    /// Copy the columns [i0,i1)×[j0,j1) from `base` and add every placed part except `skip`.
    fn rebuild(&mut self, base: &Grid, items: &[Placed], skip: usize, (i0, i1, j0, j1): (usize, usize, usize, usize)) {
        for i in i0..i1 {
            for j in j0..j1 {
                let o = (i * self.n + j) * self.w;
                self.bits[o..o + self.w].copy_from_slice(&base.bits[o..o + self.w]);
            }
        }
        for (n, (vx, (gi, gj, gk))) in items.iter().enumerate() {
            if n == skip || gi + vx.dims.0 <= i0 || *gi >= i1 || gj + vx.dims.1 <= j0 || *gj >= j1 {
                continue;
            }
            for (ci, cj, bits) in &vx.raw {
                let (i, j) = (gi + ci, gj + cj);
                if i >= i0 && i < i1 && j >= j0 && j < j1 {
                    let o = (i * self.n + j) * self.w;
                    or_shifted(&mut self.bits[o..o + self.w], bits, *gk);
                }
            }
        }
    }
    fn place(&mut self, p: &Vox, gi: usize, gj: usize, gk: usize) {
        for (ci, cj, bits) in &p.raw {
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

/// Half a voxel's space diagonal (in voxels): a point of a part lies at most this far from the
/// centre of a cell it marks, for each of the two parts, so the growth adds it twice.
const DIAG: f64 = 0.87;

/// Growth slack (in voxels) of the coarse search: exact for faces along the axes, a few tenths
/// of a millimetre short for slanted ones. The fine pass (`compact`) checks with the exact slack
/// `2 × DIAG` and pushes such parts apart, so the coarse grid does not waste a voxel per gap.
const COARSE: f64 = 0.999;

/// Empty cells around a voxelized part (its growth plus one).
fn pad_cells(s: &Settings, v: f64) -> usize {
    ((s.part_gap + 2.0 * DIAG * v) / v).ceil() as usize + 1
}

/// Voxelize the rotated mesh at voxel size `v`, thickened by half the part gap plus `extra` mm.
/// The part as it is printed: rotated, then grown by the shrink compensation exactly like the
/// slicer and the check do (`slice::scale_part`, which moves along with the part).
fn placed_shape(mesh: &Mesh, rot: &M3, s: &Settings) -> Mesh {
    crate::slice::scale_part(&mesh.transformed(rot, V3::default()), s)
}

fn voxelize(mesh: &Mesh, rot: M3, s: &Settings, v: f64, extra: f64) -> Vox {
    let m = placed_shape(mesh, &rot, s);
    let (lo, hi) = m.bounds();
    let rv = (s.part_gap + extra) / v;
    let pad = rv.ceil() as usize + 1; // ≤ pad_cells(s, v), the grid's margin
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
        // Mark every cell the surface passes through (samples at most half a voxel apart), so
        // the cells cover the whole part, thin walls included.
        let longest = (t[1] - t[0]).len().max((t[2] - t[1]).len()).max((t[0] - t[2]).len());
        let k = ((longest / (v * 0.5)).ceil() as usize).max(1);
        for a in 0..=k {
            for b in 0..=k - a {
                let (u, w2) = (a as f64 / k as f64, b as f64 / k as f64);
                let c = cell(t[0] + (t[1] - t[0]) * u + (t[2] - t[0]) * w2);
                grid[idx(c.0, c.1) + c.2 / 64] |= 1 << (c.2 % 64);
            }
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
    // Grow by the part gap (sphere): each column is smeared along Z once per height, then
    // ORed into the neighbour columns with the height the sphere has there.
    let r = rv.ceil() as isize;
    let mut out = vec![0u64; grid.len()];
    let mut smear: Vec<Vec<u64>> = Vec::new();
    for i in 0..dims.0 {
        for j in 0..dims.1 {
            let src = &grid[idx(i, j)..idx(i, j) + w];
            if src.iter().all(|b| *b == 0) {
                continue;
            }
            smear.clear();
            smear.push(src.to_vec());
            for sft in 1..=r as usize {
                let mut c = smear[sft - 1].clone();
                or_shifted(&mut c, src, sft);
                shr_or(&mut c, src, sft);
                smear.push(c);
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
                    let dz = ((rv * rv - d2).sqrt().floor() as usize).min(smear.len() - 1);
                    let o = idx(ti as usize, tj as usize);
                    for (t, &b) in out[o..o + w].iter_mut().zip(&smear[dz]) {
                        *t |= b;
                    }
                }
            }
        }
    }
    let collect = |g: &[u64]| -> Vec<(usize, usize, Vec<u64>)> {
        (0..dims.0)
            .flat_map(|i| (0..dims.1).map(move |j| (i, j)))
            .filter_map(|(i, j)| {
                let c = g[idx(i, j)..idx(i, j) + w].to_vec();
                c.iter().any(|b| *b != 0).then_some((i, j, c))
            })
            .collect()
    };
    let (cols, raw) = (collect(&out), collect(&grid));
    Vox { rot, origin, dims, cols, raw, top: hi.z - origin.z, h: hi.z - lo.z, hint: AtomicUsize::new(0) }
}

/// `world |= bits >> shift` (downwards along Z).
fn shr_or(world: &mut [u64], bits: &[u64], shift: usize) {
    let (ws, bs) = (shift / 64, shift % 64);
    for (k, &b) in bits.iter().enumerate() {
        if k >= ws {
            world[k - ws] |= b >> bs;
        }
        if bs > 0 && k > ws {
            world[k - ws - 1] |= b << (64 - bs);
        }
    }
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

fn threads() -> usize {
    std::thread::available_parallelism().map(|n| n.get()).unwrap_or(1).clamp(1, 32)
}

/// `items.iter().map(f)` on all CPU cores, results in input order.
fn par_map<T: Sync, R: Send>(items: &[T], f: impl Fn(&T) -> R + Sync) -> Vec<R> {
    let n = threads().min(items.len());
    if n <= 1 {
        return items.iter().map(f).collect();
    }
    let next = AtomicUsize::new(0);
    let out: Mutex<Vec<Option<R>>> = Mutex::new((0..items.len()).map(|_| None).collect());
    std::thread::scope(|sc| {
        for _ in 0..n {
            sc.spawn(|| loop {
                let i = next.fetch_add(1, Ordering::Relaxed);
                if i >= items.len() {
                    break;
                }
                let r = f(&items[i]);
                out.lock().unwrap()[i] = Some(r);
            });
        }
    });
    out.into_inner().unwrap().into_iter().map(|r| r.unwrap()).collect()
}

/// Share of the time limit for the overlap minimisation (`ovl`) after the order search.
const OVL_SHARE: f64 = 0.4;

/// Order and orientation choices of one nesting attempt.
#[derive(Clone)]
struct Plan {
    order: Vec<usize>,
    /// Per part index: only try this orientation variant (None = all).
    force: Vec<Option<u16>>,
}

type Score = (usize, i64, i64);

fn score(r: &NestResult) -> Score {
    (r.unplaced.len(), (r.height * 100.0).round() as i64, (r.sum_top * 10.0).round() as i64)
}

/// A few random changes: swap or move parts in the order, force or free an orientation.
fn mutate(rng: &mut Rng, plan: &mut Plan, nvar: &[usize]) {
    let len = plan.order.len();
    for _ in 0..1 + rng.below(3) {
        match rng.below(5) {
            0 | 1 => {
                let (i, j) = (rng.below(len), rng.below(len));
                plan.order.swap(i, j);
            }
            2 => {
                let p = plan.order.remove(rng.below(len));
                plan.order.insert(rng.below(len), p);
            }
            3 => {
                let p = plan.order[rng.below(len)];
                if nvar[p] > 1 {
                    plan.force[p] = Some(rng.below(nvar[p]) as u16);
                }
            }
            _ => {
                let p = plan.order[rng.below(len)];
                plan.force[p] = None;
            }
        }
    }
}

/// Greedy placement (largest first, lowest top, then most contact with neighbours and wall) with
/// all Z angles, improved by a parallel local search over order and orientations until the time
/// limit, then compacted on a finer grid. None when cancelled.
pub fn nest(parts: &[NestPart], s: &Settings, cancel: &AtomicBool, progress: &mut dyn FnMut(f32, String)) -> Option<NestResult> {
    nest_from(parts, s, false, cancel, progress)
}

/// Like `nest`; with `resume` the search starts from the current layout ("Weiter verbessern"):
/// parts keep their orientation and order (bottom to top) and the result counts as improved only
/// if it is lower than the layout as it stands.
pub fn nest_from(parts: &[NestPart], s: &Settings, resume: bool, cancel: &AtomicBool, progress: &mut dyn FnMut(f32, String)) -> Option<NestResult> {
    let v = s.voxel_size.max(0.1);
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
    // Voxel variants per (part shape, orientation), shared by copies, built on all cores.
    let movable: Vec<usize> = (0..parts.len()).filter(|&i| !parts[i].locked).collect();
    let mut keys: Vec<((usize, [i64; 9]), usize)> = Vec::new();
    for &i in &movable {
        let k = rot_key(parts[i].def, &parts[i].rot);
        if !keys.iter().any(|(x, _)| *x == k) {
            keys.push((k, i));
        }
    }
    let mut jobs: Vec<(usize, M3)> = Vec::new();
    for &(_, i) in &keys {
        for b in bases(parts[i].rot) {
            for a in &angles {
                jobs.push((i, M3::rot_z(*a).mul(&b)));
            }
        }
    }
    let done = AtomicUsize::new(0);
    let voxels: Vec<Option<Vox>> = std::thread::scope(|sc| {
        let h = sc.spawn(|| {
            par_map(&jobs, |&(i, r)| {
                if cancel.load(Ordering::Relaxed) {
                    return None;
                }
                let vx = voxelize(&parts[i].mesh, r, s, v, v * COARSE);
                done.fetch_add(1, Ordering::Relaxed);
                Some(vx)
            })
        });
        while !h.is_finished() {
            let d = done.load(Ordering::Relaxed);
            progress(0.3 * d as f32 / jobs.len().max(1) as f32, format!("Voxelisieren {d}/{}", jobs.len()));
            std::thread::sleep(Duration::from_millis(50));
        }
        h.join().unwrap()
    });
    if cancel.load(Ordering::Relaxed) {
        return None;
    }
    let per_key = jobs.len() / keys.len().max(1);
    let mut voxels = voxels.into_iter().map(|x| x.unwrap());
    let mut cache: HashMap<(usize, [i64; 9]), Arc<Vec<Vox>>> = HashMap::new();
    for (k, _) in &keys {
        cache.insert(*k, Arc::new(distinct(voxels.by_ref().take(per_key).collect())));
    }
    let mut base_grid = Grid::new(s, v, s.build_height);
    for p in parts.iter().filter(|p| p.locked) {
        let vx = voxelize(&p.mesh, p.rot, s, v, v * COARSE);
        let Some((gi, gj, gk)) = base_grid.cell_at(p.pos + vx.origin) else { continue };
        if gi + vx.dims.0 <= base_grid.n && gj + vx.dims.1 <= base_grid.n && gk + vx.dims.2 <= base_grid.w * 64 {
            base_grid.place(&vx, gi, gj, gk);
        }
    }
    let nvar: Vec<usize> = (0..parts.len()).map(|i| if parts[i].locked { 0 } else { cache[&rot_key(parts[i].def, &parts[i].rot)].len() }).collect();

    // Start orders: by volume, by height, by footprint (largest first).
    let size = |i: usize| {
        let (lo, hi) = parts[i].mesh.transformed(&parts[i].rot, V3::default()).bounds();
        hi - lo
    };
    let mut orders: Vec<Vec<usize>> = Vec::new();
    let mut by = |key: &dyn Fn(usize) -> f64| {
        let mut o = movable.clone();
        o.sort_by(|&a, &b| key(b).total_cmp(&key(a)));
        if !orders.contains(&o) {
            orders.push(o);
        }
    };
    by(&|i| parts[i].mesh.volume());
    by(&|i| size(i).z);
    by(&|i| size(i).x * size(i).y);
    // The time limit counts from here: voxelizing has to happen anyway (and is slow in debug builds).
    let start = Instant::now();
    let limit = s.nest_time_limit.max(0.5);
    let deadline = start + Duration::from_secs_f64(limit);
    // The last part of the time goes to the overlap minimisation (`ovl`).
    // In the benchmark (60 parts, 30 s) 40 % gave the lowest layouts: 125–128 instead of 134–135 mm
    // with Z rotation only, 120.7 instead of 130.7 mm with free rotation.
    let ovl_share: f64 = std::env::var("NEST_OVL").ok().and_then(|x| x.parse().ok()).unwrap_or(OVL_SHARE);
    let search_end = start + Duration::from_secs_f64(limit * (1.0 - ovl_share));
    let none: Vec<Option<u16>> = vec![None; parts.len()];
    let shape_z = |p: &NestPart| {
        let (lo, hi) = placed_shape(&p.mesh, &p.rot, s).bounds();
        (p.pos.z + lo.z, p.pos.z + hi.z)
    };
    let mut cur_height = f64::MAX;
    let first_plan = if resume {
        cur_height = parts.iter().map(|p| shape_z(p).1).fold(0.0, f64::max);
        let mut order = movable.clone();
        let bottom: Vec<f64> = parts.iter().map(|p| shape_z(p).0).collect();
        order.sort_by(|&a, &b| bottom[a].total_cmp(&bottom[b]));
        let mut force = none.clone();
        for &i in &movable {
            let k = rot_key(parts[i].def, &parts[i].rot);
            force[i] = cache[&k].iter().position(|vx| rot_key(parts[i].def, &vx.rot) == k).map(|n| n as u16);
        }
        Plan { order, force }
    } else {
        Plan { order: orders[0].clone(), force: none.clone() }
    };
    // The first pass uses all cores per part, so even a full volume is placed quickly.
    let first = run_once(parts, &first_plan, &cache, &base_grid, s, cancel, deadline, true, &mut |f| {
        progress(0.3 + 0.4 * f, "Erste Platzierung".into());
    })?;
    // From here on every part keeps its orientation unless a search step changes it, so a step
    // only searches positions (all orientations again only for parts set free).
    let first_plan = Plan { force: first.variant.clone(), ..first_plan };
    let best = Mutex::new((score(&first), first_plan, first));
    let tries = AtomicUsize::new(1);
    // Nothing to improve when every part already stands on the floor in its lowest orientation.
    let lowest = movable.iter().map(|&i| cache[&rot_key(parts[i].def, &parts[i].rot)].iter().map(|vx| vx.h).fold(f64::MAX, f64::min)).fold(0.0, f64::max);
    let optimal = {
        let b = best.lock().unwrap();
        b.2.unplaced.is_empty() && b.2.height <= s.floor_gap + lowest + v
    };
    if movable.len() >= 2 && !optimal && Instant::now() < search_end {
        let stop = AtomicBool::new(false);
        std::thread::scope(|sc| {
            for w in 0..threads() {
                let (best, tries, stop, orders, nvar, cache, base_grid, none) = (&best, &tries, &stop, &orders, &nvar, &cache, &base_grid, &none);
                sc.spawn(move || {
                    let halt = || stop.load(Ordering::Relaxed) || cancel.load(Ordering::Relaxed) || Instant::now() >= search_end;
                    let mut rng = Rng(0x9E3779B97F4A7C15 ^ ((w as u64 + 1).wrapping_mul(0xD1B54A32D192ED03)));
                    let mut cur = {
                        let b = best.lock().unwrap();
                        (b.0, b.1.clone())
                    };
                    // Workers 0.. first try the other start orders (not when continuing a layout).
                    if let Some(o) = orders.get(w + 1).filter(|_| !resume) {
                        let plan = Plan { order: o.clone(), force: none.clone() };
                        let Some(r) = run_once(parts, &plan, cache, base_grid, s, cancel, search_end, false, &mut |_| {}) else { return };
                        tries.fetch_add(1, Ordering::Relaxed);
                        let sc = score(&r);
                        let plan = Plan { force: r.variant.clone(), ..plan };
                        let mut b = best.lock().unwrap();
                        if sc < b.0 {
                            *b = (sc, plan.clone(), r);
                            cur = (sc, plan);
                        }
                    }
                    while !halt() {
                        let mut plan = cur.1.clone();
                        mutate(&mut rng, &mut plan, nvar);
                        let Some(r) = run_once(parts, &plan, cache, base_grid, s, cancel, search_end, false, &mut |_| {}) else { return };
                        if halt() {
                            return; // possibly cut short by the time limit
                        }
                        tries.fetch_add(1, Ordering::Relaxed);
                        let sc = score(&r);
                        let plan = Plan { force: r.variant.clone(), ..plan };
                        // Hill climbing: better or equal is taken. (Simulated annealing, which also takes
                        // worse layouts early on, was tested and gave no lower build heights.)
                        if sc <= cur.0 {
                            cur = (sc, plan.clone());
                        }
                        let mut b = best.lock().unwrap();
                        if sc < b.0 {
                            *b = (sc, plan, r);
                        } else if b.0 < cur.0 && rng.below(4) == 0 {
                            cur = (b.0, b.1.clone());
                        }
                    }
                });
            }
            loop {
                std::thread::sleep(Duration::from_millis(100));
                let el = start.elapsed().as_secs_f64();
                let lim = s.nest_time_limit.max(0.5);
                let h = best.lock().unwrap().2.height;
                progress(0.7 + 0.25 * (el / lim).min(1.0) as f32, format!("Verbessern: Versuch {}, Bauhöhe {h:.1} mm", tries.load(Ordering::Relaxed)));
                if cancel.load(Ordering::Relaxed) || Instant::now() >= search_end {
                    stop.store(true, Ordering::Relaxed);
                    break;
                }
            }
        });
    }
    let (mut best_sc, _, mut res) = best.into_inner().unwrap();
    if ovl_share > 0.0 && !optimal && !cancel.load(Ordering::Relaxed) && Instant::now() < deadline {
        let from = res.clone();
        let found: Vec<Option<NestResult>> = std::thread::scope(|sc| {
            let hs: Vec<_> = (0..threads().min(8))
                .map(|w| {
                    let (from, cache, base_grid) = (&from, &cache, &base_grid);
                    sc.spawn(move || ovl::run(parts, from, cache, base_grid, s, cancel, deadline, 0x2545F4914F6CDD1D ^ (w as u64 + 1).wrapping_mul(0x9E3779B97F4A7C15)))
                })
                .collect();
            while hs.iter().any(|h| !h.is_finished()) {
                std::thread::sleep(Duration::from_millis(100));
                let el = start.elapsed().as_secs_f64();
                progress(0.7 + 0.25 * (el / limit).min(1.0) as f32, format!("Überlappung abbauen (Start {:.1} mm)", from.height));
            }
            hs.into_iter().map(|h| h.join().unwrap()).collect()
        });
        for r in found.into_iter().flatten() {
            if score(&r) < best_sc {
                best_sc = score(&r);
                res = r;
            }
        }
    }
    if cancel.load(Ordering::Relaxed) {
        return None;
    }
    res.tries = tries.load(Ordering::Relaxed);
    progress(0.95, format!("Verdichten (Bauhöhe {:.1} mm)", res.height));
    compact(parts, &mut res, s, cancel)?;
    res.improved = !resume || (res.unplaced.is_empty() && res.height < cur_height - 0.05);
    Some(res)
}

/// Drop orientations that give the same voxels (symmetric parts: a box has 72 orientations but
/// only a handful of different shapes), lowest first so they set a tight bound for the others.
fn distinct(mut vs: Vec<Vox>) -> Vec<Vox> {
    use std::hash::{Hash, Hasher};
    let mut seen: HashMap<u64, Vec<usize>> = HashMap::new();
    let mut keep = vec![false; vs.len()];
    for n in 0..vs.len() {
        let mut h = std::collections::hash_map::DefaultHasher::new();
        (vs[n].dims, &vs[n].cols).hash(&mut h);
        let same = seen.entry(h.finish()).or_default();
        if !same.iter().any(|&m| vs[m].dims == vs[n].dims && vs[m].cols == vs[n].cols) {
            same.push(n);
            keep[n] = true;
        }
    }
    let mut n = 0;
    vs.retain(|_| {
        n += 1;
        keep[n - 1]
    });
    vs.sort_by_key(|v| (v.dims.2, v.dims.0 * v.dims.1));
    vs
}

/// Lowest spot for one variant: (top, −contact, distance² to the centre, gi, gj, gk), smaller is
/// better. Only spots better than `limit` count.
type Spot = (usize, i32, i64, usize, usize, usize);

fn best_spot(g: &Grid, vx: &Vox, step: usize, mut limit: Option<Spot>, shared: Option<&AtomicUsize>) -> Option<Spot> {
    if vx.dims.0 > g.n || vx.dims.1 > g.n || vx.dims.2 > g.nz {
        return None;
    }
    let c = g.n as f64 / 2.0;
    let mut best = None;
    for gi in (0..=g.n - vx.dims.0).step_by(step) {
        for gj in (0..=g.n - vx.dims.1).step_by(step) {
            let (cx, cy) = (gi as f64 + vx.dims.0 as f64 / 2.0 - c, gj as f64 + vx.dims.1 as f64 / 2.0 - c);
            let d2 = cx * cx + cy * cy;
            if d2 > c * c {
                continue;
            }
            // `shared`: best top found by the other threads (ties still count, so only above it stops).
            let lim_top = limit.map(|b| b.0).unwrap_or(usize::MAX).min(shared.map_or(usize::MAX, |a| a.load(Ordering::Relaxed)));
            if vx.dims.2 > lim_top {
                return best;
            }
            if let Some(gk) = g.lowest_free(vx, gi, gj, 0, lim_top.saturating_sub(vx.dims.2)) {
                let top = gk + vx.dims.2;
                let spot = (top, -g.contact(vx, gi, gj, gk, step), (d2 * 4.0) as i64, gi, gj, gk);
                if limit.is_none_or(|b| spot < b) {
                    limit = Some(spot);
                    best = Some(spot);
                    if let Some(a) = shared {
                        a.fetch_min(top, Ordering::Relaxed);
                    }
                }
            }
        }
    }
    best
}

#[allow(clippy::too_many_arguments)]
fn run_once(
    parts: &[NestPart],
    plan: &Plan,
    cache: &HashMap<(usize, [i64; 9]), Arc<Vec<Vox>>>,
    base: &Grid,
    s: &Settings,
    cancel: &AtomicBool,
    deadline: Instant,
    par: bool,
    progress: &mut dyn FnMut(f32),
) -> Option<NestResult> {
    let mut g = base.clone();
    let step = s.nest_xy_step.max(1.0) as usize;
    let mut res = NestResult { variant: vec![None; parts.len()], ..Default::default() };
    let mut top_mm: f64 = parts.iter().filter(|p| p.locked).map(|p| p.pos.z + placed_shape(&p.mesh, &p.rot, s).bounds().1.z).fold(0.0, f64::max);
    for (n, &i) in plan.order.iter().enumerate() {
        if cancel.load(Ordering::Relaxed) {
            return None;
        }
        progress(n as f32 / plan.order.len() as f32);
        let p = &parts[i];
        // Hard time limit, also for the first pass (filling the volume can mean hundreds of copies).
        if Instant::now() > deadline {
            res.unplaced.push(p.id);
            continue;
        }
        let variants = &cache[&rot_key(p.def, &p.rot)];
        let search = |pick: &[usize]| -> Option<(Spot, usize)> {
            if par && pick.len() > 1 {
                let top = AtomicUsize::new(usize::MAX);
                par_map(pick, |&vi| best_spot(&g, &variants[vi], step, None, Some(&top)).map(|sp| (sp, vi))).into_iter().flatten().min()
            } else {
                let mut b: Option<(Spot, usize)> = None;
                for &vi in pick {
                    if let Some(sp) = best_spot(&g, &variants[vi], step, b.map(|x| x.0), None) {
                        b = Some((sp, vi));
                    }
                }
                b
            }
        };
        let all: Vec<usize> = (0..variants.len()).collect();
        let best = match plan.force[i] {
            Some(f) if (f as usize) < variants.len() => search(&[f as usize]).or_else(|| search(&all)),
            _ => search(&all),
        };
        match best {
            None => res.unplaced.push(p.id),
            Some(((_, _, _, gi, gj, gk), vi)) => {
                let vx = &variants[vi];
                g.place(vx, gi, gj, gk);
                let corner = g.corner(gi, gj, gk);
                let pos = corner - vx.origin;
                top_mm = top_mm.max(corner.z + vx.top);
                res.sum_top += corner.z + vx.top;
                res.placed.push(Placement { id: p.id, rot: vx.rot, pos });
                res.variant[i] = Some(vi as u16);
            }
        }
    }
    res.height = top_mm;
    res.density = density(parts, &res, s);
    Some(res)
}

fn density(parts: &[NestPart], res: &NestResult, s: &Settings) -> f64 {
    let vol: f64 = parts.iter().filter(|p| p.locked || res.placed.iter().any(|q| q.id == p.id)).map(|p| p.mesh.volume() * det(&p.rot).abs() * s.scale_xy * s.scale_xy * s.scale_z).sum();
    if res.height > 0.0 {
        vol / (PI * (s.build_diameter / 2.0).powi(2) * res.height)
    } else {
        0.0
    }
}

/// Push the placed parts down (and sideways where that lets them drop further) on a grid four
/// times finer, to win back what the coarse search raster leaves between parts.
fn compact(parts: &[NestPart], res: &mut NestResult, s: &Settings, cancel: &AtomicBool) -> Option<()> {
    let fv = (s.voxel_size / 4.0).max(0.2).min(s.voxel_size);
    if res.placed.is_empty() {
        return Some(());
    }
    let by_id: HashMap<usize, usize> = parts.iter().enumerate().map(|(n, p)| (p.id, n)).collect();
    let mut base = Grid::new(s, fv, res.height + s.top_gap + s.part_gap + 2.0);
    for p in parts.iter().filter(|p| p.locked) {
        let vx = voxelize(&p.mesh, p.rot, s, fv, fv * 2.0 * DIAG);
        if let Some((i, j, k)) = base.cell_at(p.pos + vx.origin) {
            if i + vx.dims.0 <= base.n && j + vx.dims.1 <= base.n && k + vx.dims.2 <= base.w * 64 {
                base.place(&vx, i, j, k);
            }
        }
    }
    // Fine voxels per (shape, final orientation).
    let mut keys: Vec<((usize, [i64; 9]), usize)> = Vec::new();
    for (n, pl) in res.placed.iter().enumerate() {
        let k = rot_key(parts[by_id[&pl.id]].def, &pl.rot);
        if !keys.iter().any(|(x, _)| *x == k) {
            keys.push((k, n));
        }
    }
    let vox = par_map(&keys, |&(_, n)| {
        let pl = &res.placed[n];
        if cancel.load(Ordering::Relaxed) {
            return None;
        }
        Some(Arc::new(voxelize(&parts[by_id[&pl.id]].mesh, pl.rot, s, fv, fv * 2.0 * DIAG)))
    });
    if cancel.load(Ordering::Relaxed) {
        return None;
    }
    let fine: HashMap<(usize, [i64; 9]), Arc<Vox>> = keys.iter().zip(vox).map(|((k, _), v)| (*k, v.unwrap())).collect();
    // (voxels, cell) per placed part; None = cannot be represented on the fine grid, stays put.
    let mut items: Vec<Placed> = Vec::new();
    let mut movable: Vec<bool> = Vec::new();
    let mut g = base.clone();
    for pl in &res.placed {
        let vx = fine[&rot_key(parts[by_id[&pl.id]].def, &pl.rot)].clone();
        let cell = g.cell_at(pl.pos + vx.origin).filter(|&(i, j, k)| i + vx.dims.0 <= g.n && j + vx.dims.1 <= g.n && k + vx.dims.2 <= g.w * 64);
        let ok = cell.is_some();
        let at = cell.unwrap_or((0, 0, 0));
        if ok {
            g.place(&vx, at.0, at.1, at.2);
        }
        movable.push(ok);
        items.push((vx, at));
    }
    let mut moved = vec![false; items.len()];
    for _pass in 0..3 {
        let mut order: Vec<usize> = (0..items.len()).filter(|&n| movable[n]).collect();
        order.sort_by_key(|&n| items[n].1 .2);
        let mut any = false;
        for n in order {
            if cancel.load(Ordering::Relaxed) {
                return None;
            }
            let (vx, (gi, gj, gk)) = items[n].clone();
            let region = (gi, (gi + vx.dims.0).min(g.n), gj, (gj + vx.dims.1).min(g.n));
            g.rebuild(&base, &items, n, region);
            // A part closer than the exact gap (possible after the coarse search) moves to the
            // nearest free spot, up first; if there is none it stays where it is.
            let (gi, gj, gk) = if g.overlaps(&vx, gi, gj, gk) {
                let mut cands: Vec<(usize, isize, isize, isize)> = Vec::new();
                for dz in 0..=8isize {
                    for dx in -8..=8isize {
                        for dy in -8..=8isize {
                            cands.push(((dz * dz * 4 + dx * dx + dy * dy) as usize, dx, dy, dz));
                        }
                    }
                }
                cands.sort();
                let free = cands.iter().find_map(|&(_, dx, dy, dz)| {
                    let (i, j, k) = (gi as isize + dx, gj as isize + dy, gk as isize + dz);
                    (i >= 0 && j >= 0 && !g.overlaps(&vx, i as usize, j as usize, k as usize)).then_some((i as usize, j as usize, k as usize))
                });
                match free {
                    Some(f) => {
                        items[n].1 = f;
                        moved[n] = true;
                        f
                    }
                    None => {
                        g.place(&vx, gi, gj, gk);
                        continue;
                    }
                }
            } else {
                (gi, gj, gk)
            };
            let drop = |g: &Grid, (i, j, k): (usize, usize, usize)| {
                let mut k = k;
                while k > 0 && !g.overlaps(&vx, i, j, k - 1) {
                    k -= 1;
                }
                k
            };
            let mut at = (gi, gj, drop(&g, (gi, gj, gk)));
            for _ in 0..12 {
                let mut better = None;
                'dirs: for (di, dj) in [(-1isize, 0isize), (1, 0), (0, -1), (0, 1)] {
                    for d in [8isize, 4, 2, 1] {
                        let (i, j) = (at.0 as isize + di * d, at.1 as isize + dj * d);
                        if i < 0 || j < 0 || g.overlaps(&vx, i as usize, j as usize, at.2) {
                            continue;
                        }
                        let k = drop(&g, (i as usize, j as usize, at.2));
                        if k < at.2 {
                            better = Some((i as usize, j as usize, k));
                            break 'dirs;
                        }
                    }
                }
                match better {
                    Some(b) => at = b,
                    None => break,
                }
            }
            g.place(&vx, at.0, at.1, at.2);
            if at != (gi, gj, gk) {
                items[n].1 = at;
                moved[n] = true;
                any = true;
            }
        }
        if !any {
            break;
        }
    }
    let mut top = parts.iter().filter(|p| p.locked).map(|p| p.pos.z + placed_shape(&p.mesh, &p.rot, s).bounds().1.z).fold(0.0, f64::max);
    res.sum_top = 0.0;
    for (n, pl) in res.placed.iter_mut().enumerate() {
        let (vx, (i, j, k)) = &items[n];
        if moved[n] {
            pl.pos = g.corner(*i, *j, *k) - vx.origin;
        }
        let t = pl.pos.z + vx.top + vx.origin.z;
        top = top.max(t);
        res.sum_top += t;
    }
    res.height = top;
    res.density = density(parts, res, s);
    Some(())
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
    // A vertical face is a line from above: only the edge distances count (else every point on
    // that line would be "under" it).
    let flat = cross(q[0], q[1], q[2]).abs() > 1e-9;
    if flat && ((d1 >= 0.0 && d2 >= 0.0 && d3 >= 0.0) || (d1 <= 0.0 && d2 <= 0.0 && d3 <= 0.0)) {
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
        // Enough for the first pass in a debug build too (the time limit cuts it off otherwise);
        // the search stops early because one layer on the floor cannot be beaten.
        s.nest_time_limit = 30.0;
        s.nest_angle_step = 90.0;
        let cancel = AtomicBool::new(false);
        let r = nest(&parts, &s, &cancel, &mut |_, _| {}).unwrap();
        assert!(r.unplaced.is_empty());
        // Six 20 mm cubes fit on the floor of a 130 mm cylinder: one layer high.
        assert!(r.height < 3.0 + 20.0 + 2.0, "height {}", r.height);
        let meshes: Vec<(usize, Mesh)> = r.placed.iter().map(|p| (p.id, cube.transformed(&p.rot, p.pos))).collect();
        let mut s2 = s.clone(); if let Ok(g) = std::env::var("CHECKGAP") { s2.part_gap = g.parse().unwrap(); }
        let issues = check(&meshes, &s2, &cancel).unwrap();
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
        // A part far away whose side face lies on the line through the sensor spot is fine.
        let side = cube.transformed(&M3::IDENTITY, v3(-20.0, s.keepout_y + 10.0, 20.0));
        assert!(keepout_issue(0, &side, &s).is_none());
    }
}
#[cfg(test)]
mod scaled {
    use super::*;

    /// The shrink compensation grows parts in place (after rotation, from the bottom up), as the
    /// slicer and the check do. Rotated L shapes must still keep the part gap afterwards.
    #[test]
    fn resume_only_reports_lower_layouts() {
        let cube = Arc::new(crate::geom::cube(20.0).centered());
        // A tower of three cubes: continuing from it must bring them down to the floor.
        let parts: Vec<NestPart> = (0..3)
            .map(|i| NestPart { id: i, def: 0, mesh: cube.clone(), rot: M3::IDENTITY, pos: v3(0.0, 0.0, 15.0 + 30.0 * i as f64), locked: false })
            .collect();
        let mut s = Settings::default();
        s.nest_time_limit = 5.0;
        s.nest_angle_step = 90.0;
        let cancel = AtomicBool::new(false);
        let r = nest_from(&parts, &s, true, &cancel, &mut |_, _| {}).unwrap();
        assert!(r.improved && r.unplaced.is_empty());
        assert!(r.height < 3.0 + 20.0 + 2.0, "height {}", r.height);
        // From that layout nothing lower exists.
        let parts: Vec<NestPart> = r.placed.iter().map(|p| NestPart { id: p.id, def: 0, mesh: cube.clone(), rot: p.rot, pos: p.pos, locked: false }).collect();
        let r2 = nest_from(&parts, &s, true, &cancel, &mut |_, _| {}).unwrap();
        assert!(!r2.improved, "height {} -> {}", r.height, r2.height);
    }

    #[test]
    fn grown_parts_keep_the_gap() {
        let bar = |x: f64, y: f64, z: f64, at: V3| crate::geom::cube(1.0).centered().transformed(&M3([[x, 0.0, 0.0], [0.0, y, 0.0], [0.0, 0.0, z]]), at);
        let mut tris = bar(40.0, 8.0, 30.0, v3(0.0, -10.0, 0.0)).tris;
        tris.extend(bar(8.0, 28.0, 30.0, v3(-16.0, 8.0, 0.0)).tris);
        let l = Arc::new(Mesh { tris });
        let parts: Vec<NestPart> = (0..5).map(|i| NestPart { id: i, def: 0, mesh: l.clone(), rot: M3::IDENTITY, pos: V3::default(), locked: false }).collect();
        let s = Settings { nest_time_limit: 30.0, ..Default::default() };
        let cancel = AtomicBool::new(false);
        let r = nest(&parts, &s, &cancel, &mut |_, _| {}).unwrap();
        assert!(r.unplaced.is_empty());
        let meshes: Vec<(usize, Mesh)> = r.placed.iter().map(|p| (p.id, crate::slice::scale_part(&l.transformed(&p.rot, p.pos), &s))).collect();
        let issues = check(&meshes, &s, &cancel).unwrap();
        assert!(issues.is_empty(), "{issues:?}");
    }
}

#[cfg(test)]
mod bench {
    //! Packing benchmark: `cargo test --release bench_nest -- --ignored --nocapture` (GAP=… part gap, VOX=… voxel size).
    use super::*;
    fn boxm(x: f64, y: f64, z: f64) -> Arc<Mesh> {
        let sc = M3([[x, 0.0, 0.0], [0.0, y, 0.0], [0.0, 0.0, z]]);
        Arc::new(crate::geom::cube(1.0).centered().transformed(&sc, V3::default()))
    }
    fn lshape() -> Arc<Mesh> {
        let mut tris = boxm(40.0, 10.0, 10.0).transformed(&M3::IDENTITY, v3(0.0, -10.0, 0.0)).tris;
        tris.extend(boxm(10.0, 30.0, 10.0).transformed(&M3::IDENTITY, v3(-15.0, 10.0, 0.0)).tris);
        Arc::new(Mesh { tris })
    }
    fn run(name: &str, parts: &[NestPart], rot: NestRotation, t: f64) {
        let mut s = Settings { nest_time_limit: t, nest_rotation: rot, ..Default::default() };
        if let Ok(g) = std::env::var("GAP") {
            s.part_gap = g.parse().unwrap();
        }
        if let Ok(v) = std::env::var("VOX") {
            s.voxel_size = v.parse().unwrap();
        }
        let cancel = AtomicBool::new(false);
        let st = Instant::now();
        let r = nest(parts, &s, &cancel, &mut |_, _| {}).unwrap();
        let el = st.elapsed().as_secs_f64();
        let by: HashMap<usize, &NestPart> = parts.iter().map(|p| (p.id, p)).collect();
        let meshes: Vec<(usize, Mesh)> = r.placed.iter().map(|p| (p.id, crate::slice::scale_part(&by[&p.id].mesh.transformed(&p.rot, p.pos), &s))).collect();
        let issues = check(&meshes, &s, &cancel).unwrap();
        println!("{name}: placed {} unplaced {} height {:.1} density {:.3} tries {} time {el:.1}s issues {}", r.placed.len(), r.unplaced.len(), r.height, r.density, r.tries, issues.len());
    }
    #[test]
    #[ignore]
    fn bench_nest() {
        let ms = [boxm(40.0, 20.0, 10.0), boxm(25.0, 25.0, 25.0), boxm(60.0, 10.0, 8.0), boxm(15.0, 15.0, 30.0), boxm(10.0, 10.0, 10.0), lshape()];
        let mut parts = Vec::new();
        for (d, m) in ms.iter().enumerate() {
            for _ in 0..10 {
                parts.push(NestPart { id: parts.len(), def: d, mesh: m.clone(), rot: M3::IDENTITY, pos: V3::default(), locked: false });
            }
        }
        let bt: f64 = std::env::var("BT").ok().and_then(|x| x.parse().ok()).unwrap_or(30.0);
        run("60 Teile, nur Z", &parts, NestRotation::ZOnly, bt);
        run("60 Teile, frei", &parts, NestRotation::Free, bt);
        if std::env::var("BT").is_ok() { return; }
        let fill: Vec<NestPart> = (0..400).map(|i| NestPart { id: i, def: 0, mesh: ms[0].clone(), rot: M3::IDENTITY, pos: V3::default(), locked: false }).collect();
        run("Auffüllen 40x20x10, nur Z, 20 s", &fill, NestRotation::ZOnly, 20.0);
    }
}

