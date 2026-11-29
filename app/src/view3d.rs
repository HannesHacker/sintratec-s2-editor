//! A small software 3D view on egui's painter: orbit camera, flat-shaded triangles sorted back
//! to front, lines, and ray picking.

use crate::geom::{v3, V3};
use eframe::egui::{epaint::Vertex, Color32, Mesh as EMesh, Pos2, Rect, Shape, Stroke, TextureId};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Camera {
    pub target: V3,
    pub yaw: f64,
    pub pitch: f64,
    pub dist: f64,
}

impl Default for Camera {
    fn default() -> Self {
        Camera { target: v3(0.0, 0.0, 40.0), yaw: -0.8, pitch: 0.55, dist: 320.0 }
    }
}

pub struct View {
    pub eye: V3,
    pub fwd: V3,
    pub right: V3,
    pub up: V3,
    pub f: f64,
    pub center: Pos2,
}

impl Camera {
    pub fn preset(&mut self, name: &str) {
        let (yaw, pitch) = match name {
            "Oben" => (-std::f64::consts::FRAC_PI_2, 1.55),
            "Vorne" => (-std::f64::consts::FRAC_PI_2, 0.0),
            "Rechts" => (0.0, 0.0),
            _ => (-0.8, 0.55),
        };
        self.yaw = yaw;
        self.pitch = pitch;
    }
    pub fn view(&self, rect: Rect) -> View {
        let dir = v3(self.pitch.cos() * self.yaw.cos(), self.pitch.cos() * self.yaw.sin(), self.pitch.sin());
        let eye = self.target + dir * self.dist;
        let fwd = -dir;
        let right = fwd.cross(v3(0.0, 0.0, 1.0)).norm();
        let right = if right.len() < 0.5 { v3(1.0, 0.0, 0.0) } else { right };
        let up = right.cross(fwd);
        View { eye, fwd, right, up, f: rect.height().min(rect.width()) as f64 * 1.2, center: rect.center() }
    }
}

impl View {
    /// Screen position and depth, None behind the camera.
    pub fn project(&self, p: V3) -> Option<(Pos2, f64)> {
        let d = p - self.eye;
        let z = d.dot(self.fwd);
        if z < 1.0 {
            return None;
        }
        let x = d.dot(self.right) / z * self.f;
        let y = d.dot(self.up) / z * self.f;
        Some((Pos2::new(self.center.x + x as f32, self.center.y - y as f32), z))
    }
    pub fn ray(&self, p: Pos2) -> (V3, V3) {
        let x = (p.x - self.center.x) as f64 / self.f;
        let y = -(p.y - self.center.y) as f64 / self.f;
        (self.eye, (self.fwd + self.right * x + self.up * y).norm())
    }
    /// World-space movement on the XY plane for a screen drag, at the depth of `at`.
    pub fn drag_on_ground(&self, at: V3, dx: f32, dy: f32) -> V3 {
        let z = (at - self.eye).dot(self.fwd).max(1.0);
        let s = z / self.f;
        let r = v3(self.right.x, self.right.y, 0.0).norm();
        let f = v3(self.up.x, self.up.y, 0.0);
        let f = if f.len() < 1e-6 { v3(self.fwd.x, self.fwd.y, 0.0).norm() } else { f.norm() };
        r * (dx as f64 * s) - f * (dy as f64 * s)
    }
}

/// Collects shaded triangles for one frame and paints them back to front.
#[derive(Default)]
pub struct TriBatch {
    tris: Vec<(f64, [Pos2; 3], Color32)>,
}

impl TriBatch {
    pub fn add(&mut self, v: &View, t: &[V3; 3], base: Color32) {
        let (Some(a), Some(b), Some(c)) = (v.project(t[0]), v.project(t[1]), v.project(t[2])) else { return };
        let n = (t[1] - t[0]).cross(t[2] - t[0]).norm();
        let light = v3(-0.35, -0.5, 0.8).norm();
        let k = 0.35 + 0.65 * n.dot(light).abs() as f32;
        let col = Color32::from_rgba_unmultiplied(
            (base.r() as f32 * k) as u8,
            (base.g() as f32 * k) as u8,
            (base.b() as f32 * k) as u8,
            base.a(),
        );
        self.tris.push(((a.1 + b.1 + c.1) / 3.0, [a.0, b.0, c.0], col));
    }
    pub fn into_shape(mut self) -> Shape {
        self.tris.sort_by(|a, b| b.0.total_cmp(&a.0));
        let mut m = EMesh::with_texture(TextureId::default());
        for (_, p, c) in self.tris {
            let i = m.vertices.len() as u32;
            for q in p {
                m.vertices.push(Vertex { pos: q, uv: Pos2::ZERO, color: c });
            }
            m.add_triangle(i, i + 1, i + 2);
        }
        Shape::mesh(m)
    }
}

pub fn line3(painter: &eframe::egui::Painter, v: &View, a: V3, b: V3, stroke: Stroke) {
    if let (Some(p), Some(q)) = (v.project(a), v.project(b)) {
        painter.line_segment([p.0, q.0], stroke);
    }
}

/// Cylinder outline: floor grid, bottom/top circles and a few vertical lines.
pub fn draw_volume(painter: &eframe::egui::Painter, v: &View, r: f64, h: f64, grid: Color32, hull: Color32) {
    let n = 72;
    let circle = |z: f64, i: usize| {
        let a = i as f64 / n as f64 * std::f64::consts::TAU;
        v3(r * a.cos(), r * a.sin(), z)
    };
    for i in 0..n {
        line3(painter, v, circle(0.0, i), circle(0.0, i + 1), Stroke::new(1.5, grid));
        line3(painter, v, circle(h, i), circle(h, i + 1), Stroke::new(1.0, hull));
        if i % 9 == 0 {
            line3(painter, v, circle(0.0, i), circle(h, i), Stroke::new(1.0, hull));
        }
    }
    let step = 10.0;
    let mut x = -r + (r % step);
    while x <= r {
        let y = (r * r - x * x).max(0.0).sqrt();
        line3(painter, v, v3(x, -y, 0.0), v3(x, y, 0.0), Stroke::new(0.5, grid));
        line3(painter, v, v3(-y, x, 0.0), v3(y, x, 0.0), Stroke::new(0.5, grid));
        x += step;
    }
}

/// Thin quads for many 2D segments in one mesh (fast for tens of thousands of laser vectors).
pub fn segments_mesh(segs: &[(Pos2, Pos2, Color32)], width: f32) -> Shape {
    let mut m = EMesh::with_texture(TextureId::default());
    for (a, b, c) in segs {
        let d = *b - *a;
        let l = d.length();
        if l < 1e-6 {
            continue;
        }
        let n = eframe::egui::vec2(-d.y, d.x) / l * (width / 2.0);
        let i = m.vertices.len() as u32;
        for p in [*a + n, *b + n, *b - n, *a - n] {
            m.vertices.push(Vertex { pos: p, uv: Pos2::ZERO, color: *c });
        }
        m.add_triangle(i, i + 1, i + 2);
        m.add_triangle(i, i + 2, i + 3);
    }
    Shape::mesh(m)
}

/// The keep-out cylinder: red rings at both ends and side lines.
pub fn draw_keepout(painter: &eframe::egui::Painter, v: &View, s: &crate::settings::Settings) {
    if !s.keepout_enabled || s.keepout_diameter <= 0.0 {
        return;
    }
    let (r, n) = (s.keepout_diameter / 2.0, 48);
    let col = Color32::from_rgba_unmultiplied(235, 60, 60, 200);
    let p = |z: f64, i: usize| {
        let a = i as f64 / n as f64 * std::f64::consts::TAU;
        v3(s.keepout_x + r * a.cos(), s.keepout_y + r * a.sin(), z)
    };
    let (z0, z1) = (s.keepout_z_from, s.keepout_z_to.min(s.build_height));
    for i in 0..n {
        line3(painter, v, p(z0, i), p(z0, i + 1), Stroke::new(2.0, col));
        line3(painter, v, p(z1, i), p(z1, i + 1), Stroke::new(2.0, col));
        if i % 6 == 0 {
            line3(painter, v, p(z0, i), p(z1, i), Stroke::new(1.0, col));
        }
    }
}

/// Build-volume floor: soft disc, fine 5/10 mm grid, rim, subtle hull and a ruler along the front.
pub fn draw_floor(painter: &eframe::egui::Painter, v: &View, r: f64, h: f64, dark: bool) {
    let n = 96;
    let base = if dark { Color32::WHITE } else { Color32::BLACK };
    let a = |alpha: u8| Color32::from_rgba_unmultiplied(base.r(), base.g(), base.b(), alpha);
    let circle = |z: f64, i: usize| {
        let t = i as f64 / n as f64 * std::f64::consts::TAU;
        v3(r * t.cos(), r * t.sin(), z)
    };
    let disc: Vec<Pos2> = (0..n).filter_map(|i| v.project(circle(0.0, i)).map(|p| p.0)).collect();
    if disc.len() == n {
        painter.add(Shape::convex_polygon(disc, a(10), Stroke::NONE));
    }
    let mut x = -r + (r % 5.0);
    while x <= r {
        let y = (r * r - x * x).max(0.0).sqrt();
        let major = (x.round() as i64) % 10 == 0;
        let s = Stroke::new(if major { 0.8 } else { 0.5 }, a(if major { 38 } else { 16 }));
        line3(painter, v, v3(x, -y, 0.0), v3(x, y, 0.0), s);
        line3(painter, v, v3(-y, x, 0.0), v3(y, x, 0.0), s);
        x += 5.0;
    }
    for i in 0..n {
        line3(painter, v, circle(0.0, i), circle(0.0, i + 1), Stroke::new(1.5, a(110)));
        line3(painter, v, circle(h, i), circle(h, i + 1), Stroke::new(1.0, a(28)));
        if i % 12 == 0 {
            line3(painter, v, circle(0.0, i), circle(h, i), Stroke::new(1.0, a(18)));
        }
    }
    // ruler in front of the volume, ticks every 10 mm, labels every 20 mm
    let y = -r - 6.0;
    line3(painter, v, v3(-r, y, 0.0), v3(r, y, 0.0), Stroke::new(1.0, a(90)));
    let mut x = -r + (r % 10.0);
    while x <= r + 1e-9 {
        line3(painter, v, v3(x, y, 0.0), v3(x, y - 2.0, 0.0), Stroke::new(1.0, a(90)));
        if (x.round() as i64) % 20 == 0 {
            if let Some((p, _)) = v.project(v3(x, y - 5.0, 0.0)) {
                painter.text(p, eframe::egui::Align2::CENTER_CENTER, format!("{}", x.round() as i64), eframe::egui::FontId::proportional(10.0), a(140));
            }
        }
        x += 10.0;
    }
    if let Some((p, _)) = v.project(v3(r + 10.0, y, 0.0)) {
        painter.text(p, eframe::egui::Align2::LEFT_CENTER, "mm", eframe::egui::FontId::proportional(10.0), a(140));
    }
}

/// Solid keep-out column as triangles (shaded and depth-sorted with the parts).
pub fn keepout_tris(s: &crate::settings::Settings) -> Vec<[V3; 3]> {
    let (r, n) = (s.keepout_diameter / 2.0, 32);
    let (z0, z1) = (s.keepout_z_from, s.keepout_z_to.min(s.build_height));
    let c = |z: f64| v3(s.keepout_x, s.keepout_y, z);
    let p = |i: usize, z: f64| {
        let t = i as f64 / n as f64 * std::f64::consts::TAU;
        v3(s.keepout_x + r * t.cos(), s.keepout_y + r * t.sin(), z)
    };
    let mut out = Vec::new();
    for i in 0..n {
        out.push([p(i, z0), p(i + 1, z0), p(i + 1, z1)]);
        out.push([p(i, z0), p(i + 1, z1), p(i, z1)]);
        out.push([c(z1), p(i, z1), p(i + 1, z1)]);
        out.push([c(z0), p(i + 1, z0), p(i, z0)]);
    }
    out
}

/// Silhouette outline of a placed part (edges between a front- and a back-facing triangle).
pub fn outline(painter: &eframe::egui::Painter, v: &View, mesh: &crate::geom::Mesh, m: &crate::geom::M3, pos: V3, color: Color32) {
    use std::collections::HashMap;
    if mesh.tris.len() > 60_000 {
        return;
    }
    let key = |p: V3| ((p.x * 1e4).round() as i64, (p.y * 1e4).round() as i64, (p.z * 1e4).round() as i64);
    type Key = (i64, i64, i64);
    let mut edges: HashMap<(Key, Key), (u8, u8, V3, V3)> = HashMap::new();
    for t in &mesh.tris {
        let w = t.map(|q| m.apply(q) + pos);
        let nrm = (w[1] - w[0]).cross(w[2] - w[0]);
        let centre = (w[0] + w[1] + w[2]) * (1.0 / 3.0);
        let front = nrm.dot(v.eye - centre) > 0.0;
        for k in 0..3 {
            let (a, b) = (w[k], w[(k + 1) % 3]);
            let (ka, kb) = (key(a), key(b));
            let e = if ka < kb { (ka, kb) } else { (kb, ka) };
            let entry = edges.entry(e).or_insert((0, 0, a, b));
            if front {
                entry.0 += 1
            } else {
                entry.1 += 1
            }
        }
    }
    for (_, (f, b, a, c)) in edges {
        if (f > 0 && b > 0) || f + b == 1 {
            line3(painter, v, a, c, Stroke::new(2.0, color));
        }
    }
}
