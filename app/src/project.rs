//! The editor's project: part shapes, their placed copies, settings; saved as a .s2job file
//! (a ZIP with project.json and one binary STL per shape).

use crate::geom::{Mesh, Topo, M3, V3};
use std::cell::RefCell;
use std::collections::HashMap;
use crate::orient::Orientation;
use crate::settings::Settings;
use serde::{Deserialize, Serialize};
use std::io::{Read, Write};
use std::path::Path;
use std::sync::Arc;

#[derive(Clone)]
pub struct PartDef {
    pub name: String,
    pub mesh: Arc<Mesh>,
    /// Corner points, edges and open-edge count, built once when the part is loaded.
    pub topo: Arc<Topo>,
    pub volume: f64,
    pub orients: Vec<Orientation>,
    pub orient_idx: usize,
}

/// One copy of a part in the build volume: world = rot · scale · local + pos.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Inst {
    pub def: usize,
    pub rot: M3,
    pub scale: f64,
    pub pos: V3,
    pub locked: bool,
    pub visible: bool,
    pub job: u8,
}

impl Inst {
    pub fn matrix(&self) -> M3 {
        let mut m = self.rot;
        for row in &mut m.0 {
            for v in row.iter_mut() {
                *v *= self.scale;
            }
        }
        m
    }
}

#[derive(Default)]
pub struct Project {
    pub defs: Vec<PartDef>,
    pub insts: Vec<Inst>,
    pub settings: Settings,
    pub path: Option<String>,
    /// World bounds per copy without its position, reused while shape and rotation stay the same
    /// (the info box and dragging ask for them every frame).
    pub bounds_cache: RefCell<HashMap<usize, (usize, M3, V3, V3)>>,
}

impl Project {
    pub fn world_mesh(&self, i: usize) -> Mesh {
        let inst = &self.insts[i];
        self.defs[inst.def].mesh.transformed(&inst.matrix(), inst.pos)
    }
    pub fn world_bounds(&self, i: usize) -> (V3, V3) {
        let inst = &self.insts[i];
        let m = inst.matrix();
        let mut cache = self.bounds_cache.borrow_mut();
        if let Some(&(def, cm, lo, hi)) = cache.get(&i) {
            if def == inst.def && cm == m {
                return (lo + inst.pos, hi + inst.pos);
            }
        }
        let (lo, hi) = self.defs[inst.def].topo.bounds(&m);
        if cache.len() > 4096 {
            cache.clear();
        }
        cache.insert(i, (inst.def, m, lo, hi));
        (lo + inst.pos, hi + inst.pos)
    }
    pub fn add_part(&mut self, name: String, mesh: Mesh, count: usize) {
        let mesh = mesh.centered();
        let volume = mesh.volume();
        let (lo, _) = mesh.bounds();
        let topo = Arc::new(Topo::new(&mesh));
        self.defs.push(PartDef { name, mesh: Arc::new(mesh), topo, volume, orients: vec![], orient_idx: 0 });
        let def = self.defs.len() - 1;
        for k in 0..count.max(1) {
            let off = k as f64 * 5.0;
            self.insts.push(Inst {
                def,
                rot: M3::IDENTITY,
                scale: 1.0,
                pos: V3 { x: off, y: off, z: self.settings.floor_gap - lo.z },
                locked: false,
                visible: true,
                job: 1,
            });
        }
    }
}

#[derive(Serialize, Deserialize)]
struct DefFile {
    name: String,
    mesh: String,
    orients: Vec<Orientation>,
    orient_idx: usize,
}

#[derive(Serialize, Deserialize)]
struct ProjectFile {
    format: String,
    settings: Settings,
    defs: Vec<DefFile>,
    insts: Vec<Inst>,
}

pub fn save(p: &Project, path: &Path) -> Result<(), String> {
    use zip::write::SimpleFileOptions;
    let opts = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    let f = std::fs::File::create(path).map_err(|e| e.to_string())?;
    let mut z = zip::ZipWriter::new(f);
    let pf = ProjectFile {
        format: "s2job/1".into(),
        settings: p.settings.clone(),
        defs: p
            .defs
            .iter()
            .enumerate()
            .map(|(i, d)| DefFile { name: d.name.clone(), mesh: format!("meshes/{i}.stl"), orients: d.orients.clone(), orient_idx: d.orient_idx })
            .collect(),
        insts: p.insts.clone(),
    };
    z.start_file("project.json", opts).map_err(|e| e.to_string())?;
    z.write_all(serde_json::to_string_pretty(&pf).map_err(|e| e.to_string())?.as_bytes()).map_err(|e| e.to_string())?;
    for (i, d) in p.defs.iter().enumerate() {
        z.start_file(format!("meshes/{i}.stl"), opts).map_err(|e| e.to_string())?;
        let tmp = std::env::temp_dir().join(format!("s2job-{}-{i}.stl", std::process::id()));
        crate::geom::write_stl(&d.mesh, &tmp).map_err(|e| e.to_string())?;
        let bytes = std::fs::read(&tmp).map_err(|e| e.to_string())?;
        let _ = std::fs::remove_file(&tmp);
        z.write_all(&bytes).map_err(|e| e.to_string())?;
    }
    z.finish().map_err(|e| e.to_string())?;
    Ok(())
}

pub fn load(path: &Path) -> Result<Project, String> {
    let f = std::fs::File::open(path).map_err(|e| e.to_string())?;
    let mut z = zip::ZipArchive::new(f).map_err(|e| e.to_string())?;
    let mut json = String::new();
    z.by_name("project.json").map_err(|e| e.to_string())?.read_to_string(&mut json).map_err(|e| e.to_string())?;
    let pf: ProjectFile = serde_json::from_str(&json).map_err(|e| e.to_string())?;
    let mut defs = Vec::new();
    for d in pf.defs {
        let mut b = Vec::new();
        z.by_name(&d.mesh).map_err(|e| e.to_string())?.read_to_end(&mut b).map_err(|e| e.to_string())?;
        let mesh = crate::geom::load_stl(&b)?;
        let volume = mesh.volume();
        let topo = Arc::new(Topo::new(&mesh));
        defs.push(PartDef { name: d.name, mesh: Arc::new(mesh), topo, volume, orients: d.orients, orient_idx: d.orient_idx });
    }
    let insts = pf.insts.into_iter().filter(|i| i.def < defs.len()).collect();
    Ok(Project { defs, insts, settings: pf.settings, path: Some(path.to_string_lossy().into_owned()), ..Default::default() })
}
