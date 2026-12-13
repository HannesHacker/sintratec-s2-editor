//! Cross-platform rebuild of the Central 2 launcher: a small splash window that installs,
//! updates and starts Central 2 (see MECHANICS.md).

// Release builds on Windows are GUI programs: no console window opens next to them.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod amprint;
#[cfg(test)]
mod compare;
mod editor;
mod geom;
mod gpu3d;
mod lan;
mod launcher;
mod nest;
mod orient;
mod profiles;
mod project;
mod settings;
mod slice;
mod theme;
mod update;
mod view3d;

use eframe::egui::{self, Color32, FontId, Pos2, Stroke, Vec2};
use launcher::{Shared, SharedRef, State};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const WIDTH: f32 = 300.0;
const HEIGHT: f32 = 210.0;
const BACKGROUND: Color32 = Color32::from_rgb(0x27, 0x27, 0x31);
const TICK: Duration = Duration::from_millis(100);
const SCREENSHOT_FRAME: u64 = 120;

struct LauncherApp {
    shared: SharedRef,
    started: Instant,
    ticks: u64,
    /// Ticks run 0..4; the dots move only on 0, so every 500 ms.
    timeline_counter: u32,
    /// 1..3 dots.
    points: u32,
    main_text: String,
    secondary_text: String,
    hidden: bool,
    screenshot: Option<PathBuf>,
    shot_saved: Arc<AtomicBool>,
    frame: u64,
}

impl LauncherApp {
    /// One 100 ms animation step (Launcher.lambda$start$2).
    fn tick(&mut self) {
        let (state, entry) = {
            let s = self.shared.lock().unwrap();
            (s.state, s.entry.clone())
        };
        self.secondary_text = if state == State::Extracting { entry } else { String::new() };
        if self.timeline_counter == 0 {
            self.points = self.points % 3 + 1;
            let dots = match self.points {
                1 => " .  ",
                2 => " .. ",
                _ => " ...",
            };
            self.main_text = format!("{}{}", state.word(), dots);
        }
        self.timeline_counter = (self.timeline_counter + 1) % 5;
    }
}

impl eframe::App for LauncherApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        let due = (self.started.elapsed().as_millis() / TICK.as_millis()) as u64;
        while self.ticks < due {
            self.ticks += 1;
            self.tick();
        }

        let (hide, error) = {
            let s = self.shared.lock().unwrap();
            (s.hide, s.error.clone())
        };
        if hide && !self.hidden {
            self.hidden = true;
            ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
        }
        if let Some(e) = &error {
            self.main_text = "error".into();
            self.secondary_text = e.clone();
        }

        egui::CentralPanel::default()
            .frame(egui::Frame::NONE.fill(BACKGROUND))
            .show(ui, |ui| {
                // Drag the borderless window from anywhere.
                let bg = ui.interact(ui.max_rect(), egui::Id::unique("drag-window"), egui::Sense::drag());
                if bg.drag_started() {
                    ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
                }
                ui.vertical_centered(|ui| {
                    ui.add_space(20.0);
                    let (rect, _) = ui.allocate_exact_size(Vec2::splat(120.0), egui::Sense::hover());
                    draw_mark(ui.painter(), rect.center(), 60.0);
                    ui.add_space(15.0);
                    let font = FontId::monospace(16.0);
                    ui.label(egui::RichText::new(&self.main_text).font(font.clone()).color(Color32::WHITE));
                    ui.add_space(5.0);
                    ui.horizontal(|ui| {
                        ui.add_space(10.0);
                        ui.add(
                            egui::Label::new(egui::RichText::new(&self.secondary_text).font(font).color(Color32::WHITE))
                                .truncate(),
                        );
                    });
                });
            });

        self.frame += 1;
        if let Some(path) = &self.screenshot {
            if self.frame == SCREENSHOT_FRAME {
                let (path, saved) = (path.clone(), self.shot_saved.clone());
                ctx.request_screenshot(move |img| {
                    let [w, h] = img.size;
                    let bytes: Vec<u8> = img.pixels.iter().flat_map(|c| c.to_array()).collect();
                    if let Some(buf) = image::RgbaImage::from_raw(w as u32, h as u32, bytes) {
                        if let Err(e) = buf.save(&path) {
                            eprintln!("could not save screenshot: {e}");
                        }
                    }
                    saved.store(true, Ordering::SeqCst);
                });
            }
            if self.shot_saved.load(Ordering::SeqCst) {
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
            ctx.request_repaint();
        } else {
            ctx.request_repaint_after(TICK);
        }
    }
}

/// The person asked for the logo turned upside down.
const LOGO_ROTATION_DEG: f32 = 180.0;

/// Neutral placeholder mark (a large and a small interlocking outlined diamond) instead of the
/// original logo, turned by LOGO_ROTATION_DEG around its centre.
fn draw_mark(painter: &egui::Painter, c: Pos2, r: f32) {
    let stroke = Stroke::new(5.0, Color32::WHITE);
    let rot = egui::emath::Rot2::from_angle(LOGO_ROTATION_DEG.to_radians());
    let diamond = |dy: f32, s: f32| {
        [Vec2::new(0.0, dy - s), Vec2::new(s, dy), Vec2::new(0.0, dy + s), Vec2::new(-s, dy)]
            .into_iter()
            .map(|v| c + rot * v)
            .collect::<Vec<_>>()
    };
    painter.add(egui::Shape::closed_line(diamond(-r * 0.22, r * 0.66), stroke));
    painter.add(egui::Shape::closed_line(diamond(r * 0.42, r * 0.46), stroke));
}

fn main() -> eframe::Result {
    // `--screenshot <file>` is ours; every other argument goes on to Central 2.
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let screenshot = args.iter().position(|a| a == "--screenshot").map(|i| {
        let path = args.get(i + 1).cloned().unwrap_or_else(|| "screenshot.png".into());
        args.drain(i..(i + 2).min(args.len()));
        PathBuf::from(path)
    });

    // The print-job editor: `--editor`, or a copy of this program whose name contains "editor".
    let exe_is_editor = std::env::current_exe()
        .ok()
        .and_then(|p| p.file_stem().map(|s| s.to_string_lossy().to_lowercase().contains("editor")))
        .unwrap_or(false);
    if let Some(i) = args.iter().position(|a| a == "--editor") {
        args.remove(i);
        return run_editor(screenshot, args);
    }
    if exe_is_editor {
        return run_editor(screenshot, args);
    }

    let paths = launcher::Paths::new();
    let shared: SharedRef = Arc::new(Mutex::new(Shared {
        // The check picture shows what the launcher would do first, without doing it.
        state: if screenshot.is_some() { launcher::planned_state(&paths) } else { State::Launching },
        entry: if screenshot.is_some() { "app/Sintratec_Central2.jar".into() } else { String::new() },
        hide: false,
        error: None,
    }));

    if screenshot.is_none() {
        let shared = shared.clone();
        std::thread::spawn(move || {
            if let Err(e) = launcher::update_and_launch(&args, &shared) {
                eprintln!("IOException in Update And Launch Procedure:{e}");
                shared.lock().unwrap().error = Some(e.to_string());
                // Not in the original (it closes silently): leave the message up for a moment.
                std::thread::sleep(Duration::from_secs(8));
            }
            std::process::exit(0);
        });
    }

    let mut viewport = egui::ViewportBuilder::default()
        .with_title("Central Launcher")
        .with_inner_size([WIDTH, HEIGHT])
        .with_resizable(false)
        .with_decorations(false);
    let mut options = eframe::NativeOptions { centered: true, ..Default::default() };
    if screenshot.is_some() {
        viewport = viewport.with_active(false);
        #[cfg(windows)]
        {
            viewport = viewport.with_window_level(egui::WindowLevel::AlwaysOnBottom);
        }
        #[cfg(target_os = "macos")]
        {
            options.event_loop_builder = Some(Box::new(|builder| {
                use winit::platform::macos::EventLoopBuilderExtMacOS;
                builder.with_activate_ignoring_other_apps(false);
            }));
        }
    }
    options.viewport = viewport;

    eframe::run_native(
        "central2-launcher",
        options,
        Box::new(move |_cc| {
            Ok(Box::new(LauncherApp {
                shared,
                started: Instant::now(),
                ticks: 0,
                timeline_counter: 0,
                points: 0,
                main_text: String::new(),
                secondary_text: String::new(),
                hidden: false,
                screenshot,
                shot_saved: Arc::new(AtomicBool::new(false)),
                frame: 0,
            }))
        }),
    )
}

struct EditorApp(editor::Editor);

impl eframe::App for EditorApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.0.ui(ui);
    }
}

/// The print-job editor window (see editor.rs). Files given on the command line are not opened
/// yet; drag them into the window.
fn run_editor(screenshot: Option<PathBuf>, _files: Vec<String>) -> eframe::Result {
    let mut viewport = egui::ViewportBuilder::default()
        .with_title("S2 Druckjob-Editor")
        .with_inner_size([1400.0, 900.0])
        .with_min_inner_size([900.0, 600.0])
        .with_drag_and_drop(true);
    #[allow(unused_mut)]
    let mut options = eframe::NativeOptions::default();
    if screenshot.is_some() {
        viewport = viewport.with_active(false);
        #[cfg(windows)]
        {
            viewport = viewport.with_window_level(egui::WindowLevel::AlwaysOnBottom);
        }
        #[cfg(target_os = "macos")]
        {
            options.event_loop_builder = Some(Box::new(|builder| {
                use winit::platform::macos::EventLoopBuilderExtMacOS;
                builder.with_activate_ignoring_other_apps(false);
            }));
        }
    }
    options.viewport = viewport;
    // Depth buffer for the GPU 3D view (gpu3d.rs); without wgpu the software view is used.
    options.depth_buffer = gpu3d::DEPTH_BITS;
    let msaa = options.multisampling as u32;
    eframe::run_native(
        "s2-job-editor",
        options,
        Box::new(move |cc| {
            let gpu = cc.wgpu_render_state.as_ref().is_some_and(|rs| gpu3d::init(rs, msaa)) && std::env::var_os("S2_NO_GPU").is_none();
            Ok(Box::new(EditorApp(editor::Editor::new(screenshot).with_gpu(gpu))))
        }),
    )
}
