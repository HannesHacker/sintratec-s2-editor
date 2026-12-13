//! Small 3D math, triangle meshes and STL / 3MF loading for the print-job editor.

use std::io::Read;
use std::ops::{Add, Mul, Neg, Sub};
use std::path::Path;

#[derive(Clone, Copy, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct V3 {
    pub x: f64,
    pub y: f64,
    pub z: f64,
}

pub const fn v3(x: f64, y: f64, z: f64) -> V3 {
    V3 { x, y, z }
}

impl V3 {
    pub fn dot(self, o: V3) -> f64 {
        self.x * o.x + self.y * o.y + self.z * o.z
    }
    pub fn cross(self, o: V3) -> V3 {
        v3(self.y * o.z - self.z * o.y, self.z * o.x - self.x * o.z, self.x * o.y - self.y * o.x)
    }
    pub fn len(self) -> f64 {
        self.dot(self).sqrt()
    }
    pub fn norm(self) -> V3 {
        let l = self.len();
        if l > 1e-12 { self * (1.0 / l) } else { v3(0.0, 0.0, 1.0) }
    }
    pub fn min(self, o: V3) -> V3 {
        v3(self.x.min(o.x), self.y.min(o.y), self.z.min(o.z))
    }
    pub fn max(self, o: V3) -> V3 {
        v3(self.x.max(o.x), self.y.max(o.y), self.z.max(o.z))
    }
}

impl Add for V3 {
    type Output = V3;
    fn add(self, o: V3) -> V3 {
        v3(self.x + o.x, self.y + o.y, self.z + o.z)
    }
}
impl Sub for V3 {
    type Output = V3;
    fn sub(self, o: V3) -> V3 {
        v3(self.x - o.x, self.y - o.y, self.z - o.z)
    }
}
impl Mul<f64> for V3 {
    type Output = V3;
    fn mul(self, s: f64) -> V3 {
        v3(self.x * s, self.y * s, self.z * s)
    }
}
impl Neg for V3 {
    type Output = V3;
    fn neg(self) -> V3 {
        v3(-self.x, -self.y, -self.z)
    }
}

/// Row-major 3×3 rotation (or rotation × uniform scale) matrix.
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct M3(pub [[f64; 3]; 3]);

impl Default for M3 {
    fn default() -> Self {
        M3::IDENTITY
    }
}

impl M3 {
    pub const IDENTITY: M3 = M3([[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]]);

    pub fn apply(&self, v: V3) -> V3 {
        let m = &self.0;
        v3(
            m[0][0] * v.x + m[0][1] * v.y + m[0][2] * v.z,
            m[1][0] * v.x + m[1][1] * v.y + m[1][2] * v.z,
            m[2][0] * v.x + m[2][1] * v.y + m[2][2] * v.z,
        )
    }
    pub fn mul(&self, o: &M3) -> M3 {
        let mut r = [[0.0; 3]; 3];
        for (i, row) in r.iter_mut().enumerate() {
            for (j, cell) in row.iter_mut().enumerate() {
                *cell = (0..3).map(|k| self.0[i][k] * o.0[k][j]).sum();
            }
        }
        M3(r)
    }
    pub fn rot_z(a: f64) -> M3 {
        let (s, c) = a.sin_cos();
        M3([[c, -s, 0.0], [s, c, 0.0], [0.0, 0.0, 1.0]])
    }
    pub fn rot_x(a: f64) -> M3 {
        let (s, c) = a.sin_cos();
        M3([[1.0, 0.0, 0.0], [0.0, c, -s], [0.0, s, c]])
    }
    pub fn rot_y(a: f64) -> M3 {
        let (s, c) = a.sin_cos();
        M3([[c, 0.0, s], [0.0, 1.0, 0.0], [-s, 0.0, c]])
    }
    /// Rotation that turns unit vector `from` onto unit vector `to` (Rodrigues).
    pub fn align(from: V3, to: V3) -> M3 {
        let (a, b) = (from.norm(), to.norm());
        let c = a.dot(b);
        if c > 1.0 - 1e-12 {
            return M3::IDENTITY;
        }
        if c < -1.0 + 1e-12 {
            // 180°: any axis perpendicular to `a`.
            let p = if a.x.abs() < 0.9 { v3(1.0, 0.0, 0.0) } else { v3(0.0, 1.0, 0.0) };
            let k = a.cross(p).norm();
            return M3([
                [2.0 * k.x * k.x - 1.0, 2.0 * k.x * k.y, 2.0 * k.x * k.z],
                [2.0 * k.y * k.x, 2.0 * k.y * k.y - 1.0, 2.0 * k.y * k.z],
                [2.0 * k.z * k.x, 2.0 * k.z * k.y, 2.0 * k.z * k.z - 1.0],
            ]);
        }
        let v = a.cross(b);
        let k = 1.0 / (1.0 + c);
        M3([
            [v.x * v.x * k + c, v.x * v.y * k - v.z, v.x * v.z * k + v.y],
            [v.y * v.x * k + v.z, v.y * v.y * k + c, v.y * v.z * k - v.x],
            [v.z * v.x * k - v.y, v.z * v.y * k + v.x, v.z * v.z * k + c],
        ])
    }
}

pub type Tri = [V3; 3];

pub fn tri_normal(t: &Tri) -> V3 {
    (t[1] - t[0]).cross(t[2] - t[0])
}

#[derive(Clone, Debug, Default)]
pub struct Mesh {
    pub tris: Vec<Tri>,
}

impl Mesh {
    pub fn bounds(&self) -> (V3, V3) {
        let mut lo = v3(f64::MAX, f64::MAX, f64::MAX);
        let mut hi = v3(f64::MIN, f64::MIN, f64::MIN);
        for t in &self.tris {
            for p in t {
                lo = lo.min(*p);
                hi = hi.max(*p);
            }
        }
        if self.tris.is_empty() { (V3::default(), V3::default()) } else { (lo, hi) }
    }
    /// Enclosed volume (divergence theorem); absolute, so inverted files work too.
    pub fn volume(&self) -> f64 {
        self.tris.iter().map(|t| t[0].dot(t[1].cross(t[2]))).sum::<f64>().abs() / 6.0
    }
    /// Moves the mesh so its bounding box is centred on the origin.
    pub fn centered(mut self) -> Mesh {
        let (lo, hi) = self.bounds();
        let c = (lo + hi) * 0.5;
        for t in &mut self.tris {
            for p in t.iter_mut() {
                *p = *p - c;
            }
        }
        self
    }
    pub fn transformed(&self, m: &M3, offset: V3) -> Mesh {
        Mesh { tris: self.tris.iter().map(|t| [m.apply(t[0]) + offset, m.apply(t[1]) + offset, m.apply(t[2]) + offset]).collect() }
    }
}

/// Precomputed shape facts of a mesh, built once per loaded part: its distinct corner points
/// (for fast bounds), the edges with their two triangles (for the selection outline) and how
/// many edges are open or shared by more than two triangles (mesh not watertight).
#[derive(Clone, Debug, Default)]
pub struct Topo {
    pub verts: Vec<V3>,
    /// (triangle a, triangle b or u32::MAX for an open edge, end points)
    pub edges: Vec<(u32, u32, V3, V3)>,
    pub open_edges: usize,
}

impl Topo {
    pub fn new(mesh: &Mesh) -> Topo {
        use std::collections::HashMap;
        type Key = (i64, i64, i64);
        let key = |p: V3| ((p.x * 1e4).round() as i64, (p.y * 1e4).round() as i64, (p.z * 1e4).round() as i64);
        let mut ids: HashMap<Key, u32> = HashMap::with_capacity(mesh.tris.len() / 2 + 8);
        let mut verts = Vec::new();
        let mut edge_map: HashMap<(u32, u32), (u32, u32, u32)> = HashMap::with_capacity(mesh.tris.len() * 3 / 2 + 8);
        for (ti, t) in mesh.tris.iter().enumerate() {
            let v = t.map(|p| {
                *ids.entry(key(p)).or_insert_with(|| {
                    verts.push(p);
                    (verts.len() - 1) as u32
                })
            });
            if v[0] == v[1] || v[1] == v[2] || v[0] == v[2] {
                continue; // degenerate triangle
            }
            for k in 0..3 {
                let (a, b) = (v[k], v[(k + 1) % 3]);
                let e = edge_map.entry((a.min(b), a.max(b))).or_insert((ti as u32, u32::MAX, 0));
                if e.2 == 1 {
                    e.1 = ti as u32;
                }
                e.2 += 1;
            }
        }
        let mut edges = Vec::with_capacity(edge_map.len());
        let mut open_edges = 0;
        for ((a, b), (t0, t1, n)) in edge_map {
            if n != 2 {
                open_edges += 1;
            }
            if n <= 2 {
                edges.push((t0, if n == 2 { t1 } else { u32::MAX }, verts[a as usize], verts[b as usize]));
            }
        }
        Topo { verts, edges, open_edges }
    }

    /// Bounds of the corner points after `m`.
    pub fn bounds(&self, m: &M3) -> (V3, V3) {
        let mut lo = v3(f64::MAX, f64::MAX, f64::MAX);
        let mut hi = v3(f64::MIN, f64::MIN, f64::MIN);
        for p in &self.verts {
            let w = m.apply(*p);
            lo = lo.min(w);
            hi = hi.max(w);
        }
        if self.verts.is_empty() { (V3::default(), V3::default()) } else { (lo, hi) }
    }
}

/// Distance along the ray to the box, None when it misses.
pub fn ray_box(o: V3, d: V3, lo: V3, hi: V3) -> Option<f64> {
    let (mut t0, mut t1) = (0.0f64, f64::MAX);
    for (o, d, lo, hi) in [(o.x, d.x, lo.x, hi.x), (o.y, d.y, lo.y, hi.y), (o.z, d.z, lo.z, hi.z)] {
        if d.abs() < 1e-15 {
            if o < lo || o > hi {
                return None;
            }
            continue;
        }
        let (a, b) = ((lo - o) / d, (hi - o) / d);
        t0 = t0.max(a.min(b));
        t1 = t1.min(a.max(b));
        if t0 > t1 {
            return None;
        }
    }
    Some(t0)
}

pub fn load_mesh(path: &Path) -> Result<Mesh, String> {
    let ext = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    let mesh = match ext.as_str() {
        "stl" => load_stl(&std::fs::read(path).map_err(|e| e.to_string())?)?,
        "3mf" => load_3mf(path)?,
        _ => return Err(format!("Unbekanntes Dateiformat: {}", path.display())),
    };
    if mesh.tris.is_empty() {
        return Err(format!("Keine Dreiecke in {}", path.display()));
    }
    Ok(mesh)
}

pub fn load_stl(data: &[u8]) -> Result<Mesh, String> {
    if data.len() >= 84 {
        let n = u32::from_le_bytes([data[80], data[81], data[82], data[83]]) as usize;
        if 84 + n * 50 == data.len() {
            let f = |o: usize| f32::from_le_bytes([data[o], data[o + 1], data[o + 2], data[o + 3]]) as f64;
            let tris = (0..n)
                .map(|i| {
                    let b = 84 + i * 50 + 12;
                    let p = |k: usize| v3(f(b + k * 12), f(b + k * 12 + 4), f(b + k * 12 + 8));
                    [p(0), p(1), p(2)]
                })
                .collect();
            return Ok(Mesh { tris });
        }
    }
    // ASCII STL
    let text = String::from_utf8_lossy(data);
    let mut pts = Vec::new();
    for line in text.lines() {
        let mut it = line.split_whitespace();
        if it.next() == Some("vertex") {
            let c: Vec<f64> = it.filter_map(|s| s.parse().ok()).collect();
            if c.len() == 3 {
                pts.push(v3(c[0], c[1], c[2]));
            }
        }
    }
    if pts.is_empty() || pts.len() % 3 != 0 {
        return Err("STL-Datei konnte nicht gelesen werden".into());
    }
    Ok(Mesh { tris: pts.chunks(3).map(|c| [c[0], c[1], c[2]]).collect() })
}

/// 3MF: every <object><mesh> in 3D/3dmodel.model, placed by its <build><item transform>.
/// ponytail: <components> (objects made of other objects) are not followed.
pub fn load_3mf(path: &Path) -> Result<Mesh, String> {
    use quick_xml::events::Event;
    let file = std::fs::File::open(path).map_err(|e| e.to_string())?;
    let mut zip = zip::ZipArchive::new(file).map_err(|e| e.to_string())?;
    let name = (0..zip.len())
        .filter_map(|i| zip.by_index(i).ok().and_then(|f| f.name().ok().map(|n| n.into_owned())))
        .find(|n| n.to_lowercase().ends_with(".model"))
        .ok_or("3MF ohne Modell-Datei")?;
    let mut xml = String::new();
    zip.by_name(&name).map_err(|e| e.to_string())?.read_to_string(&mut xml).map_err(|e| e.to_string())?;

    let mut objects: Vec<(String, Mesh)> = Vec::new();
    let mut items: Vec<(String, Option<[f64; 12]>)> = Vec::new();
    let mut verts: Vec<V3> = Vec::new();
    let mut cur_id = String::new();
    let mut cur = Mesh::default();
    let mut reader = quick_xml::Reader::from_str(&xml);
    loop {
        let ev = reader.read_event().map_err(|e| e.to_string())?;
        let (e, is_end) = match &ev {
            Event::Start(e) | Event::Empty(e) => (Some(e.clone()), false),
            Event::End(e) => {
                if e.local_name().as_ref() == b"object" {
                    objects.push((std::mem::take(&mut cur_id), std::mem::take(&mut cur)));
                    verts.clear();
                }
                (None, true)
            }
            Event::Eof => break,
            _ => (None, false),
        };
        let Some(e) = e else {
            let _ = is_end;
            continue;
        };
        let attr = |k: &[u8]| {
            e.attributes()
                .flatten()
                .find(|a| a.key.local_name().as_ref() == k)
                .and_then(|a| a.unescape_value().ok().map(|v| v.into_owned()))
        };
        let num = |k: &[u8]| attr(k).and_then(|v| v.parse::<f64>().ok()).unwrap_or(0.0);
        match e.local_name().as_ref() {
            b"object" => cur_id = attr(b"id").unwrap_or_default(),
            b"vertex" => verts.push(v3(num(b"x"), num(b"y"), num(b"z"))),
            b"triangle" => {
                let idx = |k: &[u8]| attr(k).and_then(|v| v.parse::<usize>().ok());
                if let (Some(a), Some(b), Some(c)) = (idx(b"v1"), idx(b"v2"), idx(b"v3")) {
                    if a < verts.len() && b < verts.len() && c < verts.len() {
                        cur.tris.push([verts[a], verts[b], verts[c]]);
                    }
                }
            }
            b"item" => {
                let t = attr(b"transform").and_then(|s| {
                    let v: Vec<f64> = s.split_whitespace().filter_map(|x| x.parse().ok()).collect();
                    (v.len() == 12).then(|| {
                        let mut a = [0.0; 12];
                        a.copy_from_slice(&v);
                        a
                    })
                });
                items.push((attr(b"objectid").unwrap_or_default(), t));
            }
            _ => {}
        }
    }
    let mut out = Mesh::default();
    let place = |m: &Mesh, t: Option<[f64; 12]>, out: &mut Mesh| match t {
        None => out.tris.extend_from_slice(&m.tris),
        Some(a) => {
            // 3MF matrix: rows are m00 m01 m02 / m10 ... / translation, applied to row vectors.
            let f = |p: V3| {
                v3(
                    p.x * a[0] + p.y * a[3] + p.z * a[6] + a[9],
                    p.x * a[1] + p.y * a[4] + p.z * a[7] + a[10],
                    p.x * a[2] + p.y * a[5] + p.z * a[8] + a[11],
                )
            };
            out.tris.extend(m.tris.iter().map(|t| [f(t[0]), f(t[1]), f(t[2])]));
        }
    };
    if items.is_empty() {
        for (_, m) in &objects {
            place(m, None, &mut out);
        }
    } else {
        for (id, t) in items {
            if let Some((_, m)) = objects.iter().find(|(oid, _)| *oid == id) {
                place(m, t, &mut out);
            }
        }
    }
    Ok(out)
}

pub fn write_stl(mesh: &Mesh, path: &Path) -> std::io::Result<()> {
    let mut b = Vec::with_capacity(84 + mesh.tris.len() * 50);
    b.extend_from_slice(&[0u8; 80]);
    b.extend_from_slice(&(mesh.tris.len() as u32).to_le_bytes());
    for t in &mesh.tris {
        let n = tri_normal(t).norm();
        for v in [n, t[0], t[1], t[2]] {
            for c in [v.x, v.y, v.z] {
                b.extend_from_slice(&(c as f32).to_le_bytes());
            }
        }
        b.extend_from_slice(&[0, 0]);
    }
    std::fs::write(path, b)
}

/// Möller–Trumbore ray/triangle hit distance.
pub fn ray_tri(o: V3, d: V3, t: &Tri) -> Option<f64> {
    let e1 = t[1] - t[0];
    let e2 = t[2] - t[0];
    let p = d.cross(e2);
    let det = e1.dot(p);
    if det.abs() < 1e-12 {
        return None;
    }
    let inv = 1.0 / det;
    let s = o - t[0];
    let u = s.dot(p) * inv;
    if !(0.0..=1.0).contains(&u) {
        return None;
    }
    let q = s.cross(e1);
    let v = d.dot(q) * inv;
    if v < 0.0 || u + v > 1.0 {
        return None;
    }
    let dist = e2.dot(q) * inv;
    (dist > 1e-9).then_some(dist)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn topo_counts_open_edges() {
        let c = cube(10.0);
        let t = Topo::new(&c);
        assert_eq!(t.verts.len(), 8);
        assert_eq!(t.open_edges, 0);
        assert_eq!(t.edges.len(), 18);
        let open = Mesh { tris: c.tris[1..].to_vec() };
        assert_eq!(Topo::new(&open).open_edges, 3);
        let (lo, hi) = t.bounds(&M3::rot_z(0.3));
        let (lo2, hi2) = c.transformed(&M3::rot_z(0.3), V3::default()).bounds();
        assert!((lo - lo2).len() < 1e-9 && (hi - hi2).len() < 1e-9);
        assert!(ray_box(v3(5.0, 5.0, -20.0), v3(0.0, 0.0, 1.0), lo, hi).is_some());
        assert!(ray_box(v3(50.0, 5.0, -20.0), v3(0.0, 0.0, 1.0), lo, hi).is_none());
    }

    pub fn cube(s: f64) -> Mesh {
        let p = |x: f64, y: f64, z: f64| v3(x * s, y * s, z * s);
        let q = |a: V3, b: V3, c: V3, d: V3| [[a, b, c], [a, c, d]];
        let (a, b, c, d) = (p(0., 0., 0.), p(1., 0., 0.), p(1., 1., 0.), p(0., 1., 0.));
        let (e, f, g, h) = (p(0., 0., 1.), p(1., 0., 1.), p(1., 1., 1.), p(0., 1., 1.));
        let faces = [q(a, d, c, b), q(e, f, g, h), q(a, b, f, e), q(c, d, h, g), q(b, c, g, f), q(d, a, e, h)];
        Mesh { tris: faces.iter().flatten().copied().collect() }
    }

    #[test]
    fn cube_volume_and_align() {
        let m = cube(10.0);
        assert!((m.volume() - 1000.0).abs() < 1e-6);
        let r = M3::align(v3(1.0, 0.0, 0.0), v3(0.0, 0.0, -1.0));
        let p = r.apply(v3(1.0, 0.0, 0.0));
        assert!((p.z + 1.0).abs() < 1e-9);
        let r = M3::align(v3(0.0, 0.0, 1.0), v3(0.0, 0.0, -1.0));
        assert!((r.apply(v3(0.0, 0.0, 1.0)).z + 1.0).abs() < 1e-9);
    }
}

#[cfg(test)]
pub use tests::cube;
