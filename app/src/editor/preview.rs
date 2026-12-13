//! "Vorschau": layer preview of the sliced job or an opened .amprint file.

use super::*;

impl Editor {
    #[allow(clippy::type_complexity)]
    pub(super) fn preview_job(&self) -> Option<(&Job, Option<&Vec<Vec<u16>>>, f64, f64, f64)> {
        if self.preview_imported {
            let (l, _, burn) = self.imported.as_ref()?;
            let h = self.proj.settings.layer_thickness;
            Some((&l.job, None, h / 2.0, h, *burn))
        } else {
            let (r, _, _) = self.sliced.as_ref()?;
            Some((&r.job, Some(&r.owner), r.z0, r.layer_h, r.burn_mm))
        }
    }

    pub(super) fn preview_side(&mut self, ui: &mut egui::Ui) {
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

    pub(super) fn layer_slider(&mut self, ui: &mut egui::Ui) {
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

    pub(super) fn play_bar(&mut self, ui: &mut egui::Ui) {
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

    pub(super) fn preview_view(&mut self, ui: &mut egui::Ui) {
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

/// Sum of the burn moves of a file, in file units.
pub(super) fn burn_length_units(job: &Job) -> f64 {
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
