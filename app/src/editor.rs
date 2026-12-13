//! The print-job editor: prepare (load, orient, nest, place) and preview (layers) for the S2.
//! Heavy steps run on a background thread with progress and cancel; the window keeps drawing.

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

    fn start_nest(&mut self, ctx: &egui::Context) {
        if self.busy() {
            return;
        }
        let parts: Vec<NestPart> = self
            .job_insts()
            .into_iter()
            .map(|i| {
                let inst = &self.proj.insts[i];
                NestPart { id: i, def: inst.def, mesh: Arc::new(slice::scale_centered(&self.proj.defs[inst.def].mesh, &self.proj.settings)), rot: inst.matrix(), pos: inst.pos, locked: inst.locked }
            })
            .collect();
        if parts.iter().all(|p| p.locked) {
            self.status = "Keine beweglichen Teile im aktuellen Druckjob".into();
            return;
        }
        let s = self.proj.settings.clone();
        self.task = Some(spawn("Auto-Nesting", ctx, move |cancel, prog| match nest::nest(&parts, &s, cancel, prog) {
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
        let (ctrl, keys) = ctx.input(|i| {
            (i.modifiers.command, [Key::O, Key::A, Key::M, Key::R, Key::S, Key::F, Key::Delete, Key::Z, Key::Y, Key::Escape, Key::Q].map(|k| i.key_pressed(k)))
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
                self.start_nest(ctx);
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

    fn start_page(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let dark = self.prefs.dark;
        let p = theme::palette(dark);
        let mut action: Option<String> = None;
        ui.vertical_centered(|ui| {
            ui.add_space(48.0);
            theme::card(dark).inner_margin(egui::Margin::same(24)).show(ui, |ui| {
                ui.set_width(600.0);
                ui.vertical_centered(|ui| {
                    let (r, _) = ui.allocate_exact_size(Vec2::splat(44.0), Sense::hover());
                    logo(ui.painter(), r, self.accent());
                    ui.label(egui::RichText::new("S2 Druckjob-Editor").font(theme::bold(22.0)));
                    ui.label(egui::RichText::new("Teile laden, ausrichten, im Bauraum nesten und als .amprint exportieren").color(p.muted));
                    ui.label(egui::RichText::new(format!("Version {}", update::CURRENT)).color(p.muted).size(11.0));
                    ui.add_space(16.0);
                    ui.horizontal(|ui| {
                        ui.add_space(((ui.available_width() - 3.0 * 184.0 - 16.0) / 2.0).max(0.0));
                        for (icon, label, key) in [("➕", "Neues Projekt", "new"), ("📂", "Projekt öffnen", "open"), ("👁", ".amprint ansehen", "amprint")] {
                            if tile(ui, icon, label, "", Vec2::new(184.0, 112.0)).clicked() {
                                action = Some(key.into());
                            }
                        }
                    });
                    ui.add_space(24.0);
                    ui.label(egui::RichText::new("Zuletzt geöffnet").font(theme::bold(15.0)));
                    if self.prefs.recent.is_empty() {
                        ui.label(egui::RichText::new("Noch keine Projekte").color(p.muted));
                    }
                    ui.horizontal_wrapped(|ui| {
                        for r in self.prefs.recent.clone().iter().take(6) {
                            let name = Path::new(r).file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
                            if tile(ui, "📄", &name, &file_date(r), Vec2::new(184.0, 96.0)).on_hover_text(r).clicked() {
                                action = Some(format!("recent:{r}"));
                            }
                        }
                    });
                });
            });
            ui.add_space(8.0);
            ui.label(egui::RichText::new("Tipp: STL-, 3MF-, .s2job- und .amprint-Dateien einfach ins Fenster ziehen.").color(p.muted).size(11.0));
        });
        match action.as_deref() {
            Some("new") => self.tab = Tab::Prepare,
            Some("open") => {
                if let Some(p) = rfd::FileDialog::new().add_filter("S2-Projekt", &["s2job"]).pick_file() {
                    self.open_project(&p);
                }
            }
            Some("amprint") => {
                if let Some(p) = rfd::FileDialog::new().add_filter("Druckjob", &["amprint"]).pick_file() {
                    self.open_amprint(ctx, p);
                }
            }
            Some(r) if r.starts_with("recent:") => self.open_project(Path::new(&r[7..])),
            _ => {}
        }
    }

    fn left_panel(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        ui.add_space(4.0);
        segment(ui, &mut self.side_tab, &[(0u8, "Einstellungen"), (1u8, "Objekte")], 146.0);
        ui.add_space(4.0);
        egui::ScrollArea::vertical().id_salt("side").show(ui, |ui| {
            if self.side_tab == 0 {
                self.settings_ui(ui);
            } else {
                self.object_list(ui, ctx);
            }
        });
    }

    fn settings_ui(&mut self, ui: &mut egui::Ui) {
        let dark = self.prefs.dark;
        let p = theme::palette(dark);
        let advanced = self.prefs.advanced;
        let mut adv = advanced;
        theme::card(dark).show(ui, |ui| {
            ui.set_width(ui.available_width());
            let s = &mut self.proj.settings;
            let cur = profiles::by_id(s.profile_id as u32).copied().unwrap_or(*profiles::by_id(190101).unwrap());
            let mut pick: Option<profiles::Profile> = None;
            egui::Grid::new("profiles").num_columns(2).spacing([8.0, 8.0]).show(ui, |ui| {
                ui.label(egui::RichText::new("Drucker").color(p.muted));
                egui::ComboBox::from_id_salt("printer").width(200.0).selected_text(cur.system.label()).show_ui(ui, |ui| {
                    for sys in profiles::System::ALL {
                        if ui.selectable_label(cur.system == sys, sys.label()).clicked() && sys != cur.system {
                            pick = profiles::all().find(|q| q.system == sys && q.module == cur.module && q.material == cur.material).or_else(|| profiles::all().find(|q| q.system == sys)).copied();
                        }
                    }
                });
                ui.end_row();
                ui.label(egui::RichText::new("Baumodul").color(p.muted));
                egui::ComboBox::from_id_salt("module").width(200.0).selected_text(cur.module.label()).show_ui(ui, |ui| {
                    for m in profiles::Module::ALL {
                        let Some(first) = profiles::all().find(|q| q.system == cur.system && q.module == m) else { continue };
                        if ui.selectable_label(cur.module == m, m.label()).clicked() && m != cur.module {
                            pick = profiles::all().find(|q| q.system == cur.system && q.module == m && q.material == cur.material && q.mode == cur.mode).or(Some(first)).copied();
                        }
                    }
                });
                ui.end_row();
                ui.label(egui::RichText::new("Material").color(p.muted));
                egui::ComboBox::from_id_salt("mat").width(200.0).selected_text(cur.material.label()).show_ui(ui, |ui| {
                    for m in profiles::Material::ALL {
                        let Some(first) = profiles::all().find(|q| q.system == cur.system && q.module == cur.module && q.material == m) else { continue };
                        if ui.selectable_label(cur.material == m, m.label()).clicked() && m != cur.material {
                            pick = Some(*first);
                        }
                    }
                });
                ui.end_row();
                ui.label(egui::RichText::new("Druckmodus").color(p.muted));
                egui::ComboBox::from_id_salt("proc").width(200.0).selected_text(format!("{} · {} µm", cur.mode, cur.layer_um)).show_ui(ui, |ui| {
                    for q in profiles::all().filter(|q| q.system == cur.system && q.module == cur.module && q.material == cur.material) {
                        if ui.selectable_label(q.id == cur.id, format!("{} · {} µm ({})", q.mode, q.layer_um, q.id)).clicked() && q.id != cur.id {
                            pick = Some(*q);
                        }
                    }
                });
                ui.end_row();
            });
            let mut info = format!(
                "Material-ID {} · Bereich Ø {} × {} mm · Pulver Ø {} mm · Schwund {} / {} · Belichtung {}",
                cur.id, cur.area.0, cur.area.1, cur.module.powder_diameter(), cur.scale.0, cur.scale.1, cur.exposure.key
            );
            if !cur.note.is_empty() {
                info.push_str(&format!(" · {}", cur.note));
            }
            ui.label(egui::RichText::new(info).color(p.muted).size(11.0));
            if let Some(q) = pick {
                q.apply(s);
            }
            segment(ui, &mut adv, &[(false, "Einfach"), (true, "Erweitert")], 132.0);
        });
        let defaults = Settings::default();
        let fields = settings::fields();
        let mut groups: Vec<&str> = Vec::new();
        for f in &fields {
            if !groups.contains(&f.group) {
                groups.push(f.group);
            }
        }
        for g in groups {
            let visible: Vec<&settings::Field> = fields.iter().filter(|f| f.group == g && (advanced || !f.advanced)).collect();
            if visible.is_empty() {
                continue;
            }
            let s = &mut self.proj.settings;
            theme::card(dark).show(ui, |ui| {
                ui.set_width(ui.available_width());
                let head = egui::RichText::new(format!("{}   {}", group_icon(g), g)).font(theme::bold(13.0));
                egui::CollapsingHeader::new(head).id_salt(("card", g)).default_open(!matches!(g, "Export" | "Schätzung" | "Ausrichtung")).show(ui, |ui| {
                    if g == "Ausrichtung" {
                        egui::ComboBox::from_id_salt("oprof").width(ui.available_width() - 8.0).selected_text(s.orient_profile.label()).show_ui(ui, |ui| {
                            for pr in OrientProfile::ALL {
                                if ui.selectable_label(s.orient_profile == pr, pr.label()).clicked() {
                                    s.set_profile(pr);
                                }
                            }
                        });
                    }
                    if g == "Sensorfleck" {
                        ui.checkbox(&mut s.keepout_enabled, "aktiv – hier misst das Pyrometer, keine Teile");
                    }
                    if g == "Konturen" {
                        ui.checkbox(&mut s.contour2, "2. Kontur");
                    }
                    if g == "Nesting" {
                        ui.horizontal(|ui| {
                            ui.label(egui::RichText::new("Drehung").color(p.muted));
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                segment(ui, &mut s.nest_rotation, &[(NestRotation::ZOnly, "nur um Z"), (NestRotation::Free, "frei")], 70.0);
                            });
                        });
                    }
                    for f in visible {
                        let mut d = defaults.clone();
                        let def = *(f.get)(&mut d);
                        let v = (f.get)(s);
                        let changed = (*v - def).abs() > 1e-12;
                        ui.horizontal(|ui| {
                            // Long names are shortened with "…" so they never run under the value.
                            let label_w = (ui.available_width() - 104.0 - 42.0 - 12.0).max(40.0);
                            let r = ui
                                .scope(|ui| {
                                    ui.set_max_width(label_w);
                                    ui.add(egui::Label::new(egui::RichText::new(f.label).color(if changed { p.text } else { p.muted })).truncate())
                                })
                                .inner;
                            r.on_hover_text(if f.tip.is_empty() { f.label.to_string() } else { format!("{}\n{}", f.label, f.tip) });
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if changed {
                                    if ui.small_button("⟲").on_hover_text(format!("Auf Standard {def} zurücksetzen")).clicked() {
                                        *v = def;
                                    }
                                    ui.label(egui::RichText::new("●").color(theme::MODIFIED));
                                } else {
                                    ui.add_space(42.0);
                                }
                                let speed = ((f.range.1 - f.range.0) / 500.0).max(10f64.powi(-(f.decimals as i32)));
                                let unit = if f.unit.is_empty() { String::new() } else { format!(" {}", f.unit) };
                                ui.add_sized([104.0, 24.0], egui::DragValue::new(v).range(f.range.0..=f.range.1).speed(speed).fixed_decimals(f.decimals).suffix(unit));
                            });
                        });
                    }
                });
            });
        }
        if adv != advanced {
            self.prefs.advanced = adv;
            self.prefs.save();
        }
        theme::card(dark).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(egui::RichText::new("💾   Profil").font(theme::bold(13.0)));
            ui.horizontal_wrapped(|ui| {
                if ui.button("Speichern…").clicked() {
                    if let Some(p) = rfd::FileDialog::new().add_filter("Profil", &["json"]).set_file_name("profil.json").save_file() {
                        let _ = std::fs::write(&p, serde_json::to_string_pretty(&self.proj.settings).unwrap_or_default());
                    }
                }
                if ui.button("Laden…").clicked() {
                    if let Some(p) = rfd::FileDialog::new().add_filter("Profil", &["json"]).pick_file() {
                        match std::fs::read_to_string(&p).ok().and_then(|t| serde_json::from_str::<Settings>(&t).ok()) {
                            Some(s) => self.proj.settings = s,
                            None => self.status = "Profil konnte nicht gelesen werden".into(),
                        }
                    }
                }
                if ui.button("Auf Standard zurücksetzen").clicked() {
                    self.proj.settings = Settings::default();
                }
            });
        });
    }

    fn object_list(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let dark = self.prefs.dark;
        let p = theme::palette(dark);
        let mut action: Option<(&'static str, usize, usize)> = None;
        let defs: Vec<usize> = (0..self.proj.defs.len()).filter(|&d| self.proj.insts.iter().any(|i| i.def == d && i.job == self.job)).collect();
        if defs.is_empty() {
            let w = ui.available_width();
            let (r, resp) = ui.allocate_exact_size(Vec2::new(w, 220.0), Sense::click());
            let hover = resp.hovered();
            ui.painter().rect(r, 8.0, p.bg, Stroke::new(1.5, if hover { self.accent() } else { p.border }), egui::StrokeKind::Inside);
            ui.painter().text(r.center() - Vec2::new(0.0, 24.0), egui::Align2::CENTER_CENTER, "⬇", egui::FontId::proportional(40.0), self.accent());
            ui.painter().text(r.center() + Vec2::new(0.0, 20.0), egui::Align2::CENTER_CENTER, "STL/3MF hierher ziehen", theme::bold(15.0), p.text);
            ui.painter().text(r.center() + Vec2::new(0.0, 42.0), egui::Align2::CENTER_CENTER, "oder klicken zum Auswählen", egui::FontId::proportional(12.0), p.muted);
            if resp.clicked() {
                if let Some(ps) = rfd::FileDialog::new().add_filter("3D-Modelle", &["stl", "3mf"]).pick_files() {
                    self.open_meshes(ctx, ps);
                }
            }
            return;
        }
        for d in defs {
            let members: Vec<usize> = (0..self.proj.insts.len()).filter(|&i| self.proj.insts[i].def == d && self.proj.insts[i].job == self.job).collect();
            let selected = members.iter().any(|i| self.sel.contains(i));
            let frame = theme::card(dark).stroke(Stroke::new(if selected { 1.5 } else { 1.0 }, if selected { self.accent() } else { p.border }));
            let inner = frame.show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    thumb(ui, &self.proj.defs[d].mesh, &self.proj.insts[members[0]].matrix(), 56.0, dark);
                    ui.vertical(|ui| {
                        ui.label(egui::RichText::new(&self.proj.defs[d].name).font(theme::bold(13.0)));
                        let (lo, hi) = self.proj.world_bounds(members[0]);
                        ui.label(egui::RichText::new(format!("{:.1} × {:.1} × {:.1} mm", hi.x - lo.x, hi.y - lo.y, hi.z - lo.z)).color(p.muted).size(11.0));
                        ui.horizontal(|ui| {
                            ui.label(egui::RichText::new("Stück").color(p.muted));
                            let mut n = members.len();
                            if ui.add(egui::DragValue::new(&mut n).range(1..=999)).changed() && n != members.len() {
                                action = Some(("count", d, n));
                            }
                        });
                    });
                    ui.with_layout(Layout::right_to_left(Align::TOP), |ui| {
                        let locked = members.iter().all(|&i| self.proj.insts[i].locked);
                        if theme::icon_button(ui, if locked { "🔒" } else { "🔓" }, locked, "Sperren – das Nesting bewegt gesperrte Teile nicht").clicked() {
                            for &i in &members {
                                self.proj.insts[i].locked = !locked;
                            }
                        }
                        let vis = members.iter().all(|&i| self.proj.insts[i].visible);
                        if theme::icon_button(ui, "👁", vis, "Sichtbar (nur Anzeige; geslict wird trotzdem)").clicked() {
                            for &i in &members {
                                self.proj.insts[i].visible = !vis;
                            }
                        }
                    });
                });
                let def = &self.proj.defs[d];
                if !def.orients.is_empty() {
                    let o = &def.orients[def.orient_idx.min(def.orients.len() - 1)];
                    let text = format!("🧭 Ausrichtung {}/{} · Bewertung {:.0} · Höhe {:.1} mm", def.orient_idx + 1, def.orients.len(), o.quality, o.height);
                    let tip = format!("Bauhöhe {:.2} · flache Flächen {:.2} · Querschnittssprünge {:.2} · Treppeneffekt {:.2}", o.terms[0], o.terms[1], o.terms[2], o.terms[3]);
                    ui.horizontal(|ui| {
                        ui.label(egui::RichText::new(text).size(11.0).color(p.muted)).on_hover_text(tip);
                        if ui.small_button("Nächste").on_hover_text("Zweit- und drittbeste Ausrichtung durchklicken").clicked() {
                            action = Some(("next_orient", d, 0));
                        }
                    });
                }
                egui::CollapsingHeader::new(egui::RichText::new(format!("Kopien ({})", members.len())).size(11.0).color(p.muted)).id_salt(("copies", d)).show(ui, |ui| {
                    for &i in &members {
                        let r = ui.selectable_label(self.sel.contains(&i), format!("Kopie {}{}", i + 1, if self.proj.insts[i].locked { "  🔒" } else { "" }));
                        if r.clicked() {
                            if !ui.input(|x| x.modifiers.command) {
                                self.sel.clear();
                            }
                            if !self.sel.remove(&i) {
                                self.sel.insert(i);
                            }
                        }
                        r.context_menu(|ui| {
                            for (label, act) in COPY_MENU {
                                if ui.button(label).clicked() {
                                    action = Some((act, i, 0));
                                    ui.close();
                                }
                            }
                        });
                    }
                });
            });
            let resp = inner.response.interact(Sense::click());
            if resp.clicked() {
                if !ui.input(|x| x.modifiers.command) {
                    self.sel.clear();
                }
                self.sel.extend(members.iter().copied());
            }
            resp.context_menu(|ui| {
                for (label, act) in COPY_MENU {
                    if ui.button(label).clicked() {
                        action = Some((act, members[0], 0));
                        ui.close();
                    }
                }
            });
        }
        let Some((act, i, n)) = action else { return };
        match act {
            "count" => {
                self.snapshot();
                let job = self.job;
                let have: Vec<usize> = (0..self.proj.insts.len()).filter(|&k| self.proj.insts[k].def == i && self.proj.insts[k].job == job).collect();
                if n > have.len() {
                    let src = self.proj.insts[*have.last().unwrap()].clone();
                    for k in 0..n - have.len() {
                        let mut c = src.clone();
                        c.pos.x += 5.0 * (k + 1) as f64;
                        c.locked = false;
                        self.proj.insts.push(c);
                    }
                } else {
                    let mut remove = have.len() - n;
                    for &k in have.iter().rev() {
                        if remove > 0 && !self.proj.insts[k].locked {
                            self.proj.insts.remove(k);
                            remove -= 1;
                        }
                    }
                    self.sel.clear();
                }
            }
            "next_orient" => {
                self.snapshot();
                let cnt = self.proj.defs[i].orients.len();
                let next = (self.proj.defs[i].orient_idx + 1) % cnt.max(1);
                self.apply_orientation(i, next);
            }
            "qty" => {
                self.sel = [i].into();
                self.open_qty();
            }
            "dup" => self.duplicate(i),
            "del" => {
                self.sel = [i].into();
                self.delete_selection();
            }
            "orient" => {
                self.sel = [i].into();
                self.start_orient(ctx);
            }
            "flat" => {
                self.sel = [i].into();
                self.mode = Mode::LayFlat;
            }
            "stl" => {
                let name = self.proj.defs[self.proj.insts[i].def].name.clone();
                if let Some(p) = rfd::FileDialog::new().add_filter("STL", &["stl"]).set_file_name(format!("{name}.stl")).save_file() {
                    if let Err(e) = geom::write_stl(&self.proj.world_mesh(i), &p) {
                        self.status = format!("STL-Export fehlgeschlagen: {e}");
                    }
                }
            }
            "job" => {
                self.snapshot();
                let inst = &mut self.proj.insts[i];
                inst.job = if inst.job == 1 { 2 } else { 1 };
                self.sel.clear();
            }
            _ => {}
        }
    }

    fn toolbar(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, rect: Rect) {
        let dark = self.prefs.dark;
        let w = 600.0;
        let r = Rect::from_min_size(Pos2::new(rect.center().x - w / 2.0, rect.top() + 12.0), Vec2::new(w, 52.0));
        ui.scope_builder(egui::UiBuilder::new().max_rect(r), |ui| {
            ui.vertical_centered(|ui| {
                theme::card(dark).inner_margin(egui::Margin::same(6)).show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 4.0;
                        if theme::icon_button(ui, "➕", false, "Hinzufügen – STL/3MF laden").clicked() {
                            if let Some(ps) = rfd::FileDialog::new().add_filter("3D-Modelle", &["stl", "3mf"]).pick_files() {
                                self.open_meshes(ctx, ps);
                            }
                        }
                        if theme::icon_button(ui, "🗑", false, "Löschen (Entf)").clicked() {
                            self.delete_selection();
                        }
                        ui.separator();
                        for (m, icon, tip) in [
                            (Mode::Move, "✥", "Verschieben (M) – ziehen, mit Umschalt in der Höhe"),
                            (Mode::Rotate, "🔄", "Drehen (R) – waagerecht ziehen"),
                            (Mode::Scale, "⤢", "Skalieren (S) – senkrecht ziehen"),
                            (Mode::LayFlat, "⬇", "Auf Fläche legen (F) – Fläche anklicken"),
                        ] {
                            if theme::icon_button(ui, icon, self.mode == m, tip).clicked() {
                                self.mode = if self.mode == m { Mode::Select } else { m };
                            }
                        }
                        ui.separator();
                        let idle = !self.busy();
                        if ui.add_enabled_ui(idle, |ui| theme::icon_button(ui, "🧭", false, "Auto-Ausrichten (O)")).inner.clicked() {
                            self.start_orient(ctx);
                        }
                        if ui.add_enabled_ui(idle, |ui| theme::icon_button(ui, "🧩", false, "Nesting / Anordnen (A)")).inner.clicked() {
                            self.start_nest(ctx);
                        }
                        let qty_open = self.qty.is_some();
                        if ui.add_enabled_ui(idle, |ui| theme::icon_button(ui, "🔢", qty_open, "Menge (Q) – feste Anzahl oder Bauraum füllen")).inner.clicked() {
                            self.open_qty();
                        }
                        ui.separator();
                        ui.add_enabled_ui(false, |ui| {
                            theme::icon_button(ui, "✂", false, "Schneiden – noch nicht verfügbar");
                            theme::icon_button(ui, "📏", false, "Messen – noch nicht verfügbar");
                        });
                    });
                });
            });
        });
    }

    fn prepare_view(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let size = ui.available_size();
        let (resp, painter) = ui.allocate_painter(size, Sense::click_and_drag());
        let rect = resp.rect;
        let dark = self.prefs.dark;
        let (top, bottom) = if dark { (Color32::from_rgb(0x24, 0x28, 0x30), Color32::from_rgb(0x12, 0x14, 0x18)) } else { (Color32::from_rgb(0xF7, 0xF8, 0xFA), Color32::from_rgb(0xDD, 0xE1, 0xE7)) };
        gradient(&painter, rect, top, bottom);
        let view = self.cam.view(rect);
        let s = self.proj.settings.clone();
        view3d::draw_floor(&painter, &view, s.build_diameter / 2.0, s.build_height, dark);

        let pointer = resp.hover_pos();
        self.hover_face = None;
        if self.mode == Mode::LayFlat {
            if let Some(pt) = pointer {
                self.hover_face = self.pick(&view, pt, true).map(|(i, t, _)| (i, t));
            }
        }
        let severe: BTreeSet<usize> = self.issues.iter().filter(|i| i.severe).flat_map(|i| i.parts.clone()).collect();
        let warn: BTreeSet<usize> = self.issues.iter().filter(|i| !i.severe).flat_map(|i| i.parts.clone()).collect();
        let accent = self.accent();
        let grey = if dark { Color32::from_rgb(205, 209, 215) } else { Color32::from_rgb(178, 184, 192) };
        let keepout_col = Color32::from_rgba_unmultiplied(130, 134, 142, 150);
        let hover_col = Color32::from_rgb(255, 214, 10);
        let color_of = |i: usize, inst: &Inst| {
            let mut base = grey;
            if inst.locked {
                base = Color32::from_rgb(140, 152, 170);
            }
            if warn.contains(&i) {
                base = theme::MODIFIED;
            }
            if severe.contains(&i) {
                base = theme::DANGER;
            }
            if self.sel.contains(&i) {
                base = lerp(base, accent, 0.25);
            }
            base
        };
        // Faces coplanar with the hovered one (lay-flat mode), in the part's own coordinates.
        let hover_tris = |i: usize| -> Vec<[V3; 3]> {
            let Some((_, t)) = self.hover_face.filter(|h| h.0 == i) else { return Vec::new() };
            let def = &self.proj.defs[self.proj.insts[i].def];
            let t = def.mesh.tris[t];
            let n = geom::tri_normal(&t).norm();
            let d = n.dot(t[0]);
            def.mesh.tris.iter().filter(|q| { let tn = geom::tri_normal(q).norm(); tn.dot(n) > 0.9998 && (tn.dot(q[0]) - d).abs() < 0.05 }).copied().collect()
        };
        if self.gpu {
            // GPU: every triangle, each shape uploaded once; only matrices and colours per frame.
            let mut scene = gpu3d::Scene::default();
            for i in self.job_insts() {
                let inst = &self.proj.insts[i];
                if !inst.visible {
                    continue;
                }
                let m = inst.matrix();
                scene.mesh(&self.proj.defs[inst.def].mesh, &m, inst.pos, color_of(i, inst));
                scene.tris(hover_tris(i), &m, inst.pos, hover_col);
            }
            if s.keepout_enabled && s.keepout_diameter > 0.0 {
                scene.tris(view3d::keepout_tris(&s), &M3::IDENTITY, V3::default(), keepout_col);
            }
            painter.add(scene.into_shape(&view, rect));
        } else {
            let total: usize = self.job_insts().iter().map(|&i| self.proj.defs[self.proj.insts[i].def].mesh.tris.len()).sum();
            let stride = (total / 150_000).max(1);
            let mut batch = TriBatch::default();
            if s.keepout_enabled && s.keepout_diameter > 0.0 {
                for t in view3d::keepout_tris(&s) {
                    batch.add(&view, &t, keepout_col);
                }
            }
            for i in self.job_insts() {
                let inst = &self.proj.insts[i];
                if !inst.visible {
                    continue;
                }
                let base = color_of(i, inst);
                let m = inst.matrix();
                let def = &self.proj.defs[inst.def];
                for t in def.mesh.tris.iter().step_by(stride) {
                    batch.add(&view, &t.map(|p| m.apply(p) + inst.pos), base);
                }
                for t in hover_tris(i) {
                    batch.add(&view, &t.map(|p| m.apply(p) + inst.pos), hover_col);
                }
            }
            painter.add(batch.into_shape());
        }
        for &i in &self.sel {
            if i < self.proj.insts.len() && self.proj.insts[i].visible && self.proj.insts[i].job == self.job {
                let inst = &self.proj.insts[i];
                let def = &self.proj.defs[inst.def];
                view3d::outline(&painter, &view, &def.mesh, &def.topo, &inst.matrix(), inst.pos, accent);
            }
        }
        self.draw_gizmo(&painter, &view);
        if let (Some(a), Some(b)) = (self.box_start, pointer) {
            painter.rect_stroke(Rect::from_two_pos(a, b), 4.0, Stroke::new(1.0, accent), egui::StrokeKind::Inside);
        }
        self.toolbar(ui, ctx, rect);
        self.view_cube(ui, rect);
        self.info_box(ui, rect);
        if self.sel.len() == 1 {
            self.transform_fields(ui, rect);
        }
        self.view_input(&resp, &view, ctx);
    }

    fn transform_fields(&mut self, ui: &mut egui::Ui, rect: Rect) {
        let i = *self.sel.iter().next().unwrap();
        if i >= self.proj.insts.len() {
            self.sel.clear();
            return;
        }
        let dark = self.prefs.dark;
        let p = theme::palette(dark);
        let r = Rect::from_min_size(Pos2::new(rect.left() + 16.0, rect.bottom() - 150.0), Vec2::new(250.0, 140.0));
        ui.scope_builder(egui::UiBuilder::new().max_rect(r), |ui| {
            theme::card(dark).show(ui, |ui| {
                let title = format!("{} · Kopie {}", self.proj.defs[self.proj.insts[i].def].name, i + 1);
                ui.label(egui::RichText::new(title).font(theme::bold(13.0)));
                let mut pos = self.proj.insts[i].pos;
                let mut changed = false;
                egui::Grid::new("xform").num_columns(6).spacing([6.0, 6.0]).show(ui, |ui| {
                    for (n, v) in [("X", &mut pos.x), ("Y", &mut pos.y), ("Z", &mut pos.z)] {
                        ui.label(egui::RichText::new(n).color(p.muted));
                        changed |= ui.add_sized([58.0, 22.0], egui::DragValue::new(v).speed(0.5).fixed_decimals(1)).changed();
                    }
                    ui.end_row();
                    for (k, n) in ["X°", "Y°", "Z°"].iter().enumerate() {
                        ui.label(egui::RichText::new(*n).color(p.muted));
                        ui.add_sized([58.0, 22.0], egui::DragValue::new(&mut self.rot_input[k]).speed(1.0));
                    }
                    ui.end_row();
                });
                if changed && !self.proj.insts[i].locked {
                    self.proj.insts[i].pos = pos;
                    self.rev += 1;
                }
                ui.horizontal(|ui| {
                    if ui.button("Drehung anwenden").clicked() {
                        self.snapshot();
                        let [x, y, z] = self.rot_input.map(|d| d.to_radians());
                        self.rotate_selection(M3::rot_z(z).mul(&M3::rot_y(y)).mul(&M3::rot_x(x)));
                        self.rot_input = [0.0; 3];
                    }
                    let mut sc = self.proj.insts[i].scale * 100.0;
                    if ui.add_sized([70.0, 22.0], egui::DragValue::new(&mut sc).range(1.0..=1000.0).speed(0.5).suffix(" %")).on_hover_text("Skalierung").changed() {
                        self.proj.insts[i].scale = sc / 100.0;
                        self.rev += 1;
                    }
                });
            });
        });
    }

    fn pick(&self, view: &view3d::View, p: Pos2, selected_only: bool) -> Option<(usize, usize, f64)> {
        let (o, d) = view.ray(p);
        let mut best: Option<(usize, usize, f64)> = None;
        for i in self.job_insts() {
            let inst = &self.proj.insts[i];
            if !inst.visible || (selected_only && !self.sel.is_empty() && !self.sel.contains(&i)) {
                continue;
            }
            let (lo, hi) = self.proj.world_bounds(i);
            match geom::ray_box(o, d, lo, hi) {
                None => continue,
                Some(t) if best.is_some_and(|b| t > b.2) => continue,
                _ => {}
            }
            let m = inst.matrix();
            for (ti, t) in self.proj.defs[inst.def].mesh.tris.iter().enumerate() {
                let w = t.map(|q| m.apply(q) + inst.pos);
                if let Some(dist) = geom::ray_tri(o, d, &w) {
                    if best.is_none_or(|b| dist < b.2) {
                        best = Some((i, ti, dist));
                    }
                }
            }
        }
        best
    }

    fn view_input(&mut self, resp: &egui::Response, view: &view3d::View, ctx: &egui::Context) {
        if resp.hovered() {
            let scroll = ctx.input(|i| i.smooth_scroll_delta.y);
            if scroll != 0.0 {
                self.cam.dist = (self.cam.dist * (-(scroll as f64) * 0.0015).exp()).clamp(20.0, 3000.0);
            }
        }
        let shift = ctx.input(|i| i.modifiers.shift);
        let ctrl = ctx.input(|i| i.modifiers.command);
        let d = resp.drag_delta();
        let manip = matches!(self.mode, Mode::Move | Mode::Rotate | Mode::Scale) && !self.sel.is_empty();
        if resp.drag_started_by(PointerButton::Primary) {
            if manip {
                self.snapshot();
            } else if self.mode == Mode::Select && shift {
                self.box_start = resp.interact_pointer_pos();
            }
        }
        if resp.dragged_by(PointerButton::Primary) {
            if manip {
                let c = self.selection_center().unwrap_or_default();
                match self.mode {
                    Mode::Move => {
                        let delta = if shift { v3(0.0, 0.0, -d.y as f64 * self.cam.dist / view.f) } else { view.drag_on_ground(c, d.x, d.y) };
                        for &i in &self.sel {
                            if !self.proj.insts[i].locked {
                                self.proj.insts[i].pos = self.proj.insts[i].pos + delta;
                            }
                        }
                        self.rev += 1;
                    }
                    Mode::Rotate => self.rotate_selection(M3::rot_z(d.x as f64 * 0.01)),
                    Mode::Scale => {
                        let f = (1.0 - d.y as f64 * 0.005).clamp(0.5, 2.0);
                        for &i in &self.sel {
                            if !self.proj.insts[i].locked {
                                self.proj.insts[i].scale = (self.proj.insts[i].scale * f).clamp(0.01, 10.0);
                            }
                        }
                        self.rev += 1;
                    }
                    _ => {}
                }
            } else if self.box_start.is_none() {
                self.cam.yaw -= d.x as f64 * 0.008;
                self.cam.pitch = (self.cam.pitch + d.y as f64 * 0.008).clamp(-1.55, 1.55);
            }
        }
        if resp.drag_stopped() {
            if let (Some(a), Some(b)) = (self.box_start.take(), resp.interact_pointer_pos()) {
                let r = Rect::from_two_pos(a, b);
                if !ctrl {
                    self.sel.clear();
                }
                for i in self.job_insts() {
                    let (lo, hi) = self.proj.world_bounds(i);
                    if let Some((p, _)) = view.project((lo + hi) * 0.5) {
                        if r.contains(p) {
                            self.sel.insert(i);
                        }
                    }
                }
            }
            if manip {
                for i in self.sel.clone() {
                    let (lo, _) = self.proj.world_bounds(i);
                    if lo.z < 0.0 {
                        self.drop_to_floor(i);
                    }
                }
            }
        }
        if resp.dragged_by(PointerButton::Secondary) || resp.dragged_by(PointerButton::Middle) {
            let s = self.cam.dist / view.f;
            self.cam.target = self.cam.target - view.right * (d.x as f64 * s) + view.up * (d.y as f64 * s);
        }
        if resp.clicked() {
            let Some(p) = resp.interact_pointer_pos() else { return };
            if self.mode == Mode::LayFlat {
                if let Some((i, t)) = self.hover_face {
                    self.lay_flat(i, t);
                }
                return;
            }
            match self.pick(view, p, false) {
                Some((i, _, _)) => {
                    if !ctrl {
                        self.sel.clear();
                    }
                    if !self.sel.remove(&i) {
                        self.sel.insert(i);
                    }
                }
                None if !ctrl => self.sel.clear(),
                None => {}
            }
        }
    }

    fn lay_flat(&mut self, i: usize, t: usize) {
        self.snapshot();
        let inst = &self.proj.insts[i];
        let tri = self.proj.defs[inst.def].mesh.tris[t];
        let n = inst.rot.apply(geom::tri_normal(&tri)).norm();
        let (lo, hi) = self.proj.world_bounds(i);
        let c = (lo + hi) * 0.5;
        let r = M3::align(n, v3(0.0, 0.0, -1.0));
        self.proj.insts[i].rot = r.mul(&self.proj.insts[i].rot);
        let (lo2, hi2) = self.proj.world_bounds(i);
        let c2 = (lo2 + hi2) * 0.5;
        self.proj.insts[i].pos = self.proj.insts[i].pos + v3(c.x - c2.x, c.y - c2.y, lo.z - lo2.z);
        self.mode = Mode::Select;
        self.rev += 1;
    }

    fn draw_gizmo(&self, painter: &egui::Painter, view: &view3d::View) {
        let Some(c) = self.selection_center() else { return };
        let len = 25.0;
        match self.mode {
            Mode::Move => {
                for (d, col) in [(v3(1.0, 0.0, 0.0), Color32::RED), (v3(0.0, 1.0, 0.0), Color32::GREEN), (v3(0.0, 0.0, 1.0), Color32::from_rgb(70, 120, 255))] {
                    view3d::line3(painter, view, c, c + d * len, Stroke::new(3.0, col));
                    if let Some((p, _)) = view.project(c + d * len) {
                        painter.circle_filled(p, 5.0, col);
                    }
                }
            }
            Mode::Rotate => {
                let p = |k: usize| {
                    let a = k as f64 / 48.0 * 2.0 * PI;
                    c + v3(a.cos(), a.sin(), 0.0) * len
                };
                for k in 0..48 {
                    view3d::line3(painter, view, p(k), p(k + 1), Stroke::new(3.0, Color32::from_rgb(70, 120, 255)));
                }
            }
            Mode::Scale => {
                for &i in &self.sel {
                    let (lo, hi) = self.proj.world_bounds(i);
                    for x in [lo.x, hi.x] {
                        for y in [lo.y, hi.y] {
                            for z in [lo.z, hi.z] {
                                if let Some((p, _)) = view.project(v3(x, y, z)) {
                                    painter.rect_filled(Rect::from_center_size(p, Vec2::splat(7.0)), 1.0, Color32::WHITE);
                                }
                            }
                        }
                    }
                }
            }
            _ => {}
        }
    }

    fn view_cube(&mut self, ui: &mut egui::Ui, rect: Rect) {
        let size = 96.0;
        let area = Rect::from_min_size(Pos2::new(rect.right() - size - 16.0, rect.top() + 12.0), Vec2::splat(size));
        let resp = ui.interact(area, egui::Id::unique("viewcube"), Sense::click());
        let view = self.cam.view(rect);
        let p = theme::palette(self.prefs.dark);
        let c = area.center();
        let k = size as f64 * 0.3;
        let proj = |v: V3| Pos2::new(c.x + (v.dot(view.right) * k) as f32, c.y - (v.dot(view.up) * k) as f32);
        let faces: [(V3, &str, f64, f64); 6] = [
            (v3(0.0, 0.0, 1.0), "Oben", self.cam.yaw, 1.55),
            (v3(0.0, 0.0, -1.0), "Unten", self.cam.yaw, -1.55),
            (v3(0.0, -1.0, 0.0), "Vorne", -PI / 2.0, 0.0),
            (v3(0.0, 1.0, 0.0), "Hinten", PI / 2.0, 0.0),
            (v3(1.0, 0.0, 0.0), "Rechts", 0.0, 0.0),
            (v3(-1.0, 0.0, 0.0), "Links", PI, 0.0),
        ];
        let mut vis: Vec<(f64, Vec<Pos2>, &str, f64, f64)> = Vec::new();
        for (n, label, yaw, pitch) in faces {
            let facing = n.dot(-view.fwd);
            if facing <= 0.12 {
                continue;
            }
            let (u, w) = if n.z.abs() > 0.5 {
                (v3(1.0, 0.0, 0.0), v3(0.0, 1.0, 0.0))
            } else if n.x.abs() > 0.5 {
                (v3(0.0, 1.0, 0.0), v3(0.0, 0.0, 1.0))
            } else {
                (v3(1.0, 0.0, 0.0), v3(0.0, 0.0, 1.0))
            };
            let pts = vec![proj(n + u + w), proj(n + u - w), proj(n - u - w), proj(n - u + w)];
            vis.push((facing, pts, label, yaw, pitch));
        }
        vis.sort_by(|a, b| a.0.total_cmp(&b.0));
        let hover = resp.hover_pos();
        let mut clicked: Option<(f64, f64)> = None;
        for (_, pts, label, yaw, pitch) in &vis {
            let inside = hover.is_some_and(|h| inside_convex(pts, h));
            let fill = if inside { self.accent() } else { p.panel };
            ui.painter().add(egui::Shape::convex_polygon(pts.clone(), fill, Stroke::new(1.0, p.border)));
            let centre = pts.iter().fold(Vec2::ZERO, |a, q| a + q.to_vec2()) / 4.0;
            ui.painter().text(centre.to_pos2(), egui::Align2::CENTER_CENTER, *label, egui::FontId::proportional(10.0), if inside { Color32::WHITE } else { p.text });
            if inside && resp.clicked() {
                clicked = Some((*yaw, *pitch));
            }
        }
        if let Some((yaw, pitch)) = clicked {
            self.cam.yaw = yaw;
            self.cam.pitch = pitch;
        }
        let iso = Rect::from_min_size(Pos2::new(area.center().x - 22.0, area.bottom() + 4.0), Vec2::new(44.0, 20.0));
        if ui.put(iso, egui::Button::new(egui::RichText::new("Iso").size(11.0)).corner_radius(6)).clicked() {
            self.cam.preset("Iso");
        }
    }

    /// Parts, build height, layers, packing density, time, powder kg, parts g — all after the
    /// shrink compensation, as the slicer will print them.
    #[allow(clippy::type_complexity)]
    fn metrics(&self) -> (usize, f64, usize, f64, f64, f64, f64, f64) {
        let ids = self.job_insts();
        let s = &self.proj.settings;
        let (mut lo, mut hi, mut vol) = (f64::MAX, 0.0f64, 0.0);
        for &i in &ids {
            let (a, b) = self.proj.world_bounds(i);
            lo = lo.min(a.z);
            hi = hi.max(b.z);
            let inst = &self.proj.insts[i];
            vol += self.proj.defs[inst.def].volume * inst.scale.powi(3);
        }
        if ids.is_empty() {
            return (0, 0.0, 0, 0.0, 0.0, 0.0, 0.0, 0.0);
        }
        // Shrink compensation: each part grows from its own bottom, X/Y around its centre.
        let lo = lo.max(0.0);
        hi = lo + (hi - lo) * s.scale_z;
        vol *= s.scale_xy * s.scale_xy * s.scale_z;
        let layers = ((hi - lo) / s.layer_thickness).ceil().max(0.0) as usize;
        let area = PI * (s.build_diameter / 2.0).powi(2);
        let density = if hi > 0.0 { vol / (area * hi) } else { 0.0 };
        let part_g = vol / 1000.0 * s.part_density;
        // Time and powder the way Central counts them: besides the part layers the machine heats
        // up, lays a hot bed, insulates the top and cools down, and all of that needs powder too.
        let est = print_estimate(s, layers, density, hi);
        let powder_area = PI * (s.powder_diameter.max(s.build_diameter) / 2.0).powi(2);
        let powder_kg = powder_area * est.powder_height_mm / 1000.0 * s.powder_density / 1000.0;
        (ids.len(), hi, layers, density, est.print_min() * 60.0, powder_kg, part_g, est.cooldown_min * 60.0)
    }

    fn info_box(&self, ui: &mut egui::Ui, rect: Rect) {
        let (n, h, layers, dens, t, kg, part_g, cool) = self.metrics();
        let dark = self.prefs.dark;
        let p = theme::palette(dark);
        let unplaced = self.nest_info.as_ref().map(|r| r.unplaced.len()).unwrap_or(0);
        let severe = self.issues.iter().filter(|i| i.severe).count();
        let extra = (unplaced > 0) as usize + (severe > 0) as usize;
        let w = 300.0;
        let hgt = 300.0 + 22.0 * extra as f32;
        let r = Rect::from_min_size(Pos2::new(rect.right() - w - 16.0, rect.bottom() - hgt - 16.0), Vec2::new(w, hgt));
        ui.scope_builder(egui::UiBuilder::new().max_rect(r), |ui| {
            let fill = Color32::from_rgba_unmultiplied(p.panel.r(), p.panel.g(), p.panel.b(), 225);
            egui::Frame::new().fill(fill).stroke(Stroke::new(1.0, p.border)).corner_radius(8).inner_margin(egui::Margin::same(12)).show(ui, |ui| {
                ui.set_width(w - 24.0);
                egui::Grid::new("info").num_columns(3).spacing([8.0, 6.0]).show(ui, |ui| {
                    let row = |ui: &mut egui::Ui, icon: &str, label: &str, value: String| {
                        ui.label(egui::RichText::new(icon).color(theme::ACCENT));
                        ui.label(egui::RichText::new(label).color(p.muted));
                        ui.label(egui::RichText::new(value).font(theme::bold(13.0)));
                        ui.end_row();
                    };
                    row(ui, "🧩", "Teile", n.to_string());
                    row(ui, "↕", "Bauhöhe", format!("{h:.1} mm"));
                    row(ui, "☰", "Schichten", layers.to_string());
                    ui.label(egui::RichText::new("▦").color(theme::ACCENT));
                    ui.label(egui::RichText::new("Dichte").color(p.muted));
                    ui.add(egui::ProgressBar::new(dens as f32).desired_width(100.0).text(format!("{:.1} %", dens * 100.0)));
                    ui.end_row();
                    ui.label(egui::RichText::new("⏱").color(theme::ACCENT));
                    ui.label(egui::RichText::new("Druckzeit").color(p.muted)).on_hover_text("Maschine belegt: Aufheizen, Heißbett, Teile-Schichten und Isolierschichten oben. Berechnet wie in Central.");
                    ui.label(egui::RichText::new(format!("≈ {}", hms(t))).font(theme::bold(13.0)));
                    ui.end_row();
                    ui.label(egui::RichText::new("❄").color(theme::ACCENT));
                    ui.label(egui::RichText::new("bis Entnahme").color(p.muted)).on_hover_text("Druckzeit plus Abkühlen im Bauraum (mindestens 1 Stunde), danach können die Teile heraus.");
                    ui.label(egui::RichText::new(format!("≈ {}", hms(t + cool))).font(theme::bold(13.0)));
                    ui.end_row();
                    row(ui, "⚖", "Teilegewicht", format!("≈ {part_g:.0} g"));
                    row(ui, "▤", "Pulver im Bauraum", format!("≈ {kg:.2} kg"));
                    // Fresh powder a job uses up: the fresh share of the fill, at least the parts.
                    let used_g = (kg * 1000.0 * self.proj.settings.powder_refresh / 100.0).max(part_g);
                    ui.label(egui::RichText::new("♻").color(theme::ACCENT));
                    ui.label(egui::RichText::new("Pulververbrauch").color(p.muted)).on_hover_text(format!(
                        "Neupulver, das dieser Job verbraucht: {:.0} % Auffrischrate × Pulver im Bauraum, mindestens das Teilegewicht. Der Rest wird abgesiebt und wiederverwendet. Auffrischrate unter Einstellungen → Schätzung.",
                        self.proj.settings.powder_refresh
                    ));
                    ui.label(egui::RichText::new(format!("≈ {used_g:.0} g")).font(theme::bold(13.0)));
                    ui.end_row();
                });
                if unplaced > 0 {
                    ui.label(egui::RichText::new(format!("⚠ {unplaced} Teil(e) passen nicht – Rechtsklick „In anderen Druckjob“")).color(theme::MODIFIED).size(11.0));
                }
                if severe > 0 {
                    ui.label(egui::RichText::new(format!("⚠ {severe} Problem(e), rot markiert")).color(theme::DANGER).size(11.0));
                }
            });
        });
    }

    // ------------------------------------------------------------------ quantity / fill the volume

    fn open_qty(&mut self) {
        let d = match self.sel.iter().next() {
            Some(&i) if i < self.proj.insts.len() => self.proj.insts[i].def,
            _ => {
                let defs: BTreeSet<usize> = self.job_insts().iter().map(|&i| self.proj.insts[i].def).collect();
                if defs.len() == 1 {
                    *defs.iter().next().unwrap()
                } else {
                    self.status = "Bitte zuerst ein Teil auswählen".into();
                    return;
                }
            }
        };
        let have = self.job_insts().iter().filter(|&&i| self.proj.insts[i].def == d).count();
        self.qty = Some(Qty { def: d, fill: false, count: have.max(1), keep_others: true, limit_height: false, max_height: 60.0, result: None });
    }

    fn start_qty(&mut self, ctx: &egui::Context) {
        let Some(q) = &self.qty else { return };
        if self.busy() {
            return;
        }
        let d = q.def;
        let job = self.job;
        let Some(src) = (0..self.proj.insts.len()).find(|&i| self.proj.insts[i].def == d && self.proj.insts[i].job == job).or_else(|| (0..self.proj.insts.len()).find(|&i| self.proj.insts[i].def == d)) else {
            return;
        };
        let base = self.proj.insts[src].clone();
        let mesh = Arc::new(slice::scale_centered(&self.proj.defs[d].mesh, &self.proj.settings));
        let mut s = self.proj.settings.clone();
        if q.fill && q.limit_height {
            s.build_height = (q.max_height + s.top_gap).min(s.build_height);
        }
        let fill = q.fill;
        // Parts that stay where they are: the job's other parts (and, when filling gaps, its copies of this part).
        let keep = !fill || q.keep_others;
        let others: Vec<NestPart> = if keep {
            self.job_insts()
                .into_iter()
                .filter(|&i| fill || self.proj.insts[i].def != d || self.proj.insts[i].locked)
                .map(|i| {
                    let inst = &self.proj.insts[i];
                    NestPart { id: i, def: inst.def, mesh: Arc::new(slice::scale_centered(&self.proj.defs[inst.def].mesh, &self.proj.settings)), rot: inst.matrix(), pos: inst.pos, locked: true }
                })
                .collect()
        } else {
            vec![]
        };
        let max_job = self.proj.insts.iter().map(|i| i.job).max().unwrap_or(1);
        let first_job = if keep { job } else { max_job + 1 };
        let next_job = max_job.max(first_job) + 1;
        let count = if fill {
            // Upper bound: usable cylinder volume / thickened bounding box of one copy.
            let (lo, hi) = mesh.transformed(&base.matrix(), V3::default()).bounds();
            let g = s.part_gap;
            let one = (hi.x - lo.x + g) * (hi.y - lo.y + g) * (hi.z - lo.z + g);
            let r = s.build_diameter / 2.0 - s.wall_gap;
            let usable = PI * r * r * (s.build_height - s.floor_gap - s.top_gap).max(0.0);
            ((usable / one.max(1e-6)) * 1.3).ceil().clamp(1.0, 1500.0) as usize
        } else {
            q.count.max(1)
        };
        let scale = base.scale;
        const BIG: usize = 1 << 40;
        self.task = Some(spawn("Menge", ctx, move |cancel, prog| {
            let mut remaining: Vec<usize> = (0..count).collect();
            let mut out: Vec<(u8, M3, V3)> = Vec::new();
            let mut per_job: Vec<(u8, usize)> = Vec::new();
            let (mut density, mut height) = (0.0, 0.0);
            let mut job_no = first_job;
            for round in 0..20 {
                let mut parts: Vec<NestPart> = if round == 0 { others.clone() } else { vec![] };
                for &k in &remaining {
                    parts.push(NestPart { id: BIG + k, def: d, mesh: mesh.clone(), rot: base.matrix(), pos: V3::default(), locked: false });
                }
                let label = format!("Druckjob {job_no}");
                let Some(r) = nest::nest(&parts, &s, cancel, &mut |f, m| prog(f, format!("{label}: {m}"))) else {
                    return Outcome::Cancelled;
                };
                let placed: Vec<&nest::Placement> = r.placed.iter().filter(|p| p.id >= BIG).collect();
                if round == 0 {
                    density = r.density;
                    height = r.height;
                }
                per_job.push((job_no, placed.len()));
                for p in &placed {
                    out.push((job_no, p.rot, p.pos));
                }
                remaining = r.unplaced.iter().filter(|&&id| id >= BIG).map(|id| id - BIG).collect();
                if fill || remaining.is_empty() || placed.is_empty() {
                    break;
                }
                job_no = if round == 0 { next_job } else { job_no + 1 };
            }
            let layers = (height / s.layer_thickness).ceil();
            let time_s = print_estimate(&s, layers as usize, density, height).print_min() * 60.0;
            Outcome::Qty(Box::new(QtyResult { def: d, fill, scale, placements: out, per_job, first_job, unfit: remaining.len(), density, height, time_s, replace: !fill, requested: count }))
        }));
    }

    fn apply_qty(&mut self, only_first: bool) {
        let Some(res) = self.qty.as_mut().and_then(|q| q.result.take()) else { return };
        self.snapshot();
        if res.replace {
            let job = self.job;
            let mut k = self.proj.insts.len();
            while k > 0 {
                k -= 1;
                let inst = &self.proj.insts[k];
                if inst.def == res.def && inst.job == job && !inst.locked {
                    self.proj.insts.remove(k);
                }
            }
        }
        let mut added = 0;
        for (job, rot, pos) in &res.placements {
            if only_first && *job != res.first_job {
                continue;
            }
            let mut r = *rot;
            for row in &mut r.0 {
                for v in row.iter_mut() {
                    *v /= res.scale.max(1e-9);
                }
            }
            self.proj.insts.push(Inst { def: res.def, rot: r, scale: res.scale, pos: *pos, locked: false, visible: true, job: *job });
            added += 1;
        }
        self.sel.clear();
        self.job = res.first_job;
        self.qty = None;
        self.status = format!("{added} Kopie(n) übernommen");
    }

    fn qty_window(&mut self, ctx: &egui::Context) {
        if self.qty.is_none() {
            return;
        }
        let p = theme::palette(self.prefs.dark);
        let busy = self.busy();
        let mut open = true;
        let mut start = false;
        let mut apply: Option<bool> = None;
        let mut close = false;
        let name = self.qty.as_ref().map(|q| self.proj.defs.get(q.def).map(|d| d.name.clone()).unwrap_or_default()).unwrap_or_default();
        egui::Window::new(egui::RichText::new("🔢  Menge").font(theme::bold(15.0)))
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .default_width(380.0)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                let q = self.qty.as_mut().unwrap();
                ui.label(egui::RichText::new(format!("Teil: {name}")).color(p.muted));
                segment(ui, &mut q.fill, &[(false, "Feste Anzahl"), (true, "Bauraum maximal füllen")], 170.0);
                if !q.fill {
                    ui.horizontal(|ui| {
                        ui.label("Ich brauche");
                        ui.add(egui::DragValue::new(&mut q.count).range(1..=2000));
                        ui.label("Stück");
                    });
                    ui.label(egui::RichText::new("Die Kopien werden erzeugt und genestet; die anderen Teile bleiben liegen.").color(p.muted).size(11.0));
                } else {
                    ui.checkbox(&mut q.keep_others, "Zusammen mit schon platzierten Teilen (Lücken auffüllen)");
                    if !q.keep_others {
                        ui.label(egui::RichText::new("Ohne diese Option kommt das Ergebnis in einen neuen, leeren Druckjob.").color(p.muted).size(11.0));
                    }
                    ui.horizontal(|ui| {
                        ui.checkbox(&mut q.limit_height, "Nur bis");
                        ui.add_enabled(q.limit_height, egui::DragValue::new(&mut q.max_height).range(5.0..=500.0).suffix(" mm"));
                        ui.label("Bauhöhe füllen");
                    });
                }
                ui.label(egui::RichText::new("Abstände, Wandabstand, Sensorfleck und Zeitlimit kommen aus den Einstellungen.").color(p.muted).size(11.0));
                if ui.add_enabled(!busy, egui::Button::new("Berechnen").fill(theme::ACCENT)).clicked() {
                    start = true;
                }
                if let Some(r) = &q.result {
                    ui.separator();
                    let first = r.per_job.first().map(|p| p.1).unwrap_or(0);
                    if r.fill {
                        ui.label(egui::RichText::new(format!("{first} Stück passen")).font(theme::bold(15.0)));
                    } else {
                        ui.label(egui::RichText::new(format!("{first} von {} Stück passen in Druckjob {}", r.requested, r.first_job)).font(theme::bold(15.0)));
                    }
                    ui.label(format!("Packungsdichte {:.0} % · Bauhöhe {:.0} mm · Druckzeit ca. {}", r.density * 100.0, r.height, hms(r.time_s)));
                    let multi = r.per_job.len() > 1 || r.unfit > 0;
                    if !r.fill && multi {
                        let list: Vec<String> = r.per_job.iter().map(|(j, n)| format!("Druckjob {j}: {n}")).collect();
                        ui.label(egui::RichText::new(format!("Passt nicht in einen Bauraum → {}", list.join(", "))).color(theme::MODIFIED));
                        if r.unfit > 0 {
                            ui.label(egui::RichText::new(format!("{} Stück passen in keinen Bauraum", r.unfit)).color(theme::DANGER));
                        }
                    }
                    ui.horizontal(|ui| {
                        if !r.fill && r.per_job.len() > 1 {
                            if ui.add(egui::Button::new(format!("Auf {} Druckjobs verteilen", r.per_job.len())).fill(theme::ACCENT)).clicked() {
                                apply = Some(false);
                            }
                            if ui.button(format!("Nur {first} übernehmen")).clicked() {
                                apply = Some(true);
                            }
                        } else if ui.add(egui::Button::new("Übernehmen").fill(theme::ACCENT)).clicked() {
                            apply = Some(false);
                        }
                        if ui.button("Abbrechen").clicked() {
                            close = true;
                        }
                    });
                }
            });
        if start {
            self.start_qty(ctx);
        }
        if let Some(only_first) = apply {
            self.apply_qty(only_first);
        }
        if close || !open {
            self.qty = None;
        }
    }

    // ------------------------------------------------------------------ preview

    #[allow(clippy::type_complexity)]
    fn preview_job(&self) -> Option<(&Job, Option<&Vec<Vec<u16>>>, f64, f64, f64)> {
        if self.preview_imported {
            let (l, _, burn) = self.imported.as_ref()?;
            let h = self.proj.settings.layer_thickness;
            Some((&l.job, None, h / 2.0, h, *burn))
        } else {
            let (r, _, _) = self.sliced.as_ref()?;
            Some((&r.job, Some(&r.owner), r.z0, r.layer_h, r.burn_mm))
        }
    }

    fn preview_side(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.label("Quelle:");
            ui.add_enabled_ui(self.sliced.is_some(), |ui| ui.selectable_value(&mut self.preview_imported, false, "Projekt"));
            ui.add_enabled_ui(self.imported.is_some(), |ui| ui.selectable_value(&mut self.preview_imported, true, "Datei"));
        });
        if self.preview_job().is_none() {
            ui.label("Noch nichts zu zeigen: oben „Bauraum slicen“ oder eine .amprint-Datei öffnen.");
            return;
        }
        ui.separator();
        ui.strong("Legende");
        ui.horizontal(|ui| {
            ui.selectable_value(&mut self.color_by_part, false, "nach Vektortyp");
            ui.selectable_value(&mut self.color_by_part, true, "nach Teil");
        });
        ui.checkbox(&mut self.show_hatch, egui::RichText::new("■ Schraffur (200)").color(HATCH));
        ui.checkbox(&mut self.show_contour, egui::RichText::new("■ Kontur (300)").color(CONTOUR));
        ui.checkbox(&mut self.show_jumps, egui::RichText::new("■ Sprünge").color(JUMP));
        ui.horizontal(|ui| {
            ui.selectable_value(&mut self.view2d, false, "3D");
            ui.selectable_value(&mut self.view2d, true, "2D-Draufsicht");
        });
        ui.separator();
        ui.strong("Zusammenfassung");
        let s = self.proj.settings.clone();
        let (layers, burn_mm, name) = {
            let (job, _, _, _, burn) = self.preview_job().unwrap();
            let burn_mm = if self.preview_imported { burn * s.scale_um_per_unit / 1000.0 } else { burn };
            (job.layers.len(), burn_mm, job.name.clone())
        };
        let height = layers as f64 * s.layer_thickness;
        let area = PI * (s.build_diameter * s.scale_xy / 2.0).powi(2);
        let dens = if height > 0.0 { (burn_mm * s.hatch_spacing * s.layer_thickness / (area * height)).min(1.0) } else { 0.0 };
        let pe = print_estimate(&s, layers, dens, height);
        let est = pe.print_min() * 60.0;
        ui.label(format!("Name: {name}"));
        ui.label(format!("Schichten: {layers}"));
        ui.label(format!("Belichtung gesamt: {:.1} m", burn_mm / 1000.0));
        ui.label(format!("Zeit (geschätzt): {}", hms(est)));
        ui.label(format!("bis Entnahme: {}", hms(est + pe.cooldown_min * 60.0)));
        if self.preview_imported {
            ui.separator();
            if ui.button("Selbsttest: unverändert neu schreiben").on_hover_text("Payload und Prüfsumme müssen bitgleich sein").clicked() {
                if let Some((l, _, _)) = &self.imported {
                    self.selftest = Some(amprint::roundtrip_report(l));
                }
            }
            if let Some(t) = &self.selftest {
                ui.label(t.clone());
            }
            if ui.button("Als .amprint speichern (unverändert)…").clicked() {
                if let Some((l, _, _)) = &self.imported {
                    if let Some(p) = rfd::FileDialog::new().add_filter("Druckjob", &["amprint"]).set_file_name(format!("{}.amprint", l.job.name)).save_file() {
                        let mut job = l.job.clone();
                        job.name = p.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or(job.name);
                        self.status = match amprint::write_file(&p, &job, &amprint::encode_payload(&l.job)) {
                            Ok(c) => format!("Gespeichert, Prüfsumme {c}"),
                            Err(e) => format!("Fehler: {e}"),
                        };
                    }
                }
            }
        } else {
            ui.separator();
            ui.strong("Hinweise und Warnungen");
            if self.issues.is_empty() {
                ui.label("Keine");
            }
            let h = s.layer_thickness;
            let z0 = self.sliced.as_ref().map(|r| r.0.z0).unwrap_or(h / 2.0);
            let mut jump: Option<(f64, Vec<usize>)> = None;
            for is in &self.issues {
                let txt = format!(
                    "{} {} (Kopie {})",
                    if is.severe { "⚠" } else { "•" },
                    is.message,
                    is.parts.iter().map(|p| (p + 1).to_string()).collect::<Vec<_>>().join(", ")
                );
                let color = if is.severe { theme::DANGER } else { theme::MODIFIED };
                if ui.add(egui::Link::new(egui::RichText::new(txt).color(color))).on_hover_text("Zur Stelle springen").clicked() {
                    jump = Some((is.at.z, is.parts.clone()));
                }
            }
            if let Some((z, parts)) = jump {
                let n = layers.saturating_sub(1);
                self.layer_hi = (((z - z0) / h).round().max(0.0) as usize).min(n);
                self.layer_lo = self.layer_lo.min(self.layer_hi);
                self.sel = parts.into_iter().collect();
                self.pcam.target = v3(0.0, 0.0, z);
                self.play = usize::MAX;
            }
        }
    }

    fn layer_slider(&mut self, ui: &mut egui::Ui) {
        let Some((job, _, z0, h, _)) = self.preview_job() else { return };
        let n = job.layers.len();
        if n == 0 {
            return;
        }
        let max = n - 1;
        self.layer_hi = self.layer_hi.min(max);
        self.layer_lo = self.layer_lo.min(self.layer_hi);
        ui.label(format!("{}\n{:.2} mm", self.layer_hi, z0 + self.layer_hi as f64 * h));
        let size = Vec2::new(ui.available_width(), (ui.available_height() - 40.0).max(50.0));
        let (resp, painter) = ui.allocate_painter(size, Sense::click_and_drag());
        let r = resp.rect;
        let track = Rect::from_center_size(r.center(), Vec2::new(6.0, r.height() - 20.0));
        painter.rect_filled(track, 3.0, ui.visuals().widgets.inactive.bg_fill);
        let ypos = |v: usize| track.bottom() - track.height() * v as f32 / max.max(1) as f32;
        painter.rect_filled(Rect::from_x_y_ranges(track.x_range(), ypos(self.layer_hi)..=ypos(self.layer_lo)), 3.0, self.accent());
        for (v, is_hi) in [(self.layer_lo, false), (self.layer_hi, true)] {
            let c = Pos2::new(track.center().x, ypos(v));
            painter.circle_filled(c, 9.0, if self.drag_handle == Some(is_hi) { self.accent() } else { Color32::WHITE });
            painter.circle_stroke(c, 9.0, Stroke::new(1.5, Color32::DARK_GRAY));
        }
        if let Some(p) = resp.interact_pointer_pos() {
            let v = (((track.bottom() - p.y) / track.height()) * max as f32).round().clamp(0.0, max as f32) as usize;
            if resp.drag_started() || resp.clicked() {
                let dh = (v as isize - self.layer_hi as isize).abs();
                let dl = (v as isize - self.layer_lo as isize).abs();
                self.drag_handle = Some(dh <= dl);
            }
            match self.drag_handle {
                Some(true) => self.layer_hi = v.max(self.layer_lo),
                Some(false) => self.layer_lo = v.min(self.layer_hi),
                None => {}
            }
            self.play = usize::MAX;
        }
        if resp.drag_stopped() || resp.clicked() {
            self.drag_handle = None;
        }
        ui.label(format!("{}\n{:.2} mm", self.layer_lo, z0 + self.layer_lo as f64 * h));
    }

    fn play_bar(&mut self, ui: &mut egui::Ui) {
        let Some((job, _, _, _, _)) = self.preview_job() else { return };
        let n = job.layers.get(self.layer_hi).map(|l| l.len()).unwrap_or(0);
        ui.horizontal(|ui| {
            if ui.button(if self.playing { "Pause" } else { "Abspielen" }).clicked() {
                self.playing = !self.playing;
                if self.play >= n {
                    self.play = 0;
                }
            }
            let mut p = self.play.min(n);
            ui.spacing_mut().slider_width = (ui.available_width() - 160.0).max(100.0);
            if ui.add(egui::Slider::new(&mut p, 0..=n).text("Laserbahn")).changed() {
                self.play = p;
                self.playing = false;
            }
        });
        if self.playing {
            self.play = self.play.saturating_add((n / 300).max(1));
            if self.play >= n {
                self.play = n;
                self.playing = false;
            }
        }
    }

    fn preview_view(&mut self, ui: &mut egui::Ui) {
        if self.preview_job().is_none() {
            ui.centered_and_justified(|ui| ui.label("Keine Schichten"));
            return;
        }
        let s = self.proj.settings.clone();
        let size = ui.available_size();
        let (resp, painter) = ui.allocate_painter(size, Sense::click_and_drag());
        let rect = resp.rect;
        let dark = self.prefs.dark;
        painter.rect_filled(rect, 0.0, if dark { Color32::from_rgb(24, 26, 30) } else { Color32::from_rgb(240, 242, 246) });
        if !self.view2d {
            if resp.dragged_by(PointerButton::Primary) {
                let d = resp.drag_delta();
                self.pcam.yaw -= d.x as f64 * 0.008;
                self.pcam.pitch = (self.pcam.pitch + d.y as f64 * 0.008).clamp(-1.55, 1.55);
            }
            if resp.hovered() {
                let scroll = ui.input(|i| i.smooth_scroll_delta.y);
                self.pcam.dist = (self.pcam.dist * (-(scroll as f64) * 0.0015).exp()).clamp(20.0, 3000.0);
            }
        }
        let (job, owner, z0, h, _) = self.preview_job().unwrap();
        let to_mm = |x: i32, origin: f64| (x as f64 * s.scale_um_per_unit - origin) / 1000.0;
        let by_part = self.color_by_part;
        let col = |r: &amprint::Rec, k: usize, layer: usize| -> Color32 {
            if r.power == 0 {
                return JUMP;
            }
            if by_part {
                if let Some(o) = owner.and_then(|o| o.get(layer)).and_then(|l| l.get(k)) {
                    return PALETTE[*o as usize % PALETTE.len()];
                }
            }
            if r.typ == TYPE_HATCH { HATCH } else { CONTOUR }
        };
        let (sh, sc, sj) = (self.show_hatch, self.show_contour, self.show_jumps);
        let visible = |r: &amprint::Rec| {
            if r.power == 0 {
                sj
            } else if r.typ == TYPE_HATCH {
                sh
            } else if r.typ == TYPE_CONTOUR {
                sc
            } else {
                true
            }
        };
        let hi = self.layer_hi.min(job.layers.len().saturating_sub(1));
        if self.view2d {
            let radius = s.build_diameter / 2.0;
            let scale = (rect.width().min(rect.height()) as f64 * 0.47) / radius;
            let c = rect.center();
            let sp = |x: f64, y: f64| Pos2::new(c.x + (x * scale) as f32, c.y - (y * scale) as f32);
            painter.circle_stroke(c, (radius * scale) as f32, Stroke::new(1.5, Color32::GRAY));
            if s.keepout_enabled && s.keepout_diameter > 0.0 {
                painter.circle_stroke(sp(s.keepout_x, s.keepout_y), (s.keepout_diameter / 2.0 * scale) as f32, Stroke::new(1.5, Color32::from_rgb(235, 60, 60)));
            }
            let layer = &job.layers[hi];
            let end = self.play.min(layer.len());
            let mut segs = Vec::new();
            for k in 1..end {
                let (a, b) = (&layer[k - 1], &layer[k]);
                if visible(b) {
                    segs.push((sp(to_mm(a.x, s.origin_x_um), to_mm(a.y, s.origin_y_um)), sp(to_mm(b.x, s.origin_x_um), to_mm(b.y, s.origin_y_um)), col(b, k, hi)));
                }
            }
            painter.add(view3d::segments_mesh(&segs, 1.2));
            painter.text(
                rect.min + Vec2::new(10.0, 10.0),
                egui::Align2::LEFT_TOP,
                format!("Schicht {hi} · {:.2} mm · {} Punkte", z0 + hi as f64 * h, layer.len()),
                egui::FontId::proportional(14.0),
                Color32::GRAY,
            );
        } else {
            let view = self.pcam.view(rect);
            view3d::draw_volume(&painter, &view, s.build_diameter / 2.0, s.build_height, Color32::from_gray(90), Color32::from_rgba_unmultiplied(160, 190, 230, 50));
            view3d::draw_keepout(&painter, &view, &s);
            let lo = self.layer_lo.min(hi);
            let to_v3 = |r: &amprint::Rec, z: f64| v3(to_mm(r.x, s.origin_x_um), to_mm(r.y, s.origin_y_um), z);
            // Below the top layer only contours are drawn, always complete: thinning out segments
            // would leave random dashes. With too many, whole layers are skipped instead.
            let stack_stride = |job: &Job| {
                let total: usize = job.layers[lo..=hi].iter().map(|l| l.iter().filter(|r| r.typ != TYPE_HATCH && r.power > 0).count()).sum();
                (total / if self.gpu { 3_000_000 } else { 300_000 }).max(1)
            };
            let mut segs = Vec::new();
            let mut first_cpu = lo;
            if self.gpu {
                // The stack below the top layer lives on the GPU in world coordinates: turning the
                // view costs nothing, it is rebuilt only when layers, colours or the job change.
                use std::hash::{Hash, Hasher};
                let mut hs = std::collections::hash_map::DefaultHasher::new();
                (job.layers.as_ptr() as usize, job.layers.len(), self.preview_imported, lo, hi, sc, by_part, s.origin_x_um.to_bits(), s.origin_y_um.to_bits(), s.scale_um_per_unit.to_bits()).hash(&mut hs);
                let key = hs.finish();
                if self.stack_cache.borrow().as_ref().is_none_or(|c| c.0 != key) {
                    let stride = stack_stride(job);
                    let mut verts = Vec::new();
                    for li in (lo..hi).filter(|li| (hi - li) % stride == 0) {
                        let layer = &job.layers[li];
                        let z = z0 + li as f64 * h;
                        for k in 1..layer.len() {
                            let (a, b) = (&layer[k - 1], &layer[k]);
                            if !sc || b.typ != TYPE_CONTOUR || b.power == 0 {
                                continue;
                            }
                            let c = col(b, k, li);
                            verts.push(gpu3d::line_vert(to_v3(a, z), c));
                            verts.push(gpu3d::line_vert(to_v3(b, z), c));
                        }
                    }
                    *self.stack_cache.borrow_mut() = Some((key, Arc::new(verts)));
                }
                let mut scene = gpu3d::Scene::default();
                if let Some((key, verts)) = &*self.stack_cache.borrow() {
                    scene.lines(*key, verts.clone());
                }
                painter.add(scene.into_shape(&view, rect));
                first_cpu = hi;
            }
            let stride = if first_cpu == hi { 1 } else { stack_stride(job) };
            for li in first_cpu..=hi {
                let full = li == hi;
                if !full && (hi - li) % stride != 0 {
                    continue;
                }
                let layer = &job.layers[li];
                let z = z0 + li as f64 * h;
                let end = if full { self.play.min(layer.len()) } else { layer.len() };
                for k in 1..end {
                    let (a, b) = (&layer[k - 1], &layer[k]);
                    // below the top layer only contours, so the stack stays readable
                    if !visible(b) || (!full && (b.typ == TYPE_HATCH || b.power == 0)) {
                        continue;
                    }
                    if let (Some(pa), Some(pb)) = (view.project(to_v3(a, z)), view.project(to_v3(b, z))) {
                        segs.push((pa.0, pb.0, col(b, k, li)));
                    }
                }
            }
            painter.add(view3d::segments_mesh(&segs, 1.0));
        }
    }
}

const HATCH: Color32 = Color32::from_rgb(240, 160, 40);
const CONTOUR: Color32 = Color32::from_rgb(60, 170, 255);
const JUMP: Color32 = Color32::from_rgb(130, 130, 130);

/// Central's print program for the chosen profile: time and powder height incl. heat-up,
/// hot bed, top insulation and cooldown. `density` is a fraction, `job_mm` the part height.
fn print_estimate(s: &Settings, layers: usize, density: f64, job_mm: f64) -> profiles::Estimate {
    let prof = profiles::by_id(s.profile_id as u32).or_else(|| profiles::by_id(190101)).expect("default profile");
    let area = PI * (s.build_diameter * s.scale_xy / 2.0).powi(2);
    prof.program().estimate(layers, density, area, job_mm)
}

fn shot_view() -> String {
    std::env::var("S2_SHOT").unwrap_or_default()
}

fn lerp(a: Color32, b: Color32, t: f32) -> Color32 {
    let m = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t) as u8;
    Color32::from_rgb(m(a.r(), b.r()), m(a.g(), b.g()), m(a.b(), b.b()))
}

fn hms(s: f64) -> String {
    let s = s.max(0.0) as u64;
    format!("{} h {:02} min", s / 3600, (s % 3600) / 60)
}

/// Sum of the burn moves of a file, in file units.
fn burn_length_units(job: &Job) -> f64 {
    let mut total = 0.0;
    for l in &job.layers {
        for w in l.windows(2) {
            if w[1].power > 0 {
                total += (((w[1].x - w[0].x) as f64).powi(2) + ((w[1].y - w[0].y) as f64).powi(2)).sqrt();
            }
        }
    }
    total
}

pub fn demo_box(x: f64, y: f64, z: f64) -> Mesh {
    let p = |a: f64, b: f64, c: f64| v3(a * x, b * y, c * z);
    let q = |a: V3, b: V3, c: V3, d: V3| [[a, b, c], [a, c, d]];
    let (a, b, c, d) = (p(0., 0., 0.), p(1., 0., 0.), p(1., 1., 0.), p(0., 1., 0.));
    let (e, f, g, h) = (p(0., 0., 1.), p(1., 0., 1.), p(1., 1., 1.), p(0., 1., 1.));
    let faces = [q(a, d, c, b), q(e, f, g, h), q(a, b, f, e), q(c, d, h, g), q(b, c, g, f), q(d, a, e, h)];
    Mesh { tris: faces.iter().flatten().copied().collect() }
}

pub fn demo_cylinder(r: f64, h: f64) -> Mesh {
    let n = 48;
    let mut tris = Vec::new();
    let p = |i: usize, z: f64| {
        let a = i as f64 / n as f64 * 2.0 * PI;
        v3(r * a.cos(), r * a.sin(), z)
    };
    for i in 0..n {
        let (a0, a1, b0, b1) = (p(i, 0.0), p(i + 1, 0.0), p(i, h), p(i + 1, h));
        tris.push([a0, a1, b1]);
        tris.push([a0, b1, b0]);
        tris.push([v3(0.0, 0.0, 0.0), a1, a0]);
        tris.push([v3(0.0, 0.0, h), b0, b1]);
    }
    Mesh { tris }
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

fn group_icon(g: &str) -> &'static str {
    match g {
        "Bauraum" => "📦",
        "Qualität" => "🎯",
        "Schraffur" => "▤",
        "Abstände" => "↔",
        "Konturen" => "◯",
        "Sensorfleck" => "⛔",
        "Nesting" => "🧩",
        "Ausrichtung" => "🧭",
        "Export" => "💾",
        _ => "⏱",
    }
}

/// Two interlocking outlined diamonds (neutral mark, not the maker's logo).
fn logo(p: &egui::Painter, r: Rect, c: Color32) {
    let s = r.width() * 0.32;
    let d = |cx: f32, cy: f32| vec![Pos2::new(cx, cy - s), Pos2::new(cx + s, cy), Pos2::new(cx, cy + s), Pos2::new(cx - s, cy)];
    let st = Stroke::new((r.width() / 10.0).max(1.5), c);
    p.add(egui::Shape::closed_line(d(r.center().x, r.center().y - s * 0.45), st));
    p.add(egui::Shape::closed_line(d(r.center().x, r.center().y + s * 0.45), st));
}

/// Segmented switch: the active option is filled with the accent colour.
fn segment<T: PartialEq + Copy>(ui: &mut egui::Ui, cur: &mut T, opts: &[(T, &str)], w: f32) {
    let p = theme::palette(ui.visuals().dark_mode);
    egui::Frame::new().fill(p.bg).stroke(Stroke::new(1.0, p.border)).corner_radius(8).inner_margin(egui::Margin::same(2)).show(ui, |ui| {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            for (v, label) in opts {
                let on = *cur == *v;
                let b = egui::Button::new(egui::RichText::new(*label).color(if on { Color32::WHITE } else { p.muted }))
                    .fill(if on { theme::ACCENT } else { Color32::TRANSPARENT })
                    .corner_radius(6)
                    .min_size(Vec2::new(w, 26.0));
                if ui.add(b).clicked() {
                    *cur = *v;
                }
            }
        });
    });
}

fn tile(ui: &mut egui::Ui, icon: &str, title: &str, sub: &str, size: Vec2) -> egui::Response {
    let (r, resp) = ui.allocate_exact_size(size, Sense::click());
    let p = theme::palette(ui.visuals().dark_mode);
    let hover = resp.hovered();
    ui.painter().rect(r, 8.0, if hover { p.border } else { p.bg }, Stroke::new(1.0, if hover { theme::ACCENT } else { p.border }), egui::StrokeKind::Inside);
    ui.painter().text(r.center() - Vec2::new(0.0, 16.0), egui::Align2::CENTER_CENTER, icon, egui::FontId::proportional(28.0), theme::ACCENT);
    ui.painter().text(r.center() + Vec2::new(0.0, 16.0), egui::Align2::CENTER_CENTER, title, theme::bold(13.0), p.text);
    if !sub.is_empty() {
        ui.painter().text(r.center() + Vec2::new(0.0, 33.0), egui::Align2::CENTER_CENTER, sub, egui::FontId::proportional(11.0), p.muted);
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Small shaded picture of a part.
fn thumb(ui: &mut egui::Ui, mesh: &Mesh, m: &M3, size: f32, dark: bool) {
    let (r, _) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
    let p = theme::palette(dark);
    ui.painter().rect_filled(r, 6.0, p.bg);
    let stride = (mesh.tris.len() / 1500).max(1);
    let tris: Vec<[V3; 3]> = mesh.tris.iter().step_by(stride).map(|t| t.map(|q| m.apply(q))).collect();
    let (mut lo, mut hi) = (v3(f64::MAX, f64::MAX, f64::MAX), v3(f64::MIN, f64::MIN, f64::MIN));
    for t in &tris {
        for q in t {
            lo = lo.min(*q);
            hi = hi.max(*q);
        }
    }
    let radius = ((hi - lo).len() / 2.0).max(1e-3);
    let cam = Camera { target: (lo + hi) * 0.5, yaw: -0.8, pitch: 0.55, dist: radius * 3.0 };
    let view = cam.view(r.shrink(4.0));
    let mut batch = TriBatch::default();
    for t in &tris {
        batch.add(&view, t, Color32::from_rgb(205, 209, 215));
    }
    ui.painter_at(r).add(batch.into_shape());
}

fn gradient(p: &egui::Painter, r: Rect, top: Color32, bottom: Color32) {
    use egui::epaint::Vertex;
    let mut m = egui::Mesh::default();
    for (pos, c) in [(r.left_top(), top), (r.right_top(), top), (r.right_bottom(), bottom), (r.left_bottom(), bottom)] {
        m.vertices.push(Vertex { pos, uv: Pos2::ZERO, color: c });
    }
    m.add_triangle(0, 1, 2);
    m.add_triangle(0, 2, 3);
    p.add(egui::Shape::mesh(m));
}

fn inside_convex(pts: &[Pos2], q: Pos2) -> bool {
    let mut sign = 0.0f32;
    for i in 0..pts.len() {
        let (a, b) = (pts[i], pts[(i + 1) % pts.len()]);
        let c = (b.x - a.x) * (q.y - a.y) - (b.y - a.y) * (q.x - a.x);
        if c != 0.0 {
            if sign != 0.0 && c.signum() != sign {
                return false;
            }
            sign = c.signum();
        }
    }
    true
}

/// "28.11.2026" from a file's modification time (UTC).
fn file_date(path: &str) -> String {
    let Ok(t) = std::fs::metadata(path).and_then(|m| m.modified()) else { return String::new() };
    let days = t.duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() / 86_400).unwrap_or(0) as i64;
    // civil-from-days (H. Hinnant)
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + (m <= 2) as i64;
    format!("{d:02}.{m:02}.{y}")
}
