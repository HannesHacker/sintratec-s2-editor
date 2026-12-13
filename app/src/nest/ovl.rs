//! Overlap minimisation, after the voxel-based 3D nesting of Lamas-Fernandez, Bennell and
//! Martinez-Sykora: lower the target height by one voxel, push every part above it down even if
//! parts overlap then, and move parts one at a time along the axes (or into another orientation)
//! to where they overlap least. Cells where overlap persists get heavier (guided local search),
//! so the parts are pushed out of a local minimum. Once nothing overlaps, the next lower height
//! is tried, until the time is up.

use super::{density, rot_key, Grid, NestPart, NestResult, Placement, Rng, Vox};
use crate::settings::Settings;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Instant;

type Cell = (usize, usize, usize);

struct State<'a> {
    base: &'a Grid,
    /// Raw cells of the parts: how many parts cover each cell, and a bit per covered cell.
    cnt: Vec<u8>,
    occ: Vec<u64>,
    /// Guided local search weight per cell (1 = untouched).
    wt: Vec<u16>,
    zl: usize,
}

impl State<'_> {
    fn idx(&self, i: usize, j: usize) -> usize {
        i * self.base.n + j
    }
    fn add(&mut self, vx: &Vox, (gi, gj, gk): Cell, up: bool) {
        for (ci, cj, bits) in &vx.raw {
            let c = self.idx(gi + ci, gj + cj);
            for (kk, &b) in bits.iter().enumerate() {
                let mut b = b;
                while b != 0 {
                    let t = b.trailing_zeros() as usize;
                    b &= b - 1;
                    let z = gk + kk * 64 + t;
                    if z >= self.zl {
                        continue;
                    }
                    let n = &mut self.cnt[c * self.zl + z];
                    if up {
                        *n = n.saturating_add(1);
                    } else {
                        *n = n.saturating_sub(1);
                    }
                    let w = &mut self.occ[c * self.base.w + z / 64];
                    if *n > 0 {
                        *w |= 1 << (z % 64);
                    } else {
                        *w &= !(1 << (z % 64));
                    }
                }
            }
        }
    }
    /// Overlap of the grown part at `at` with the raw cells of the others, weighted or not.
    /// `bump` raises the weight of every overlapped cell instead.
    fn pen(&mut self, vx: &Vox, (gi, gj, gk): Cell, weighted: bool, bump: bool) -> u64 {
        let (ws, bs) = (gk / 64, gk % 64);
        let w = self.base.w;
        let mut sum = 0u64;
        for (ci, cj, bits) in &vx.cols {
            let c = self.idx(gi + ci, gj + cj);
            for (kk, &b) in bits.iter().enumerate() {
                if b == 0 {
                    continue;
                }
                for (t, part) in [(kk + ws, b << bs), (kk + ws + 1, if bs > 0 { b >> (64 - bs) } else { 0 })] {
                    if t >= w || part == 0 {
                        continue;
                    }
                    let mut hit = self.occ[c * w + t] & part;
                    while hit != 0 {
                        let z = t * 64 + hit.trailing_zeros() as usize;
                        hit &= hit - 1;
                        let k = c * self.zl + z;
                        let n = self.cnt[k] as u64;
                        if bump {
                            self.wt[k] = self.wt[k].saturating_add(1);
                        }
                        sum += if weighted { n * self.wt[k] as u64 } else { n };
                    }
                }
            }
        }
        sum
    }
}

struct Item {
    part: usize,
    var: usize,
    at: Cell,
}

fn raw_cells(vx: &Vox) -> u64 {
    vx.raw.iter().flat_map(|(_, _, b)| b.iter()).map(|w| w.count_ones() as u64).sum()
}

/// Highest cell height at which the part stays below `height` mm.
fn kmax(g: &Grid, vx: &Vox, height: f64) -> Option<usize> {
    let k = ((height - vx.top - g.lo.z) / g.v + 1e-9).floor();
    (k >= 0.0).then_some(k as usize)
}

fn fits(g: &Grid, vx: &Vox, (i, j, k): Cell, km: usize) -> bool {
    k <= km && !g.overlaps(vx, i, j, k)
}

/// Lower `start` (a complete layout on `base`'s grid) by overlap minimisation until `deadline`.
/// None when it found nothing lower.
#[allow(clippy::too_many_arguments)]
pub(super) fn run(
    parts: &[NestPart],
    start: &NestResult,
    cache: &HashMap<(usize, [i64; 9]), Arc<Vec<Vox>>>,
    base: &Grid,
    s: &Settings,
    cancel: &AtomicBool,
    deadline: Instant,
    seed: u64,
) -> Option<NestResult> {
    if !start.unplaced.is_empty() || start.placed.len() < 2 {
        return None;
    }
    let by_id: HashMap<usize, usize> = parts.iter().enumerate().map(|(n, p)| (p.id, n)).collect();
    let vars = |i: usize| &cache[&rot_key(parts[i].def, &parts[i].rot)];
    let mut items: Vec<Item> = Vec::new();
    for pl in &start.placed {
        let i = by_id[&pl.id];
        let var = start.variant[i]? as usize;
        let vx = &vars(i)[var];
        items.push(Item { part: i, var, at: base.cell_at(pl.pos + vx.origin)? });
    }
    let zl = base.w * 64;
    let cells = base.n * base.n;
    let mut st = State { base, cnt: vec![0; cells * zl], occ: vec![0; cells * base.w], wt: vec![1; cells * zl], zl };
    for it in &items {
        st.add(&vars(it.part)[it.var], it.at, true);
    }
    let mut rng = Rng(seed | 1);
    let top_of = |it: &Item| base.corner(it.at.0, it.at.1, it.at.2).z + vars(it.part)[it.var].top;
    let mut height = items.iter().map(top_of).fold(0.0, f64::max);
    let mut best: Option<Vec<(usize, Cell)>> = None;
    let halt = || cancel.load(Ordering::Relaxed) || Instant::now() >= deadline;
    'lower: while !halt() {
        let target = height - base.v;
        // Push everything above the target down to it.
        for it in &mut items {
            let vx = &vars(it.part)[it.var];
            let km = kmax(base, vx, target)?;
            if it.at.2 > km {
                st.add(vx, it.at, false);
                it.at.2 = km;
                if base.overlaps(vx, it.at.0, it.at.1, it.at.2) {
                    return finish(parts, start, &items, best, vars, base, s); // the floor is reached
                }
                st.add(vx, it.at, true);
            }
        }
        st.wt.iter_mut().for_each(|w| *w = 1);
        let mut stall = 0;
        loop {
            if halt() {
                break 'lower;
            }
            // (the grown part always covers its own raw cells once)
            let over: Vec<usize> = (0..items.len())
                .filter(|&n| {
                    let vx = &vars(items[n].part)[items[n].var];
                    st.pen(vx, items[n].at, false, false) > raw_cells(vx)
                })
                .collect();
            if over.is_empty() {
                height = items.iter().map(top_of).fold(0.0, f64::max);
                best = Some(items.iter().map(|it| (it.var, it.at)).collect());
                continue 'lower;
            }
            if stall > 40 * items.len() {
                break 'lower; // this height looks out of reach
            }
            let n = over[rng.below(over.len())];
            let (part, var0, at0) = (items[n].part, items[n].var, items[n].at);
            let vs = vars(part);
            st.add(&vs[var0], at0, false);
            let p0 = st.pen(&vs[var0], at0, true, false);
            let mut bestm = (p0, var0, at0);
            let mut starts = vec![(var0, at0)];
            if vs.len() > 1 && rng.below(4) == 0 {
                // Another orientation, centred where the part is now.
                let v = rng.below(vs.len());
                let (a, b) = (&vs[var0], &vs[v]);
                let shift = |p: usize, da: usize, db: usize| (p as i64 + (da as i64 - db as i64) / 2).max(0) as usize;
                let km = kmax(base, b, target).unwrap_or(0);
                let at = (shift(at0.0, a.dims.0, b.dims.0), shift(at0.1, a.dims.1, b.dims.1), shift(at0.2, a.dims.2, b.dims.2).min(km));
                if fits(base, b, at, km) {
                    let p = st.pen(b, at, true, false);
                    if p < bestm.0 {
                        bestm = (p, v, at);
                    }
                    starts.push((v, at));
                }
            }
            for (v, at) in starts {
                let vx = &vs[v];
                let km = match kmax(base, vx, target) {
                    Some(k) => k,
                    None => continue,
                };
                let mut axes = [0usize, 1, 2];
                for a in (1..3).rev() {
                    axes.swap(a, rng.below(a + 1));
                }
                let mut cur = at;
                for ax in axes {
                    let range = match ax {
                        0 => base.n.saturating_sub(vx.dims.0),
                        1 => base.n.saturating_sub(vx.dims.1),
                        _ => km,
                    };
                    let mut local = (u64::MAX, cur);
                    for t in 0..=range {
                        let c = match ax {
                            0 => (t, cur.1, cur.2),
                            1 => (cur.0, t, cur.2),
                            _ => (cur.0, cur.1, t),
                        };
                        if !fits(base, vx, c, km) {
                            continue;
                        }
                        let p = st.pen(vx, c, true, false);
                        if p < local.0 || (p == local.0 && rng.below(2) == 0) {
                            local = (p, c);
                        }
                    }
                    if local.0 < u64::MAX {
                        cur = local.1;
                        if local.0 < bestm.0 {
                            bestm = (local.0, v, cur);
                        }
                    }
                }
            }
            let (p1, v1, at1) = bestm;
            items[n].var = v1;
            items[n].at = at1;
            if p1 >= p0 {
                stall += 1;
                st.pen(&vs[v1], at1, true, true); // make the cells it is stuck in heavier
            } else {
                stall = stall.saturating_sub(1);
            }
            st.add(&vs[v1], at1, true);
        }
    }
    finish(parts, start, &items, best, vars, base, s)
}

fn finish<'a>(
    parts: &[NestPart],
    start: &NestResult,
    items: &[Item],
    best: Option<Vec<(usize, Cell)>>,
    vars: impl Fn(usize) -> &'a Arc<Vec<Vox>>,
    base: &Grid,
    s: &Settings,
) -> Option<NestResult> {
    let best = best?;
    let mut res = NestResult { variant: start.variant.clone(), tries: start.tries, ..Default::default() };
    let mut top = parts.iter().filter(|p| p.locked).map(|p| p.pos.z + super::placed_shape(&p.mesh, &p.rot, s).bounds().1.z).fold(0.0, f64::max);
    for (it, &(var, (i, j, k))) in items.iter().zip(&best) {
        let vx = &vars(it.part)[var];
        let corner = base.corner(i, j, k);
        let t = corner.z + vx.top;
        top = top.max(t);
        res.sum_top += t;
        res.placed.push(Placement { id: parts[it.part].id, rot: vx.rot, pos: corner - vx.origin });
        res.variant[it.part] = Some(var as u16);
    }
    res.height = top;
    res.density = density(parts, &res, s);
    Some(res)
}
