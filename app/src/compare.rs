//! Compares two print jobs feature by feature, to check the editor's slicer against files
//! written by Central 2 (`samples/central/`). Parts are usually placed differently in both
//! programs, so positions are compared after removing the XY offset between the jobs.
//!
//! Reference pairs: `samples/central/<name>.stl` + `<name>_<profile id>.amprint` (sliced in
//! Central with that profile). The test slices the STL with the same profile and prints the
//! report: `cargo test central_reference -- --nocapture`. Central moves the hatch grid and the
//! seams randomly every layer, so the files are never byte-identical; the test compares what
//! follows from them instead.

use crate::amprint::{Job, Rec, TYPE_CONTOUR, TYPE_HATCH};

type P2 = (f64, f64);

#[derive(Clone, Debug)]
pub struct Loop {
    pub pts: Vec<P2>,
    pub area: f64,
    pub centroid: P2,
    pub size: P2,
}

/// One body seen through the layers: its contour loop at the same place in consecutive layers.
#[derive(Clone, Debug)]
pub struct Part {
    pub centroid: P2,
    pub size: P2,
    pub area: f64,
    pub first: usize,
    pub last: usize,
    /// Contour start point (relative to the centroid) per layer, to see whether the seam moves.
    pub starts: Vec<P2>,
}

#[derive(Debug, Default)]
pub struct Features {
    pub layers: usize,
    pub material: u32,
    pub parts: Vec<Part>,
    pub angle_even: f64,
    pub angle_odd: f64,
    pub spacing: f64,
    /// Median distance of hatch ends to the nearest contour (mm).
    pub hatch_gap: f64,
    pub hatch_lines: usize,
    pub hatch_power: Vec<i32>,
    pub hatch_speed: Vec<i32>,
    pub contour_power: Vec<i32>,
    pub contour_speed: Vec<i32>,
    pub jump_speed: Vec<i32>,
    /// Laser-off moves inside the hatch at scan speed (run-in/overrun) and their median length.
    pub idle_moves: usize,
    pub idle_len: f64,
    pub ccw_share: f64,
    pub hatch_first: bool,
    /// Direction of the first hatch line and the direction the lines follow each other in,
    /// layers 0–3 (degrees, 0–360).
    pub scan_dirs: Vec<f64>,
    pub sweep_dirs: Vec<f64>,
    /// Share of layers whose contours run from the top (largest Y) down.
    pub top_down: f64,
    /// Whether the first hatch line of a layer starts without run-in.
    pub first_without_runin: bool,
    pub burn_mm: f64,
    pub jump_mm: f64,
}

fn mm(r: &Rec) -> P2 {
    (r.x as f64 / 1000.0, r.y as f64 / 1000.0)
}

fn median(mut v: Vec<f64>) -> f64 {
    if v.is_empty() {
        return f64::NAN;
    }
    v.sort_by(|a, b| a.total_cmp(b));
    v[v.len() / 2]
}

fn distinct(mut v: Vec<i32>) -> Vec<i32> {
    v.sort();
    v.dedup();
    v
}

/// Contour loops of a layer: each starts with a laser-off record.
pub fn loops(layer: &[Rec]) -> Vec<Loop> {
    let mut out: Vec<Vec<P2>> = Vec::new();
    for r in layer.iter().filter(|r| r.typ == TYPE_CONTOUR) {
        if r.power == 0 || out.is_empty() {
            out.push(Vec::new());
        }
        out.last_mut().unwrap().push(mm(r));
    }
    out.into_iter()
        .filter(|p| p.len() >= 3)
        .map(|pts| {
            let (mut a, mut cx, mut cy) = (0.0, 0.0, 0.0);
            for w in pts.windows(2) {
                let c = w[0].0 * w[1].1 - w[1].0 * w[0].1;
                a += c;
                cx += (w[0].0 + w[1].0) * c;
                cy += (w[0].1 + w[1].1) * c;
            }
            a /= 2.0;
            let centroid = if a.abs() > 1e-9 { (cx / (6.0 * a), cy / (6.0 * a)) } else { pts[0] };
            let (x0, x1) = pts.iter().fold((f64::MAX, f64::MIN), |m, p| (m.0.min(p.0), m.1.max(p.0)));
            let (y0, y1) = pts.iter().fold((f64::MAX, f64::MIN), |m, p| (m.0.min(p.1), m.1.max(p.1)));
            Loop { pts, area: a, centroid, size: (x1 - x0, y1 - y0) }
        })
        .collect()
}

fn seg_dist(p: P2, a: P2, b: P2) -> f64 {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let l2 = dx * dx + dy * dy;
    let t = if l2 > 0.0 { (((p.0 - a.0) * dx + (p.1 - a.1) * dy) / l2).clamp(0.0, 1.0) } else { 0.0 };
    (p.0 - a.0 - t * dx).hypot(p.1 - a.1 - t * dy)
}

pub fn features(job: &Job) -> Features {
    let mut f = Features { layers: job.layers.len(), material: job.material_id, hatch_first: true, ..Default::default() };
    let (mut even, mut odd, mut spacing, mut gaps, mut idle) = (vec![], vec![], vec![], vec![], vec![]);
    let (mut hp, mut hs, mut cp, mut cs, mut js) = (vec![], vec![], vec![], vec![], vec![]);
    let (mut ccw, mut nloops) = (0usize, 0usize);
    let (mut td, mut td_n) = (0usize, 0usize);
    let mut first_plain = 0usize;
    for (li, layer) in job.layers.iter().enumerate() {
        let lps = loops(layer);
        // Parts: a loop joins the part whose loop of an earlier layer lies at the same place.
        for lp in &lps {
            nloops += 1;
            if lp.area > 0.0 {
                ccw += 1;
            }
            let start = (lp.pts[0].0 - lp.centroid.0, lp.pts[0].1 - lp.centroid.1);
            let hit = f.parts.iter_mut().find(|p| {
                p.last + 1 >= li
                    && (p.centroid.0 - lp.centroid.0).hypot(p.centroid.1 - lp.centroid.1) < 0.5
                    && (p.area.abs() - lp.area.abs()).abs() < 0.2 * p.area.abs().max(1e-6)
            });
            match hit {
                Some(p) if p.last != li => {
                    p.last = li;
                    p.starts.push(start);
                }
                Some(_) => {}
                None => f.parts.push(Part { centroid: lp.centroid, size: lp.size, area: lp.area, first: li, last: li, starts: vec![start] }),
            }
        }
        if lps.len() > 1 {
            td_n += 1;
            let top = |l: &Loop| l.pts.iter().map(|p| p.1).fold(f64::MIN, f64::max);
            if lps.windows(2).all(|w| top(&w[0]) >= top(&w[1]) - 1e-6) {
                td += 1;
            }
        }
        if let Some(b) = layer.iter().position(|r| r.typ == TYPE_HATCH && r.power > 0) {
            if b == 1 {
                first_plain += 1;
            }
        }
        let contour: Vec<(P2, P2)> = lps.iter().flat_map(|l| l.pts.windows(2).map(|w| (w[0], w[1])).collect::<Vec<_>>()).collect();
        let mut segs: Vec<(P2, P2)> = Vec::new();
        let mut seen_contour = false;
        for (i, r) in layer.iter().enumerate() {
            if r.typ == TYPE_CONTOUR {
                seen_contour = true;
                if r.power > 0 {
                    cp.push(r.power);
                    cs.push(r.speed);
                }
            } else if r.typ == TYPE_HATCH && seen_contour {
                f.hatch_first = false;
            }
            if i == 0 {
                continue;
            }
            let (a, b) = (mm(&layer[i - 1]), mm(r));
            let d = (b.0 - a.0).hypot(b.1 - a.1);
            if r.power > 0 {
                f.burn_mm += d;
                if r.typ == TYPE_HATCH {
                    segs.push((a, b));
                    hp.push(r.power);
                    hs.push(r.speed);
                }
            } else {
                f.jump_mm += d;
            }
        }
        // Jump speed: the fastest laser-off speed; slower laser-off hatch moves are run-in/overrun.
        let jump = layer.iter().filter(|r| r.power == 0).map(|r| r.speed).max();
        if let Some(j) = jump {
            js.push(j);
            for (i, r) in layer.iter().enumerate().skip(1) {
                if r.typ == TYPE_HATCH && r.power == 0 && r.speed < j && layer[i - 1].typ == TYPE_HATCH {
                    let a = mm(&layer[i - 1]);
                    idle.push((mm(r).0 - a.0).hypot(mm(r).1 - a.1));
                }
            }
        }
        f.hatch_lines += segs.len();
        let long: Vec<&(P2, P2)> = segs.iter().filter(|s| (s.1 .0 - s.0 .0).hypot(s.1 .1 - s.0 .1) > 0.5).collect();
        if long.is_empty() {
            continue;
        }
        let ang = median(long.iter().map(|s| (s.1 .1 - s.0 .1).atan2(s.1 .0 - s.0 .0).to_degrees().rem_euclid(180.0)).collect());
        if li % 2 == 0 { even.push(ang) } else { odd.push(ang) }
        if li < 4 {
            // Scan direction: the first line longer than 0.5 mm, turned back if it is an odd line.
            let k = segs.iter().position(|s| (s.1 .0 - s.0 .0).hypot(s.1 .1 - s.0 .1) > 0.5).unwrap();
            let s0 = segs[k];
            let mut a = (s0.1 .1 - s0.0 .1).atan2(s0.1 .0 - s0.0 .0).to_degrees();
            let rad = ang.to_radians();
            let nn = (-rad.sin(), rad.cos());
            let c = |s: &(P2, P2)| s.0 .0 * nn.0 + s.0 .1 * nn.1;
            let mut lines_before = 0;
            for w in segs[..=k].windows(2) {
                if (c(&w[1]) - c(&w[0])).abs() > 0.01 {
                    lines_before += 1;
                }
            }
            if lines_before % 2 == 1 {
                a += 180.0;
            }
            f.scan_dirs.push(a.rem_euclid(360.0).round());
            let sweep = if c(segs.last().unwrap()) > c(&segs[0]) { nn } else { (-nn.0, -nn.1) };
            f.sweep_dirs.push(sweep.1.atan2(sweep.0).to_degrees().rem_euclid(360.0).round());
        }
        let n = (-ang.to_radians().sin(), ang.to_radians().cos());
        let mut cs_: Vec<f64> = long.iter().map(|s| (s.0 .0 + s.1 .0) / 2.0 * n.0 + (s.0 .1 + s.1 .1) / 2.0 * n.1).collect();
        cs_.sort_by(|a, b| a.total_cmp(b));
        let diffs: Vec<f64> = cs_.windows(2).map(|w| w[1] - w[0]).filter(|d| *d > 0.01 && *d < 1.0).collect();
        spacing.push(median(diffs));
        if !contour.is_empty() {
            for s in segs.iter().step_by(7) {
                for p in [s.0, s.1] {
                    gaps.push(contour.iter().map(|c| seg_dist(p, c.0, c.1)).fold(f64::MAX, f64::min));
                }
            }
        }
    }
    f.angle_even = median(even);
    f.angle_odd = median(odd);
    f.spacing = median(spacing);
    f.hatch_gap = median(gaps);
    f.idle_moves = idle.len();
    f.idle_len = median(idle);
    f.hatch_power = distinct(hp);
    f.hatch_speed = distinct(hs);
    f.contour_power = distinct(cp);
    f.contour_speed = distinct(cs);
    f.jump_speed = distinct(js);
    f.top_down = if td_n > 0 { td as f64 / td_n as f64 } else { f64::NAN };
    f.first_without_runin = first_plain * 2 > f.layers;
    f.ccw_share = if nloops > 0 { ccw as f64 / nloops as f64 } else { f64::NAN };
    f
}

/// Share of layer changes where a part's contour starts at another point.
fn seam_moves(p: &Part) -> f64 {
    if p.starts.len() < 2 {
        return 0.0;
    }
    let moved = p.starts.windows(2).filter(|w| (w[0].0 - w[1].0).hypot(w[0].1 - w[1].1) > 0.05).count();
    moved as f64 / (p.starts.len() - 1) as f64
}

pub struct Row {
    pub name: String,
    pub central: String,
    pub editor: String,
    pub ok: bool,
}

fn row(name: impl Into<String>, central: impl Into<String>, editor: impl Into<String>, ok: bool) -> Row {
    Row { name: name.into(), central: central.into(), editor: editor.into(), ok }
}

fn close(a: f64, b: f64, tol: f64) -> bool {
    (a - b).abs() <= tol
}

fn list(v: &[i32]) -> String {
    v.iter().map(|x| x.to_string()).collect::<Vec<_>>().join(", ")
}

/// Pairs the parts of both jobs by contour area and layer range (independent of position, so a
/// mirrored or turned job still pairs up).
fn pair(a: &[Part], b: &[Part]) -> Vec<(usize, usize)> {
    let mut used = vec![false; b.len()];
    let mut out = Vec::new();
    let mut order: Vec<usize> = (0..a.len()).collect();
    order.sort_by(|&i, &j| a[j].area.abs().total_cmp(&a[i].area.abs()));
    for i in order {
        let best = (0..b.len()).filter(|&j| !used[j]).min_by(|&j, &k| {
            let c = |j: usize| (a[i].area.abs() - b[j].area.abs()).abs() / a[i].area.abs().max(1e-6) + (a[i].last as f64 - b[j].last as f64).abs() * 0.01;
            c(j).total_cmp(&c(k))
        });
        if let Some(j) = best {
            used[j] = true;
            out.push((i, j));
        }
    }
    out
}

/// Feature-by-feature comparison of a Central job (`c`) with the editor's (`e`).
pub fn compare(c: &Job, e: &Job) -> Vec<Row> {
    let (fc, fe) = (features(c), features(e));
    let mut rows = vec![
        row("Schichtzahl", fc.layers.to_string(), fe.layers.to_string(), fc.layers == fe.layers),
        row("Material-ID", fc.material.to_string(), fe.material.to_string(), fc.material == fe.material),
        row("Teile (Konturen über die Schichten)", fc.parts.len().to_string(), fe.parts.len().to_string(), fc.parts.len() == fe.parts.len()),
    ];
    let pairs = pair(&fc.parts, &fe.parts);
    if !pairs.is_empty() {
        let n = pairs.len() as f64;
        let mean = |f: &dyn Fn(&(usize, usize)) -> P2| {
            let s = pairs.iter().map(f).fold((0.0, 0.0), |a, p| (a.0 + p.0, a.1 + p.1));
            (s.0 / n, s.1 / n)
        };
        let mc = mean(&|&(i, _)| fc.parts[i].centroid);
        let me = mean(&|&(_, j)| fe.parts[j].centroid);
        rows.push(row("XY-Versatz Central − Editor (nur Info)", format!("{:+.3} / {:+.3} mm", mc.0 - me.0, mc.1 - me.1), "", true));
        // Linear map from editor to Central around the centres: identity = same axes and scale.
        let (mut sxx, mut sxy, mut syx, mut syy, mut oxx, mut oxy, mut oyy) = (0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0);
        for &(i, j) in &pairs {
            let r = (fc.parts[i].centroid.0 - mc.0, fc.parts[i].centroid.1 - mc.1);
            let o = (fe.parts[j].centroid.0 - me.0, fe.parts[j].centroid.1 - me.1);
            sxx += r.0 * o.0;
            sxy += r.0 * o.1;
            syx += r.1 * o.0;
            syy += r.1 * o.1;
            oxx += o.0 * o.0;
            oxy += o.0 * o.1;
            oyy += o.1 * o.1;
        }
        let det = oxx * oyy - oxy * oxy;
        if pairs.len() >= 3 && det.abs() > 1e-3 {
            let a = [(sxx * oyy - sxy * oxy) / det, (sxy * oxx - sxx * oxy) / det, (syx * oyy - syy * oxy) / det, (syy * oxx - syx * oxy) / det];
            let ok = close(a[0], 1.0, 0.002) && close(a[3], 1.0, 0.002) && a[1].abs() < 0.002 && a[2].abs() < 0.002;
            let what = if a[0] * a[3] - a[1] * a[2] < 0.0 {
                " (gespiegelt)"
            } else if a[1].abs() > 0.1 {
                " (gedreht)"
            } else {
                ""
            };
            rows.push(row(
                "Achsen und Maßstab (Abbildung Editor → Central)",
                format!("x' = {:.4}x {:+.4}y, y' = {:+.4}x {:.4}y{}", a[0], a[1], a[2], a[3], what),
                "Soll: x' = 1x, y' = 1y",
                ok,
            ));
        } else {
            rows.push(row("Achsen und Maßstab", "braucht ≥ 3 Teile, nicht auf einer Linie", "", true));
        }
        for (k, &(i, j)) in pairs.iter().enumerate() {
            let (pc, pe) = (&fc.parts[i], &fe.parts[j]);
            let name = format!("Teil {} ({:.2} × {:.2} mm)", k + 1, pc.size.0, pc.size.1);
            let dc = (pc.centroid.0 - mc.0, pc.centroid.1 - mc.1);
            let de = (pe.centroid.0 - me.0, pe.centroid.1 - me.1);
            let dpos = (dc.0 - de.0).hypot(dc.1 - de.1);
            rows.push(row(format!("{name}: Lage zur Mitte"), format!("{:+.3} / {:+.3} mm", dc.0, dc.1), format!("{:+.3} / {:+.3} mm", de.0, de.1), dpos <= 0.02));
            let ds = (pc.size.0 - pe.size.0, pc.size.1 - pe.size.1);
            rows.push(row(
                format!("{name}: Konturmaß (Δ/2 = Konturversatz-Unterschied)"),
                format!("{:.3} × {:.3} mm", pc.size.0, pc.size.1),
                format!("{:.3} × {:.3} mm (Δ/2 {:+.3} / {:+.3})", pe.size.0, pe.size.1, ds.0 / 2.0, ds.1 / 2.0),
                ds.0.abs() <= 0.01 && ds.1.abs() <= 0.01,
            ));
            rows.push(row(format!("{name}: Schichten"), format!("{}–{}", pc.first, pc.last), format!("{}–{}", pe.first, pe.last), pc.first == pe.first && pc.last == pe.last));
            let (sc, se) = (seam_moves(pc), seam_moves(pe));
            rows.push(row(format!("{name}: Konturstart wandert"), format!("{:.0} % der Schichten", sc * 100.0), format!("{:.0} %", se * 100.0), close(sc, se, 0.25)));
        }
    }
    rows.push(row("Schraffurwinkel gerade Schichten", format!("{:.1}°", fc.angle_even), format!("{:.1}°", fe.angle_even), close(fc.angle_even, fe.angle_even, 0.5)));
    rows.push(row("Schraffurwinkel ungerade Schichten", format!("{:.1}°", fc.angle_odd), format!("{:.1}°", fe.angle_odd), close(fc.angle_odd, fe.angle_odd, 0.5)));
    rows.push(row("Schraffurabstand", format!("{:.4} mm", fc.spacing), format!("{:.4} mm", fe.spacing), close(fc.spacing, fe.spacing, 0.002)));
    rows.push(row("Abstand Schraffurende – Kontur", format!("{:.3} mm", fc.hatch_gap), format!("{:.3} mm", fe.hatch_gap), close(fc.hatch_gap, fe.hatch_gap, 0.01)));
    let lines_ok = (fc.hatch_lines as f64 - fe.hatch_lines as f64).abs() <= 0.01 * fc.hatch_lines.max(1) as f64;
    rows.push(row("Schraffurlinien gesamt", fc.hatch_lines.to_string(), fe.hatch_lines.to_string(), lines_ok));
    let dirs = |v: &[f64]| v.iter().map(|a| format!("{a:.0}°")).collect::<Vec<_>>().join(", ");
    let same_dirs = |a: &[f64], b: &[f64]| a.len() == b.len() && a.iter().zip(b).all(|(x, y)| ((x - y + 540.0) % 360.0 - 180.0).abs() < 1.0);
    rows.push(row("Scanrichtung erste Linie, Schicht 0–3", dirs(&fc.scan_dirs), dirs(&fe.scan_dirs), same_dirs(&fc.scan_dirs, &fe.scan_dirs)));
    rows.push(row("Linienfolge (Vorschub), Schicht 0–3", dirs(&fc.sweep_dirs), dirs(&fe.sweep_dirs), same_dirs(&fc.sweep_dirs, &fe.sweep_dirs)));
    rows.push(row("Erste Linie der Schicht ohne Vorlauf", fc.first_without_runin.to_string(), fe.first_without_runin.to_string(), fc.first_without_runin == fe.first_without_runin));
    rows.push(row("Konturen von oben (größtes Y) nach unten", format!("{:.0} % der Schichten", fc.top_down * 100.0), format!("{:.0} %", fe.top_down * 100.0), close(fc.top_down, fe.top_down, 0.05)));
    rows.push(row("Schraffur vor Kontur", fc.hatch_first.to_string(), fe.hatch_first.to_string(), fc.hatch_first == fe.hatch_first));
    rows.push(row("Leistung Schraffur", list(&fc.hatch_power), list(&fe.hatch_power), fc.hatch_power == fe.hatch_power));
    rows.push(row("Geschwindigkeit Schraffur", list(&fc.hatch_speed), list(&fe.hatch_speed), fc.hatch_speed == fe.hatch_speed));
    rows.push(row("Leistung Kontur", list(&fc.contour_power), list(&fe.contour_power), fc.contour_power == fe.contour_power));
    rows.push(row("Geschwindigkeit Kontur", list(&fc.contour_speed), list(&fe.contour_speed), fc.contour_speed == fe.contour_speed));
    rows.push(row("Geschwindigkeit Sprung", list(&fc.jump_speed), list(&fe.jump_speed), fc.jump_speed == fe.jump_speed));
    let idle_ok = (fc.idle_moves as f64 - fe.idle_moves as f64).abs() <= 0.01 * fc.idle_moves.max(1) as f64
        && (fc.idle_moves == 0 || close(fc.idle_len, fe.idle_len, 0.05));
    let fmt_idle = |f: &Features| if f.idle_moves == 0 { "keine".to_string() } else { format!("{} × {:.2} mm", f.idle_moves, f.idle_len) };
    rows.push(row("Vor-/Nachlauf ohne Laser (Schraffur, Scan-Tempo)", fmt_idle(&fc), fmt_idle(&fe), idle_ok));
    rows.push(row("Konturen gegen den Uhrzeigersinn", format!("{:.0} %", fc.ccw_share * 100.0), format!("{:.0} %", fe.ccw_share * 100.0), close(fc.ccw_share, fe.ccw_share, 0.05)));
    rows.push(row("Belichtete Strecke", format!("{:.0} mm", fc.burn_mm), format!("{:.0} mm", fe.burn_mm), close(fc.burn_mm, fe.burn_mm, 0.02 * fc.burn_mm)));
    rows.push(row("Sprungstrecke (nur Info)", format!("{:.0} mm", fc.jump_mm), format!("{:.0} mm", fe.jump_mm), true));
    rows
}

pub fn report(title: &str, rows: &[Row]) -> String {
    let mut s = format!("== {title} ==\n");
    let w = rows.iter().map(|r| r.name.chars().count()).max().unwrap_or(0);
    for r in rows {
        let pad = w - r.name.chars().count();
        s += &format!("{} {}{}  Central: {}  |  Editor: {}\n", if r.ok { "OK  " } else { "ABW " }, r.name, " ".repeat(pad), r.central, r.editor);
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::Settings;
    use std::path::Path;
    use std::sync::atomic::AtomicBool;

    /// Differences to Central that are known and not (yet) built into the editor. The test
    /// reports them but does not fail; every other difference fails it.
    /// Central moves the hatch grid and the contour seams by random amounts every layer, so
    /// the files can't be identical byte for byte; the test compares what follows from them.
    const KNOWN: &[&str] = &[];

    #[test]
    fn central_reference() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../samples/central");
        let mut found = 0;
        let mut failed = Vec::new();
        let mut entries: Vec<_> = std::fs::read_dir(&dir).map(|d| d.flatten().map(|e| e.path()).collect()).unwrap_or_default();
        entries.sort();
        for path in entries.iter().filter(|p| p.extension().is_some_and(|x| x == "amprint")) {
            let stem = path.file_stem().unwrap().to_string_lossy().to_string();
            let Some((name, id)) = stem.rsplit_once('_') else { continue };
            let (Ok(id), stl) = (id.parse::<u32>(), dir.join(format!("{name}.stl"))) else { continue };
            let central = crate::amprint::read_file(path).unwrap().job;
            let mesh = crate::geom::load_mesh(&stl).unwrap_or_else(|e| panic!("{}: {e}", stl.display()));
            let mut s = Settings::default();
            crate::profiles::by_id(id).unwrap_or_else(|| panic!("Profil {id} unbekannt")).apply(&mut s);
            let r = crate::slice::slice(&[mesh], &s, "printJob", &AtomicBool::new(false), &mut |_| {}).unwrap();
            let rows = compare(&central, &r.job);
            println!("{}", report(&format!("{stem} (Profil {id})"), &rows));
            for row in rows.iter().filter(|r| !r.ok && !KNOWN.iter().any(|k| r.name.contains(k))) {
                failed.push(format!("{stem}: {} (Central {} / Editor {})", row.name, row.central, row.editor));
            }
            found += 1;
        }
        assert!(found > 0, "keine Referenz in {}", dir.display());
        assert!(failed.is_empty(), "Abweichungen zu Central:\n{}", failed.join("\n"));
    }

    #[test]
    fn same_job_matches_itself_and_mirror_is_found() {
        let cube = |x: f64, y: f64, s: f64| crate::geom::cube(s).transformed(&crate::geom::M3::IDENTITY, crate::geom::v3(x, y, 0.0));
        let mut s = Settings::default();
        (s.scale_xy, s.scale_z) = (1.0, 1.0);
        let parts = [cube(0.0, 0.0, 10.0), cube(30.0, 0.0, 5.0), cube(0.0, 30.0, 2.0)];
        let job = crate::slice::slice(&parts, &s, "T", &AtomicBool::new(false), &mut |_| {}).unwrap().job;
        assert!(compare(&job, &job).iter().all(|r| r.ok));
        let mut mirrored = job.clone();
        for l in &mut mirrored.layers {
            for r in l {
                r.y = -r.y;
            }
        }
        let rows = compare(&mirrored, &job);
        let axes = rows.iter().find(|r| r.name.starts_with("Achsen")).unwrap();
        assert!(!axes.ok && axes.central.contains("gespiegelt"), "{}", axes.central);
    }
}
