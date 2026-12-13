//! Start page and the left panel: settings and the object list.

use super::*;

impl Editor {
    pub(super) fn start_page(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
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

    pub(super) fn left_panel(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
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

    pub(super) fn settings_ui(&mut self, ui: &mut egui::Ui) {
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

    pub(super) fn object_list(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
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
}
