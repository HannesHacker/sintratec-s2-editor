//! The print-job editor: prepare (load, orient, nest, place) and preview (layers) for the S2.
//! Heavy steps run on a background thread with progress and cancel; the window keeps drawing.

mod panels;
mod preview;
mod qty;
mod view;
mod widgets;

pub use widgets::{demo_box, demo_cylinder};
use preview::burn_length_units;
use widgets::*;

use crate::amprint::{self, Job, TYPE_CONTOUR, TYPE_HATCH};
use crate::geom::{self, v3, Mesh, M3, V3};
use crate::gpu3d;
use crate::nest::{self, Issue, NestPart, NestResult};
use crate::orient::{self, Orientation};
use crate::profiles;
use crate::project::{self, Inst, Project};
use crate::settings::{self, NestRotation, OrientProfile, Prefs, Settings};
use crate::slice::{self, SliceResult};
use crate::theme;
use crate::update;
use crate::lan;
use crate::view3d::{self, Camera, TriBatch};
use eframe::egui::{self, Align, Color32, Key, Layout, PointerButton, Pos2, Rect, Sense, Stroke, Vec2};
use std::collections::BTreeSet;
use std::f64::consts::PI;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Mutex};

const PALETTE: [Color32; 8] = [
    Color32::from_rgb(90, 160, 230),
    Color32::from_rgb(240, 170, 60),
    Color32::from_rgb(120, 200, 120),
    Color32::from_rgb(200, 120, 220),
    Color32::from_rgb(80, 200, 200),
    Color32::from_rgb(230, 120, 120),
    Color32::from_rgb(200, 200, 90),
    Color32::from_rgb(160, 160, 240),
];

enum Outcome {
    Loaded(Vec<(String, Mesh)>, Vec<String>, usize),
    Oriented(Vec<(usize, Vec<Orientation>)>),
    Nested(NestResult),
    Sliced(Box<SliceResult>, u64),
    Checked(Vec<Issue>, u64),
    Amprint(Box<amprint::Loaded>, String, f64),
    Qty(Box<QtyResult>),
    Failed(String),
    Cancelled,
}

struct Task {
    label: String,
    cancel: Arc<AtomicBool>,
    progress: Arc<Mutex<(f32, String)>>,
    rx: mpsc::Receiver<Outcome>,
}

fn spawn<F>(label: &str, ctx: &egui::Context, f: F) -> Task
where
    F: FnOnce(&AtomicBool, &mut dyn FnMut(f32, String)) -> Outcome + Send + 'static,
{
    let cancel = Arc::new(AtomicBool::new(false));
    let progress = Arc::new(Mutex::new((0.0, String::new())));
    let (tx, rx) = mpsc::channel();
    let (c, p, ctx) = (cancel.clone(), progress.clone(), ctx.clone());
    std::thread::spawn(move || {
        let ctx2 = ctx.clone();
        let mut report = move |f: f32, s: String| {
            *p.lock().unwrap() = (f, s);
            ctx2.request_repaint();
        };
        let out = f(&c, &mut report);
        let _ = tx.send(out);
        ctx.request_repaint();
    });
    Task { label: label.into(), cancel, progress, rx }
}

#[derive(PartialEq, Clone, Copy)]
enum Tab {
    Start,
    Prepare,
    Preview,
}

#[derive(PartialEq, Clone, Copy)]
enum Mode {
    Select,
    Move,
    Rotate,
    Scale,
    LayFlat,
}

pub struct Editor {
    prefs: Prefs,
    theme_applied: Option<(bool, [u8; 3])>,
    proj: Project,
    tab: Tab,
    sel: BTreeSet<usize>,
    cam: Camera,
    pcam: Camera,
    mode: Mode,
    undo: Vec<Vec<Inst>>,
    redo: Vec<Vec<Inst>>,
    rev: u64,
    task: Option<Task>,
    check: Option<Task>,
    check_rev: u64,
    issues: Vec<Issue>,
    issues_rev: u64,
    nest_info: Option<NestResult>,
    sliced: Option<(SliceResult, u64, Settings)>,
    imported: Option<(amprint::Loaded, String, f64)>,
    preview_imported: bool,
    selftest: Option<String>,
    status: String,
    job: u8,
    add_count: usize,
    rot_input: [f64; 3],
    layer_lo: usize,
    layer_hi: usize,
    play: usize,
    playing: bool,
    show_hatch: bool,
    show_contour: bool,
    show_jumps: bool,
    color_by_part: bool,
    view2d: bool,
    drag_handle: Option<bool>,
    box_start: Option<Pos2>,
    hover_face: Option<(usize, usize)>,
    side_tab: u8,
    qty: Option<Qty>,
    screenshot: Option<PathBuf>,
    shot_saved: Arc<AtomicBool>,
    frame: u64,
    updater: update::Updater,
    update_checked: bool,
    lan: lan::LanWindow,
    upload_watch: bool,
    /// Export (false) or upload (true) waiting for "send anyway" because of red problems.
    confirm_send: Option<bool>,
    /// 3D views drawn on the GPU (gpu3d.rs) instead of the software painter.
    gpu: bool,
    /// Layer stack of the 3D preview as GPU lines, rebuilt only when its key changes.
    stack_cache: std::cell::RefCell<Option<(u64, Arc<Vec<gpu3d::LineVert>>)>>,
}

impl Editor {
    pub fn new(screenshot: Option<PathBuf>) -> Self {
        let mut e = Editor {
            prefs: Prefs::load(),
            theme_applied: None,
            proj: Project::default(),
            tab: Tab::Start,
            sel: BTreeSet::new(),
            cam: Camera::default(),
            pcam: Camera::default(),
            mode: Mode::Select,
            undo: vec![],
            redo: vec![],
            rev: 1,
            task: None,
            check: None,
            check_rev: 0,
            issues: vec![],
            issues_rev: 0,
            nest_info: None,
            sliced: None,
            imported: None,
            preview_imported: false,
            selftest: None,
            status: String::new(),
            job: 1,
            add_count: 1,
            rot_input: [0.0; 3],
            layer_lo: 0,
            layer_hi: 0,
            play: usize::MAX,
            playing: false,
            show_hatch: true,
            show_contour: true,
            show_jumps: false,
            color_by_part: false,
            view2d: false,
            drag_handle: None,
            box_start: None,
            hover_face: None,
            side_tab: 0,
            qty: None,
            screenshot: screenshot.clone(),
            shot_saved: Arc::new(AtomicBool::new(false)),
            frame: 0,
            updater: update::Updater::default(),
            update_checked: false,
            lan: lan::LanWindow::new(String::new()),
            upload_watch: false,
            confirm_send: None,
            gpu: false,
            stack_cache: Default::default(),
        };
        if screenshot.is_some() {
            // The check picture shows the prepare view with sample shapes.
            e.tab = Tab::Prepare;
            e.proj.add_part("Würfel".into(), demo_box(30.0, 20.0, 15.0), 2);
            e.proj.add_part("Zylinder".into(), demo_cylinder(12.0, 40.0), 1);
            e.proj.insts[1].pos.x = 40.0;
            e.proj.insts[2].pos = v3(-30.0, 20.0, e.proj.insts[2].pos.z);
            e.sel.insert(0);
            // S2_SHOT picks another view for the check picture: start, lan, adv, objs, preview.
            match shot_view().as_str() {
                "start" => e.tab = Tab::Start,
                "lan" => e.lan.open = true,
                "adv" => e.prefs.advanced = true,
                "objs" => e.side_tab = 1,
                _ => {}
            }
        }
        e
    }

    // ------------------------------------------------------------------ helpers

    pub fn with_gpu(mut self, gpu: bool) -> Self {
        self.gpu = gpu;
        self
    }

    fn accent(&self) -> Color32 {
        let [r, g, b] = self.prefs.accent;
        Color32::from_rgb(r, g, b)
    }

    fn apply_theme(&mut self, ctx: &egui::Context) {
        let want = (self.prefs.dark, self.prefs.accent);
        if self.theme_applied == Some(want) {
            return;
        }
        if self.theme_applied.is_none() {
            theme::install_fonts(ctx);
        }
        theme::apply(ctx, self.prefs.dark, self.accent());
        self.theme_applied = Some(want);
    }

    fn snapshot(&mut self) {
        self.undo.push(self.proj.insts.clone());
        if self.undo.len() > 100 {
            self.undo.remove(0);
        }
        self.redo.clear();
        self.rev += 1;
    }

    fn undo(&mut self) {
        if let Some(s) = self.undo.pop() {
            self.redo.push(std::mem::replace(&mut self.proj.insts, s));
            self.sel.clear();
            self.rev += 1;
        }
    }

    fn redo(&mut self) {
        if let Some(s) = self.redo.pop() {
            self.undo.push(std::mem::replace(&mut self.proj.insts, s));
            self.sel.clear();
            self.rev += 1;
        }
    }

    fn busy(&self) -> bool {
        self.task.is_some()
    }

    fn job_insts(&self) -> Vec<usize> {
        (0..self.proj.insts.len()).filter(|&i| self.proj.insts[i].job == self.job).collect()
    }

    fn sliced_current(&self) -> bool {
        matches!(&self.sliced, Some((_, r, s)) if *r == self.rev && *s == self.proj.settings)
    }

    /// Name of the print job: the loaded STL/3MF file name ("Halter"), with several different
    /// parts "Halter + 2 weitere"; without parts the project name, else "printJob".
    fn job_name(&self) -> String {
        let mut names: Vec<&str> = Vec::new();
        for i in self.job_insts() {
            let n = self.proj.defs[self.proj.insts[i].def].name.as_str();
            if !n.is_empty() && !names.contains(&n) {
                names.push(n);
            }
        }
        match names.len() {
            0 => self
                .proj
                .path
                .as_ref()
                .and_then(|p| Path::new(p).file_stem().map(|s| s.to_string_lossy().into_owned()))
                .unwrap_or_else(|| "printJob".into()),
            1 => names[0].to_string(),
            n => format!("{} + {} weitere", names[0], n - 1),
        }
    }

    /// Puts the lowest point of a copy back on the floor margin (keeps X/Y).
    fn drop_to_floor(&mut self, i: usize) {
        let (lo, _) = self.proj.world_bounds(i);
        self.proj.insts[i].pos.z += self.proj.settings.floor_gap - lo.z;
    }

    fn selection_center(&self) -> Option<V3> {
        let mut acc = V3::default();
        for &i in &self.sel {
            let (lo, hi) = self.proj.world_bounds(i);
            acc = acc + (lo + hi) * 0.5;
        }
        (!self.sel.is_empty()).then(|| acc * (1.0 / self.sel.len() as f64))
    }

    fn rotate_selection(&mut self, r: M3) {
        let Some(c) = self.selection_center() else { return };
        for i in self.sel.clone() {
            if self.proj.insts[i].locked {
                continue;
            }
            let (lo, hi) = self.proj.world_bounds(i);
            let ic = (lo + hi) * 0.5;
            let inst = &mut self.proj.insts[i];
            inst.rot = r.mul(&inst.rot);
            let target = c + r.apply(ic - c);
            let (lo2, hi2) = self.proj.world_bounds(i);
            let now = (lo2 + hi2) * 0.5;
            self.proj.insts[i].pos = self.proj.insts[i].pos + (target - now);
        }
        self.rev += 1;
    }

    // ------------------------------------------------------------------ actions

    fn open_meshes(&mut self, ctx: &egui::Context, paths: Vec<PathBuf>) {
        if paths.is_empty() || self.busy() {
            return;
        }
        let count = self.add_count.max(1);
        self.task = Some(spawn("Dateien laden", ctx, move |cancel, prog| {
            let mut out = Vec::new();
            let mut errs = Vec::new();
            for (n, p) in paths.iter().enumerate() {
                if cancel.load(Ordering::Relaxed) {
                    return Outcome::Cancelled;
                }
                prog(n as f32 / paths.len() as f32, p.display().to_string());
                match geom::load_mesh(p) {
                    Ok(m) => out.push((p.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default(), m)),
                    Err(e) => errs.push(e),
                }
            }
            Outcome::Loaded(out, errs, count)
        }));
        if self.tab == Tab::Start {
            self.tab = Tab::Prepare;
        }
    }

    fn handle_paths(&mut self, ctx: &egui::Context, paths: Vec<PathBuf>) {
        let ext = |p: &PathBuf| p.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
        if let Some(p) = paths.iter().find(|p| ext(p) == "amprint") {
            self.open_amprint(ctx, p.clone());
            return;
        }
        if let Some(p) = paths.iter().find(|p| ext(p) == "s2job") {
            self.open_project(p);
            return;
        }
        let meshes: Vec<PathBuf> = paths.into_iter().filter(|p| matches!(ext(p).as_str(), "stl" | "3mf")).collect();
        self.open_meshes(ctx, meshes);
    }

    fn open_amprint(&mut self, ctx: &egui::Context, p: PathBuf) {
        if self.busy() {
            return;
        }
        self.task = Some(spawn(".amprint laden", ctx, move |_, prog| {
            prog(0.1, p.display().to_string());
            match amprint::read_file(&p) {
                Ok(l) => {
                    let burn = burn_length_units(&l.job);
                    Outcome::Amprint(Box::new(l), p.display().to_string(), burn)
                }
                Err(e) => Outcome::Failed(e),
            }
        }));
    }

    fn open_project(&mut self, p: &Path) {
        match project::load(p) {
            Ok(pr) => {
                self.proj = pr;
                self.reset_after_load();
                self.prefs.add_recent(&p.to_string_lossy());
                self.status = format!("Projekt geöffnet: {}", p.display());
            }
            Err(e) => self.status = format!("Projekt konnte nicht geöffnet werden: {e}"),
        }
    }

    fn reset_after_load(&mut self) {
        self.tab = Tab::Prepare;
        self.sel.clear();
        self.undo.clear();
        self.redo.clear();
        self.sliced = None;
        self.nest_info = None;
        self.issues.clear();
        self.rev += 1;
    }

    fn save_project(&mut self, ask: bool) {
        let path = match (&self.proj.path, ask) {
            (Some(p), false) => Some(PathBuf::from(p)),
            _ => rfd::FileDialog::new().add_filter("S2-Projekt", &["s2job"]).set_file_name("projekt.s2job").save_file(),
        };
        if let Some(p) = path {
            match project::save(&self.proj, &p) {
                Ok(()) => {
                    self.proj.path = Some(p.to_string_lossy().into_owned());
                    self.prefs.add_recent(&p.to_string_lossy());
                    self.status = format!("Gespeichert: {}", p.display());
                }
                Err(e) => self.status = format!("Speichern fehlgeschlagen: {e}"),
            }
        }
    }

    fn start_orient(&mut self, ctx: &egui::Context) {
        if self.busy() || self.proj.defs.is_empty() {
            return;
        }
        let defs: BTreeSet<usize> = if self.sel.is_empty() {
            self.job_insts().iter().map(|&i| self.proj.insts[i].def).collect()
        } else {
            self.sel.iter().map(|&i| self.proj.insts[i].def).collect()
        };
        let work: Vec<(usize, Arc<Mesh>)> = defs.into_iter().map(|d| (d, self.proj.defs[d].mesh.clone())).collect();
        let s = self.proj.settings.clone();
        self.task = Some(spawn("Auto-Ausrichten", ctx, move |cancel, prog| {
            let mut res = Vec::new();
            let n = work.len();
            for (k, (d, m)) in work.into_iter().enumerate() {
                let mut p = |f: f32| prog((k as f32 + f) / n as f32, format!("Teil {}/{}", k + 1, n));
                match orient::orient(&m, &s, cancel, &mut p) {
                    Some(o) => res.push((d, o)),
                    None => return Outcome::Cancelled,
                }
            }
            Outcome::Oriented(res)
        }));
    }

    fn apply_orientation(&mut self, def: usize, idx: usize) {
        let Some(o) = self.proj.defs[def].orients.get(idx).cloned() else { return };
        self.proj.defs[def].orient_idx = idx;
        for i in 0..self.proj.insts.len() {
            let inst = &self.proj.insts[i];
            if inst.def == def && !inst.locked && inst.job == self.job {
                let (lo, hi) = self.proj.world_bounds(i);
                let c = (lo + hi) * 0.5;
                self.proj.insts[i].rot = o.rot;
                let (lo2, hi2) = self.proj.world_bounds(i);
                let c2 = (lo2 + hi2) * 0.5;
                self.proj.insts[i].pos = self.proj.insts[i].pos + v3(c.x - c2.x, c.y - c2.y, 0.0);
                self.drop_to_floor(i);
            }
        }
        self.rev += 1;
    }

    fn start_nest(&mut self, ctx: &egui::Context, resume: bool) {
        if self.busy() {
            return;
        }
        let parts: Vec<NestPart> = self
            .job_insts()
            .into_iter()
            .map(|i| {
                let inst = &self.proj.insts[i];
                NestPart { id: i, def: inst.def, mesh: self.proj.defs[inst.def].mesh.clone(), rot: inst.matrix(), pos: inst.pos, locked: inst.locked }
            })
            .collect();
        if parts.iter().all(|p| p.locked) {
            self.status = "Keine beweglichen Teile im aktuellen Druckjob".into();
            return;
        }
        let s = self.proj.settings.clone();
        let title = if resume { "Weiter verbessern" } else { "Auto-Nesting" };
        self.task = Some(spawn(title, ctx, move |cancel, prog| match nest::nest_from(&parts, &s, resume, cancel, prog) {
            Some(r) => Outcome::Nested(r),
            None => Outcome::Cancelled,
        }));
    }

    fn start_slice(&mut self, ctx: &egui::Context) {
        if self.busy() {
            return;
        }
        let ids = self.job_insts();
        if ids.is_empty() {
            self.status = "Keine Teile im aktuellen Druckjob".into();
            return;
        }
        let placed = self.placed(&ids);
        let s = self.proj.settings.clone();
        let name = self.job_name();
        let rev = self.rev;
        self.task = Some(spawn("Slicen", ctx, move |cancel, prog| {
            let meshes: Vec<Mesh> = placed.iter().map(|(_, m, r, p)| m.transformed(r, *p)).collect();
            let mut p = |f: f32| prog(f, format!("{:.0} %", f * 100.0));
            match slice::slice(&meshes, &s, &name, cancel, &mut p) {
                Some(r) => Outcome::Sliced(Box::new(r), rev),
                None => Outcome::Cancelled,
            }
        }));
    }

    /// Shape, matrix and position of copies, cheap to hand to a worker thread.
    fn placed(&self, ids: &[usize]) -> Vec<(usize, Arc<Mesh>, M3, V3)> {
        ids.iter().map(|&i| (i, self.proj.defs[self.proj.insts[i].def].mesh.clone(), self.proj.insts[i].matrix(), self.proj.insts[i].pos)).collect()
    }

    /// Red problems (outside the build volume, collisions) found for the current layout.
    fn severe_count(&self) -> usize {
        if self.issues_rev != self.rev {
            return 0;
        }
        self.issues.iter().filter(|i| i.severe).count()
    }

    /// Asks before a job with red problems leaves the editor.
    fn confirm_window(&mut self, ctx: &egui::Context) {
        let Some(upload) = self.confirm_send else { return };
        let n = self.severe_count();
        if n == 0 || !self.sliced_current() {
            self.confirm_send = None;
            return;
        }
        let what = if upload { "hochladen" } else { "exportieren" };
        let mut answer = None;
        egui::Window::new("Druckjob hat Probleme").collapsible(false).resizable(false).anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO).show(ctx, |ui| {
            ui.label(format!("{n} rot markierte(s) Problem(e): Teile außerhalb des Bauraums oder Kollisionen."));
            for is in self.issues.iter().filter(|i| i.severe).take(5) {
                ui.label(egui::RichText::new(format!("⚠ {}", is.message)).color(theme::DANGER).size(12.0));
            }
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if ui.button("Abbrechen").clicked() {
                    answer = Some(false);
                }
                if ui.button(egui::RichText::new(format!("Trotzdem {what}")).color(theme::DANGER)).clicked() {
                    answer = Some(true);
                }
            });
        });
        match answer {
            Some(true) => {
                self.confirm_send = None;
                if upload {
                    self.upload_to_printer(ctx);
                } else {
                    self.export();
                }
            }
            Some(false) => self.confirm_send = None,
            None => {}
        }
    }

    fn start_check(&mut self, ctx: &egui::Context) {
        let placed = self.placed(&self.job_insts());
        let s = self.proj.settings.clone();
        let rev = self.rev;
        self.check_rev = rev;
        // Mesh copies are made on the worker, so editing large parts does not stall the window.
        self.check = Some(spawn("Prüfen", ctx, move |cancel, _| {
            let parts: Vec<(usize, Mesh)> = placed.iter().map(|(i, m, r, p)| (*i, slice::scale_part(&m.transformed(r, *p), &s))).collect();
            match nest::check(&parts, &s, cancel) {
                Some(i) => Outcome::Checked(i, rev),
                None => Outcome::Cancelled,
            }
        }));
    }

    /// Builds the .amprint in memory and sends it to the printer chosen in the network window.
    fn upload_to_printer(&mut self, ctx: &egui::Context) {
        let Some((res, _, s)) = &self.sliced else { return };
        let mut job = res.job.clone();
        let base: String = self.job_name().chars().map(|c| if c.is_alphanumeric() || " -_".contains(c) { c } else { '_' }).collect();
        job.name = base.trim().to_string();
        let radius_units = s.powder_diameter.max(s.build_diameter) / 2.0 * 1000.0 / s.scale_um_per_unit;
        match amprint::validate(&job, radius_units).and_then(|payload| amprint::to_bytes(&job, &payload)) {
            Err(e) => self.status = format!("Hochladen blockiert: {e}"),
            Ok((bytes, _)) => {
                let ip = self.lan.ip.trim().to_string();
                if self.lan.upload_bytes(ctx, format!("{}.amprint", job.name), bytes) {
                    self.status = format!("Lade „{}.amprint“ auf den Drucker {ip} hoch …", job.name);
                    self.upload_watch = true;
                } else {
                    self.status = "Kein Drucker gespeichert: bitte im Druckerfenster suchen oder IP eingeben.".into();
                }
            }
        }
    }

    fn export(&mut self) {
        let Some((res, _, s)) = &self.sliced else { return };
        let Some(path) = rfd::FileDialog::new().add_filter("Druckjob", &["amprint"]).set_file_name(format!("{}.amprint", self.job_name())).save_file() else {
            return;
        };
        let mut job = res.job.clone();
        job.name = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or(job.name);
        let radius_units = s.powder_diameter.max(s.build_diameter) / 2.0 * 1000.0 / s.scale_um_per_unit;
        self.status = match amprint::validate(&job, radius_units) {
            Err(e) => format!("Export blockiert: {e}"),
            Ok(payload) => match amprint::write_file(&path, &job, &payload) {
                Ok(crc) => format!("Exportiert: {} ({} Schichten, Prüfsumme {crc})", path.display(), job.layers.len()),
                Err(e) => format!("Export fehlgeschlagen: {e}"),
            },
        };
    }

    fn delete_selection(&mut self) {
        if self.sel.is_empty() {
            return;
        }
        self.snapshot();
        let sel: Vec<usize> = self.sel.iter().rev().copied().collect();
        for i in sel {
            self.proj.insts.remove(i);
        }
        self.sel.clear();
    }

    fn duplicate(&mut self, i: usize) {
        self.snapshot();
        let mut c = self.proj.insts[i].clone();
        c.pos.x += 5.0;
        c.pos.y += 5.0;
        c.locked = false;
        self.proj.insts.push(c);
    }

    fn poll(&mut self) {
        if let Some(t) = &self.task {
            if let Ok(out) = t.rx.try_recv() {
                self.task = None;
                self.receive(out);
            }
        }
        if let Some(t) = &self.check {
            if let Ok(out) = t.rx.try_recv() {
                self.check = None;
                self.receive(out);
            }
        }
    }

    fn receive(&mut self, out: Outcome) {
        match out {
            Outcome::Loaded(ms, errs, count) => {
                self.snapshot();
                let n = ms.len();
                let before = self.proj.insts.len();
                let mut open = Vec::new();
                for (name, m) in ms {
                    self.proj.add_part(name.clone(), m, count);
                    let e = self.proj.defs.last().map(|d| d.topo.open_edges).unwrap_or(0);
                    if e > 0 {
                        open.push(format!("„{name}“ hat {e} offene Kanten (nicht wasserdicht)"));
                    }
                }
                let job = self.job;
                for inst in &mut self.proj.insts[before..] {
                    inst.job = job;
                }
                let mut msg: Vec<String> = errs;
                msg.extend(open);
                self.status = if msg.is_empty() { format!("{n} Datei(en) geladen") } else { format!("{n} Datei(en) geladen · {}", msg.join(" · ")) };
            }
            Outcome::Oriented(res) => {
                self.snapshot();
                let mut msg = Vec::new();
                for (d, o) in res {
                    if let Some(b) = o.first() {
                        msg.push(format!("{}: Bewertung {:.0}, Höhe {:.1} mm", self.proj.defs[d].name, b.quality, b.height));
                    }
                    self.proj.defs[d].orients = o;
                    self.apply_orientation(d, 0);
                }
                self.status = msg.join(" · ");
            }
            Outcome::Nested(r) if !r.improved => {
                self.status = format!("Weiter verbessern: keine niedrigere Anordnung gefunden ({} Versuche), aktuelle Anordnung bleibt", r.tries);
            }
            Outcome::Nested(r) => {
                self.snapshot();
                for p in &r.placed {
                    let inst = &mut self.proj.insts[p.id];
                    // the placement rotation includes the copy's scale
                    let s = inst.scale.max(1e-9);
                    let mut rot = p.rot;
                    for row in &mut rot.0 {
                        for v in row.iter_mut() {
                            *v /= s;
                        }
                    }
                    inst.rot = rot;
                    inst.pos = p.pos;
                }
                self.status = format!(
                    "Nesting: Bauhöhe {:.1} mm, Packungsdichte {:.1} %, {} Versuche{}",
                    r.height,
                    r.density * 100.0,
                    r.tries,
                    if r.unplaced.is_empty() { String::new() } else { format!(", {} Teil(e) passen nicht", r.unplaced.len()) }
                );
                self.nest_info = Some(r);
            }
            Outcome::Sliced(r, rev) => {
                let n = r.job.layers.len();
                self.status = format!("Geslict: {n} Schichten");
                self.sliced = Some((*r, rev, self.proj.settings.clone()));
                self.preview_imported = false;
                self.layer_lo = 0;
                self.layer_hi = n.saturating_sub(1);
                self.play = usize::MAX;
                self.tab = Tab::Preview;
            }
            Outcome::Checked(mut i, rev) => {
                for k in self.job_insts() {
                    let def = &self.proj.defs[self.proj.insts[k].def];
                    if def.topo.open_edges > 0 {
                        let (lo, hi) = self.proj.world_bounds(k);
                        i.push(Issue {
                            parts: vec![k],
                            at: (lo + hi) * 0.5,
                            message: format!("„{}“ ist nicht geschlossen ({} offene Kanten): Schraffur kann fehlen oder überstehen, Netz reparieren", def.name, def.topo.open_edges),
                            severe: false,
                        });
                    }
                }
                self.issues = i;
                self.issues_rev = rev;
            }
            Outcome::Amprint(l, path, burn) => {
                let n = l.job.layers.len();
                self.status = format!("Geöffnet: {path} ({n} Schichten)");
                self.imported = Some((*l, path, burn));
                self.selftest = None;
                self.preview_imported = true;
                self.layer_lo = 0;
                self.layer_hi = n.saturating_sub(1);
                self.play = usize::MAX;
                self.tab = Tab::Preview;
            }
            Outcome::Qty(r) => {
                if let Some(q) = &mut self.qty {
                    q.result = Some(*r);
                }
            }
            Outcome::Failed(e) => self.status = format!("Fehler: {e}"),
            Outcome::Cancelled => self.status = "Abgebrochen".into(),
        }
    }

    fn shortcuts(&mut self, ctx: &egui::Context) {
        if ctx.egui_wants_keyboard_input() || self.tab != Tab::Prepare {
            return;
        }
        let (ctrl, shift, keys) = ctx.input(|i| {
            (i.modifiers.command, i.modifiers.shift, [Key::O, Key::A, Key::M, Key::R, Key::S, Key::F, Key::Delete, Key::Z, Key::Y, Key::Escape, Key::Q].map(|k| i.key_pressed(k)))
        });
        let [o, a, m, r, s, f, del, z, y, esc, q] = keys;
        if ctrl && z {
            self.undo();
        } else if ctrl && y {
            self.redo();
        } else if ctrl && a {
            self.sel = self.job_insts().into_iter().collect();
        } else if ctrl && s {
            self.save_project(false);
        } else if !ctrl {
            if o {
                self.start_orient(ctx);
            }
            if a {
                self.start_nest(ctx, shift);
            }
            if m {
                self.mode = Mode::Move;
            }
            if r {
                self.mode = Mode::Rotate;
            }
            if s {
                self.mode = Mode::Scale;
            }
            if f {
                self.mode = Mode::LayFlat;
            }
            if del {
                self.delete_selection();
            }
            if esc {
                self.mode = Mode::Select;
            }
            if q {
                self.open_qty();
            }
        }
    }

    // ------------------------------------------------------------------ UI

    pub fn ui(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        self.apply_theme(&ctx);
        self.poll();
        if !self.update_checked {
            self.update_checked = true;
            self.lan.ip = self.prefs.printer_ip.clone();
            self.lan.mhs_ip = self.prefs.mhs_ip.clone();
            update::cleanup_old();
            if self.prefs.auto_update && self.screenshot.is_none() {
                self.updater.check(&ctx, false);
            }
        }
        let dropped: Vec<PathBuf> = ctx.input(|i| i.raw.dropped_files.iter().map(|f| f.path().to_path_buf()).filter(|p| !p.as_os_str().is_empty()).collect());
        if !dropped.is_empty() {
            self.handle_paths(&ctx, dropped);
        }
        self.shortcuts(&ctx);
        if self.tab != Tab::Start && self.check.is_none() && self.task.is_none() && self.issues_rev != self.rev && self.check_rev != self.rev {
            self.start_check(&ctx);
        }

        let pal = theme::palette(self.prefs.dark);
        let bar = egui::Frame::new().fill(pal.panel).stroke(Stroke::new(1.0, pal.border)).inner_margin(egui::Margin::symmetric(16, 4));
        let side = egui::Frame::new().fill(pal.panel).stroke(Stroke::new(1.0, pal.border)).inner_margin(egui::Margin::same(8));
        let canvas = egui::Frame::new().fill(pal.bg);
        egui::Panel::top("top").frame(bar).show(ui, |ui| self.top_bar(ui, &ctx));
        let accent = self.accent();
        let mut install = false;
        if self.updater.banner_visible() {
            egui::Panel::top("update").frame(egui::Frame::new()).show(ui, |ui| {
                install = matches!(self.updater.banner(ui, accent), update::Action::Install);
            });
        }
        if self.lan.show(&ctx, self.proj.settings.material_id as u32) {
            self.prefs.printer_ip = self.lan.ip.trim().to_string();
            self.prefs.mhs_ip = self.lan.mhs_ip.trim().to_string();
            self.prefs.save();
        }
        self.updater.versions_window(&ctx);
        if self.upload_watch {
            let m = self.lan.message();
            if !m.ends_with('…') {
                self.status = m;
                self.upload_watch = false;
            }
        }
        if install {
            if !self.proj.insts.is_empty() {
                let ask = self.proj.path.is_none();
                self.save_project(ask);
            }
            self.updater.install();
        }
        if !self.status.is_empty() {
            egui::Panel::bottom("status").frame(bar).show(ui, |ui| {
                ui.label(egui::RichText::new(self.status.clone()).color(pal.muted).size(11.0));
            });
        }
        match self.tab {
            Tab::Start => {
                egui::CentralPanel::default().frame(canvas).show(ui, |ui| self.start_page(ui, &ctx));
            }
            Tab::Prepare => {
                egui::Panel::left("left").resizable(false).exact_size(320.0).frame(side).show(ui, |ui| self.left_panel(ui, &ctx));
                egui::CentralPanel::default().frame(canvas).show(ui, |ui| self.prepare_view(ui, &ctx));
            }
            Tab::Preview => {
                egui::Panel::left("legend").resizable(false).exact_size(320.0).frame(side).show(ui, |ui| self.preview_side(ui));
                egui::Panel::right("layers").exact_size(90.0).frame(side).show(ui, |ui| self.layer_slider(ui));
                egui::Panel::bottom("play").frame(bar).show(ui, |ui| self.play_bar(ui));
                egui::CentralPanel::default().frame(canvas).show(ui, |ui| self.preview_view(ui));
            }
        }
        self.qty_window(&ctx);
        self.confirm_window(&ctx);
        if self.playing || self.task.is_some() {
            ctx.request_repaint();
        }
        self.screenshot_step(&ctx);
    }

    fn screenshot_step(&mut self, ctx: &egui::Context) {
        let Some(path) = self.screenshot.clone() else { return };
        self.frame += 1;
        let preview = shot_view() == "preview";
        if preview && self.frame == 60 && self.sliced.is_none() && self.task.is_none() {
            self.start_slice(ctx);
        }
        if preview && self.sliced.is_some() && self.tab != Tab::Preview {
            self.tab = Tab::Preview;
            self.frame = 0;
        }
        if self.frame == 120 && (!preview || self.tab == Tab::Preview) {
            let saved = self.shot_saved.clone();
            ctx.request_screenshot(move |img| {
                let [w, h] = img.size;
                let bytes: Vec<u8> = img.pixels.iter().flat_map(|c| c.to_array()).collect();
                if let Some(buf) = image::RgbaImage::from_raw(w as u32, h as u32, bytes) {
                    let _ = buf.save(&path);
                }
                saved.store(true, Ordering::SeqCst);
            });
        }
        if self.shot_saved.load(Ordering::SeqCst) {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
        ctx.request_repaint();
    }

    fn top_bar(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let p = theme::palette(self.prefs.dark);
        let mut file_action: Option<&str> = None;
        ui.horizontal(|ui| {
            ui.set_min_height(40.0);
            let (r, _) = ui.allocate_exact_size(Vec2::splat(24.0), Sense::hover());
            logo(ui.painter(), r, self.accent());
            let name = self
                .proj
                .path
                .as_ref()
                .and_then(|p| Path::new(p).file_stem().map(|s| s.to_string_lossy().into_owned()))
                .unwrap_or_else(|| "Unbenanntes Projekt".into());
            ui.label(egui::RichText::new(name).font(theme::bold(15.0)));
            ui.add_space(8.0);
            ui.menu_button(egui::RichText::new("☰  Datei"), |ui| {
                for (label, key) in [("Neu", "new"), ("Öffnen…", "open"), ("Speichern    Strg+S", "save"), ("Speichern unter…", "saveas"), (".amprint öffnen…", "amprint")] {
                    if ui.button(label).clicked() {
                        file_action = Some(key);
                        ui.close();
                    }
                }
                ui.separator();
                if ui.button("Nach Updates suchen").clicked() {
                    self.updater.dismissed = false;
                    self.updater.check(ctx, true);
                    ui.close();
                }
                if ui.button("Version wählen…").clicked() {
                    self.updater.open_versions(ctx);
                    ui.close();
                }
                if ui.checkbox(&mut self.prefs.auto_update, "Beim Start nach Updates suchen").changed() {
                    self.prefs.save();
                }
                if ui.button("Über").clicked() {
                    self.status = format!("S2 Druckjob-Editor, Version {} · github.com/HannesHacker/sintratec-s2-editor", update::CURRENT);
                    ui.close();
                }
            });
            let can_undo = !self.undo.is_empty();
            if ui.add_enabled_ui(can_undo, |ui| theme::icon_button(ui, "⟲", false, "Rückgängig (Strg+Z)")).inner.clicked() {
                self.undo();
            }
            let can_redo = !self.redo.is_empty();
            if ui.add_enabled_ui(can_redo, |ui| theme::icon_button(ui, "⟳", false, "Wiederholen (Strg+Y)")).inner.clicked() {
                self.redo();
            }
            if self.tab != Tab::Start {
                ui.add_space(8.0);
                let jobs = self.proj.insts.iter().map(|i| i.job).max().unwrap_or(1).max(self.job).max(1);
                egui::ComboBox::from_id_salt("job").selected_text(format!("Druckjob {}", self.job)).show_ui(ui, |ui| {
                    for j in 1..=jobs + 1 {
                        ui.selectable_value(&mut self.job, j, format!("Druckjob {j}"));
                    }
                });
                // Centre the tab switch in the window, but never under the buttons on the right
                // (their left edge is remembered from the previous frame).
                let right_id = egui::Id::NULL.with("top_right_edge");
                let right = ui.ctx().data(|d| d.get_temp::<f32>(right_id)).unwrap_or(ui.max_rect().right());
                let seg_w = 2.0 * 104.0 + 4.0;
                let x = (ui.max_rect().center().x - seg_w / 2.0).min(right - seg_w - 12.0).max(ui.cursor().left() + 12.0);
                ui.add_space(x - ui.cursor().left());
                segment(ui, &mut self.tab, &[(Tab::Prepare, "Vorbereiten"), (Tab::Preview, "Vorschau")], 104.0);
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if self.tab != Tab::Start {
                    let export = self.sliced_current() && !self.preview_imported;
                    let label = if export { "Exportieren .amprint" } else { "Bauraum slicen" };
                    let b = egui::Button::new(egui::RichText::new(label).font(theme::bold(14.0)).color(Color32::WHITE))
                        .fill(self.accent())
                        .corner_radius(8)
                        .min_size(Vec2::new(170.0, 34.0));
                    if ui.add_enabled(!self.busy(), b).clicked() {
                        if export && self.severe_count() > 0 {
                            self.confirm_send = Some(false);
                        } else if export {
                            self.export();
                        } else {
                            self.start_slice(ctx);
                        }
                    }
                    if export {
                        let up = egui::Button::new(egui::RichText::new("⬆ Hochladen").font(theme::bold(14.0)))
                            .corner_radius(8)
                            .min_size(Vec2::new(120.0, 34.0));
                        let tip = if self.prefs.printer_ip.is_empty() { "Erst Drucker im Netzwerk wählen (🖧)" } else { "Ohne Speichern direkt an den Drucker senden" };
                        if ui.add_enabled(!self.busy(), up).on_hover_text(tip).clicked() {
                            if self.severe_count() > 0 {
                                self.confirm_send = Some(true);
                            } else {
                                self.upload_to_printer(ctx);
                            }
                        }
                    }
                }
                if theme::icon_button(ui, "🖧", self.lan.open, "Drucker im Netzwerk").clicked() {
                    self.lan.open = !self.lan.open;
                }
                if theme::icon_button(ui, if self.prefs.dark { "☀" } else { "🌙" }, false, "Hell / Dunkel").clicked() {
                    self.prefs.dark = !self.prefs.dark;
                    self.prefs.save();
                }
                let edge = ui.min_rect().left();
                ui.ctx().data_mut(|d| d.insert_temp(egui::Id::NULL.with("top_right_edge"), edge));
                if let Some(t) = &self.task {
                    if ui.small_button("Abbrechen").clicked() {
                        t.cancel.store(true, Ordering::Relaxed);
                    }
                    let (f, msg) = t.progress.lock().unwrap().clone();
                    ui.add(egui::ProgressBar::new(f).desired_width(200.0).text(egui::RichText::new(format!("{}: {msg}", t.label)).color(p.text)));
                }
            });
        });
        match file_action {
            Some("new") => {
                self.proj = Project { settings: self.proj.settings.clone(), ..Default::default() };
                self.reset_after_load();
            }
            Some("open") => {
                if let Some(p) = rfd::FileDialog::new().add_filter("S2-Projekt", &["s2job"]).pick_file() {
                    self.open_project(&p);
                }
            }
            Some("save") => self.save_project(false),
            Some("saveas") => self.save_project(true),
            Some("amprint") => {
                if let Some(p) = rfd::FileDialog::new().add_filter("Druckjob", &["amprint"]).pick_file() {
                    self.open_amprint(ctx, p);
                }
            }
            _ => {}
        }
    }

}

struct Qty {
    def: usize,
    fill: bool,
    count: usize,
    keep_others: bool,
    limit_height: bool,
    max_height: f64,
    result: Option<QtyResult>,
}

struct QtyResult {
    def: usize,
    fill: bool,
    scale: f64,
    placements: Vec<(u8, M3, V3)>,
    per_job: Vec<(u8, usize)>,
    first_job: u8,
    unfit: usize,
    density: f64,
    height: f64,
    time_s: f64,
    replace: bool,
    requested: usize,
}

const COPY_MENU: [(&str, &str); 7] = [
    ("Menge…", "qty"),
    ("Duplizieren", "dup"),
    ("Löschen", "del"),
    ("Ausrichten", "orient"),
    ("Auf Fläche legen", "flat"),
    ("Exportieren (STL)…", "stl"),
    ("In anderen Druckjob", "job"),
];
