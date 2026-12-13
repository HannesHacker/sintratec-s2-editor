//! Small helpers and widgets of the editor.

use super::*;

/// Central's print program for the chosen profile: time and powder height incl. heat-up,
/// hot bed, top insulation and cooldown. `density` is a fraction, `job_mm` the part height.
pub(super) fn print_estimate(s: &Settings, layers: usize, density: f64, job_mm: f64) -> profiles::Estimate {
    let prof = profiles::by_id(s.profile_id as u32).or_else(|| profiles::by_id(190101)).expect("default profile");
    let area = PI * (s.build_diameter * s.scale_xy / 2.0).powi(2);
    prof.program().estimate(layers, density, area, job_mm)
}

pub(super) fn shot_view() -> String {
    std::env::var("S2_SHOT").unwrap_or_default()
}

pub(super) fn lerp(a: Color32, b: Color32, t: f32) -> Color32 {
    let m = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t) as u8;
    Color32::from_rgb(m(a.r(), b.r()), m(a.g(), b.g()), m(a.b(), b.b()))
}

pub(super) fn hms(s: f64) -> String {
    let s = s.max(0.0) as u64;
    format!("{} h {:02} min", s / 3600, (s % 3600) / 60)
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

pub(super) fn group_icon(g: &str) -> &'static str {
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
pub(super) fn logo(p: &egui::Painter, r: Rect, c: Color32) {
    let s = r.width() * 0.32;
    let d = |cx: f32, cy: f32| vec![Pos2::new(cx, cy - s), Pos2::new(cx + s, cy), Pos2::new(cx, cy + s), Pos2::new(cx - s, cy)];
    let st = Stroke::new((r.width() / 10.0).max(1.5), c);
    p.add(egui::Shape::closed_line(d(r.center().x, r.center().y - s * 0.45), st));
    p.add(egui::Shape::closed_line(d(r.center().x, r.center().y + s * 0.45), st));
}

/// Segmented switch: the active option is filled with the accent colour.
pub(super) fn segment<T: PartialEq + Copy>(ui: &mut egui::Ui, cur: &mut T, opts: &[(T, &str)], w: f32) {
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

pub(super) fn tile(ui: &mut egui::Ui, icon: &str, title: &str, sub: &str, size: Vec2) -> egui::Response {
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
pub(super) fn thumb(ui: &mut egui::Ui, mesh: &Mesh, m: &M3, size: f32, dark: bool) {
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

pub(super) fn gradient(p: &egui::Painter, r: Rect, top: Color32, bottom: Color32) {
    use egui::epaint::Vertex;
    let mut m = egui::Mesh::default();
    for (pos, c) in [(r.left_top(), top), (r.right_top(), top), (r.right_bottom(), bottom), (r.left_bottom(), bottom)] {
        m.vertices.push(Vertex { pos, uv: Pos2::ZERO, color: c });
    }
    m.add_triangle(0, 1, 2);
    m.add_triangle(0, 2, 3);
    p.add(egui::Shape::mesh(m));
}

pub(super) fn inside_convex(pts: &[Pos2], q: Pos2) -> bool {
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
pub(super) fn file_date(path: &str) -> String {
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
