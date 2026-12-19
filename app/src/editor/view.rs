//! The 3D view of "Vorbereiten": drawing, toolbar, picking, dragging, gizmo, view cube and info box.

use super::*;

impl Editor {
    pub(super) fn toolbar(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, rect: Rect) {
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
                            self.start_nest(ctx, false);
                        }
                        if ui.add_enabled_ui(idle, |ui| theme::icon_button(ui, "🔁", false, "Weiter verbessern – vom aktuellen Stand aus weitersuchen (Umschalt+A)")).inner.clicked() {
                            self.start_nest(ctx, true);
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

    pub(super) fn prepare_view(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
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

    pub(super) fn transform_fields(&mut self, ui: &mut egui::Ui, rect: Rect) {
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

    pub(super) fn pick(&self, view: &view3d::View, p: Pos2, selected_only: bool) -> Option<(usize, usize, f64)> {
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

    pub(super) fn view_input(&mut self, resp: &egui::Response, view: &view3d::View, ctx: &egui::Context) {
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

    pub(super) fn lay_flat(&mut self, i: usize, t: usize) {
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

    pub(super) fn draw_gizmo(&self, painter: &egui::Painter, view: &view3d::View) {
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

    pub(super) fn view_cube(&mut self, ui: &mut egui::Ui, rect: Rect) {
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
    pub(super) fn metrics(&self) -> (usize, f64, usize, f64, f64, f64, f64, f64) {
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

    pub(super) fn info_box(&self, ui: &mut egui::Ui, rect: Rect) {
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
                    ui.label(egui::RichText::new("Druckzeit").color(p.muted)).on_hover_text("Maschine belegt: Aufheizen, Heißbett, Teile-Schichten und Isolierschichten oben. Berechnet wie in Central, abgeglichen mit dem ersten Testdruck (Aufheizen ca. 1 h 15).");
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
}
