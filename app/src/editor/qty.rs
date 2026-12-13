//! Quantity window: fill the build volume with copies of a part.

use super::*;

impl Editor {
    pub(super) fn open_qty(&mut self) {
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

    pub(super) fn start_qty(&mut self, ctx: &egui::Context) {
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

    pub(super) fn apply_qty(&mut self, only_first: bool) {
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

    pub(super) fn qty_window(&mut self, ctx: &egui::Context) {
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
}
