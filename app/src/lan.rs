//! Printer on the network, as Central 2 talks to it (read from its code, untested with a real
//! printer): mDNS "_http._tcp.local." services named "Sintratec_Remote_Machine…", REST on port
//! 35997, camera picture on port 4570.

use serde_json::Value;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

pub const REST_PORT: u16 = 35997;
pub const CAMERA_PORT: u16 = 4570;

fn agent(timeout_s: u64) -> ureq::Agent {
    ureq::Agent::config_builder().timeout_global(Some(Duration::from_secs(timeout_s))).http_status_as_error(true).build().into()
}

pub fn url(ip: &str, path: &str) -> String {
    format!("http://{}:{REST_PORT}/{}", ip.trim(), path.trim_start_matches('/'))
}

pub fn get_json(ip: &str, path: &str) -> Result<Value, String> {
    let text = agent(5).get(url(ip, path)).call().map_err(|e| e.to_string())?.body_mut().read_to_string().map_err(|e| e.to_string())?;
    serde_json::from_str(&text).or(Ok(Value::String(text)))
}

pub fn post(ip: &str, path: &str, body: &[u8], content_type: &str, timeout_s: u64) -> Result<String, String> {
    agent(timeout_s)
        .post(url(ip, path))
        .header("Content-Type", content_type)
        .send(body)
        .map_err(|e| e.to_string())?
        .body_mut()
        .read_to_string()
        .map_err(|e| e.to_string())
}

/// Percent-encodes a file name for the query string.
pub fn enc(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => (b as char).to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect()
}

/// Looks for printers for `secs` seconds; returns (name, IPv4).
pub fn discover(secs: u64) -> Result<Vec<(String, String)>, String> {
    let d = mdns_sd::ServiceDaemon::new().map_err(|e| e.to_string())?;
    let rx = d.browse("_http._tcp.local.").map_err(|e| e.to_string())?;
    let end = Instant::now() + Duration::from_secs(secs);
    let mut out: Vec<(String, String)> = Vec::new();
    while let Some(left) = end.checked_duration_since(Instant::now()) {
        let Ok(ev) = rx.recv_timeout(left) else { break };
        if let mdns_sd::ServiceEvent::ServiceResolved(s) = ev {
            if !s.fullname.contains("Sintratec_Remote_Machine") {
                continue;
            }
            for ip in s.get_addresses_v4() {
                let e = (s.fullname.trim_end_matches("._http._tcp.local.").to_string(), ip.to_string());
                if !out.contains(&e) {
                    out.push(e);
                }
            }
        }
    }
    let _ = d.shutdown();
    Ok(out)
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct JobMeta {
    pub name: String,
    pub layers: String,
    pub material: String,
}

pub fn parse_jobs(v: &Value) -> Vec<JobMeta> {
    let s = |x: &Value| match x {
        Value::String(t) => t.clone(),
        Value::Null => String::new(),
        o => o.to_string(),
    };
    v.as_array()
        .map(|a| {
            a.iter()
                .map(|j| {
                    let mut name = s(&j["jobName"]);
                    if name.is_empty() {
                        name = s(&j["absolutePath"]).rsplit(['/', '\\']).next().unwrap_or_default().to_string();
                    }
                    JobMeta { name, layers: s(&j["numberOfLayers"]), material: s(&j["materialConfigID"]) }
                })
                .collect()
        })
        .unwrap_or_default()
}

fn hms(v: &Value) -> String {
    match v.as_f64() {
        Some(s) => {
            let s = s as u64;
            format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
        }
        None => "–".into(),
    }
}

#[derive(Default)]
pub struct Snapshot {
    pub meta: Option<Value>,
    pub mcu: Option<Value>,
    pub status: Option<Value>,
    pub jobs: Vec<JobMeta>,
    pub free_bytes: Option<f64>,
    pub camera: Option<egui::ColorImage>,
    pub active: Option<bool>,
    pub error: Option<String>,
}

/// Everything about one machine, refreshed in the background. `printer` = false for the
/// cleaning station (no print agent, no job storage).
pub fn snapshot(ip: &str, printer: bool) -> Snapshot {
    let mut s = Snapshot::default();
    let what = if printer { "Drucker" } else { "Reinigungsstation" };
    match get_json(ip, "common/machinemeta") {
        Ok(v) => s.meta = Some(v),
        Err(e) => {
            s.error = Some(format!("{what} {ip} nicht erreichbar: {e}"));
            return s;
        }
    }
    s.mcu = get_json(ip, "common/mcu/status").ok();
    s.active = get_json(ip, "common/active").ok().and_then(|v| v.as_bool().or_else(|| v.as_str().map(|t| t.trim() == "true")));
    if printer {
        s.status = get_json(ip, "lss/printagent/status").ok();
        s.jobs = get_json(ip, "common/printjobstorage/listmetas").map(|v| parse_jobs(&v)).unwrap_or_default();
        s.free_bytes = get_json(ip, "common/printjobstorage/freespace").ok().and_then(|v| v.as_f64().or_else(|| v.as_str().and_then(|t| t.trim().parse().ok())));
    }
    let cam = format!("http://{}:{CAMERA_PORT}/image_sinks/sinks/images/get_image", ip.trim());
    if let Ok(mut r) = agent(3).get(&cam).call() {
        if let Ok(bytes) = r.body_mut().with_config().limit(20 * 1024 * 1024).read_to_vec() {
            if let Ok(img) = image::load_from_memory(&bytes) {
                let rgba = img.to_rgba8();
                s.camera = Some(egui::ColorImage::from_rgba_unmultiplied([rgba.width() as usize, rgba.height() as usize], rgba.as_raw()));
            }
        }
    }
    s
}

#[derive(Clone, PartialEq)]
enum Confirm {
    Start(String),
    Abort,
    Remove(String),
}

/// A found device: name, IPv4, true for the material handling / cleaning station (MHS).
pub type Found = (String, String, bool);

/// Asks each found address what it is: moduleName "MHS"/"Material Handling Module" is the
/// cleaning station, anything else (LSS / Fusion Module) the printer.
pub fn classify(list: Vec<(String, String)>) -> Vec<Found> {
    list.into_iter()
        .map(|(name, ip)| {
            let module = get_json(&ip, "common/machinemeta").ok().and_then(|m| m["moduleName"].as_str().map(str::to_string)).unwrap_or_default();
            let mhs = is_mhs(&module);
            (name, ip, mhs)
        })
        .collect()
}

pub fn is_mhs(module_name: &str) -> bool {
    let m = module_name.to_lowercase();
    m.contains("mhs") || m.contains("material")
}

fn mcu_state(mcu: &Value) -> String {
    mcu["mcuState"]
        .as_str()
        .map(str::to_string)
        .unwrap_or_else(|| mcu.to_string())
}

fn text(v: &Value) -> String {
    match v {
        Value::String(t) => t.clone(),
        Value::Null => "–".into(),
        other => other.to_string(),
    }
}

/// One line for the header: online/offline and the machine state.
pub fn mhs_headline(s: &Snapshot) -> String {
    match (&s.meta, &s.error) {
        (Some(_), _) => {
            let state = s
                .mcu
                .as_ref()
                .map(mcu_state)
                .unwrap_or_else(|| "online".into());
            match s.active {
                Some(true) => format!("{state} · aktiv"),
                _ => state,
            }
        }
        (None, Some(_)) => "offline".into(),
        _ => "…".into(),
    }
}

/// All fields the machine reports (machine meta + controller status) as label/value rows.
pub fn machine_rows(s: &Snapshot) -> Vec<(String, String)> {
    let names = [
        ("uniqueName", "Name"),
        ("familyName", "Familie"),
        ("moduleName", "Modul"),
        ("moduleSubtype", "Variante"),
        ("serialNumber", "Seriennummer"),
        ("firmwareVersion", "Firmware"),
        ("softwareVersion", "Software"),
        ("mcuState", "Steuerung"),
    ];
    let label = |k: &str| {
        names
            .iter()
            .find(|(n, _)| *n == k)
            .map(|(_, l)| l.to_string())
            .unwrap_or_else(|| k.to_string())
    };
    let mut rows = Vec::new();
    for v in [&s.meta, &s.mcu].into_iter().flatten() {
        match v {
            Value::Object(map) => {
                for (k, val) in map {
                    if let Value::Object(inner) = val {
                        for (k2, v2) in inner {
                            rows.push((format!("{} › {}", label(k), label(k2)), text(v2)));
                        }
                    } else {
                        rows.push((label(k), text(val)));
                    }
                }
            }
            other => rows.push(("Status".into(), text(other))),
        }
    }
    if let Some(a) = s.active {
        rows.push(("Aktiv".into(), if a { "ja" } else { "nein" }.into()));
    }
    rows
}

type SearchResult = Result<Vec<Found>, String>;

pub struct LanWindow {
    pub open: bool,
    pub ip: String,
    /// Material handling / cleaning station.
    pub mhs_ip: String,
    mhs_snap: Arc<Mutex<Snapshot>>,
    mhs_tex: Option<egui::TextureHandle>,
    found: Arc<Mutex<Option<SearchResult>>>,
    searching: bool,
    snap: Arc<Mutex<Snapshot>>,
    busy: Arc<Mutex<bool>>,
    msg: Arc<Mutex<String>>,
    confirm: Option<Confirm>,
    tex: Option<egui::TextureHandle>,
    last_poll: Option<Instant>,
}

impl LanWindow {
    pub fn new(ip: String) -> Self {
        LanWindow {
            open: false,
            ip,
            mhs_ip: String::new(),
            mhs_snap: Default::default(),
            mhs_tex: None,
            found: Default::default(),
            searching: false,
            snap: Default::default(),
            busy: Default::default(),
            msg: Default::default(),
            confirm: None,
            tex: None,
            last_poll: None,
        }
    }

    fn refresh(&mut self, ctx: &egui::Context) {
        let (ip, mhs_ip) = (self.ip.trim().to_string(), self.mhs_ip.trim().to_string());
        if *self.busy.lock().unwrap() || (ip.is_empty() && mhs_ip.is_empty()) {
            return;
        }
        *self.busy.lock().unwrap() = true;
        self.last_poll = Some(Instant::now());
        let (snap, mhs_snap, busy, ctx) = (self.snap.clone(), self.mhs_snap.clone(), self.busy.clone(), ctx.clone());
        std::thread::spawn(move || {
            *snap.lock().unwrap() = if ip.is_empty() { Snapshot::default() } else { snapshot(&ip, true) };
            *mhs_snap.lock().unwrap() = if mhs_ip.is_empty() { Snapshot::default() } else { snapshot(&mhs_ip, false) };
            *busy.lock().unwrap() = false;
            ctx.request_repaint();
        });
    }

    fn action(&self, ctx: &egui::Context, label: &'static str, f: impl FnOnce(&str) -> Result<String, String> + Send + 'static) {
        let (ip, msg, ctx) = (self.ip.clone(), self.msg.clone(), ctx.clone());
        *msg.lock().unwrap() = format!("{label} …");
        std::thread::spawn(move || {
            let r = f(&ip);
            *msg.lock().unwrap() = match r {
                Ok(t) => format!("{label}: {}", if t.trim().is_empty() { "ok".into() } else { t.trim().to_string() }),
                Err(e) => format!("{label} fehlgeschlagen: {e}"),
            };
            ctx.request_repaint();
        });
    }

    /// Last result line ("Hochladen …" while running).
    pub fn message(&self) -> String {
        self.msg.lock().unwrap().clone()
    }

    /// Uploads a job built in memory (no file on disk) to the saved printer address. Returns
    /// false (and opens the window) when no printer is set yet.
    pub fn upload_bytes(&mut self, ctx: &egui::Context, name: String, data: Vec<u8>) -> bool {
        if self.ip.trim().is_empty() {
            self.open = true;
            *self.msg.lock().unwrap() = "Bitte zuerst den Drucker suchen oder seine IP-Adresse eingeben, dann erneut hochladen.".into();
            return false;
        }
        self.action(ctx, "Hochladen", move |ip| post(ip, &format!("common/printjobstorage/upload?filename={}", enc(&name)), &data, "application/octet-stream", 600));
        self.last_poll = None;
        true
    }

    /// `material_id`: the current profile, to warn before uploading a job for another material.
    /// Returns true when the IP changed (to save it in the prefs).
    pub fn show(&mut self, ctx: &egui::Context, material_id: u32) -> bool {
        if !self.open {
            return false;
        }
        let ip_before = (self.ip.clone(), self.mhs_ip.clone());
        if self.last_poll.is_none_or(|t| t.elapsed() > Duration::from_secs(5)) {
            self.refresh(ctx);
        }
        ctx.request_repaint_after(Duration::from_secs(1));
        let mut open = self.open;
        egui::Window::new("Drucker im Netzwerk").open(&mut open).default_width(560.0).show(ctx, |ui| {
            egui::Grid::new("lan_ips").num_columns(2).spacing([8.0, 6.0]).show(ui, |ui| {
                ui.label("Drucker (Lasermodul)");
                ui.add(egui::TextEdit::singleline(&mut self.ip).desired_width(140.0).hint_text("z. B. 192.168.1.50"));
                ui.end_row();
                ui.label("Reinigungsstation (MHS)");
                ui.add(egui::TextEdit::singleline(&mut self.mhs_ip).desired_width(140.0).hint_text("optional"));
                ui.end_row();
            });
            ui.horizontal(|ui| {
                if ui.button("Verbinden").clicked() {
                    self.last_poll = None;
                }
                if ui.add_enabled(!self.searching, egui::Button::new("Im Netzwerk suchen")).clicked() {
                    self.searching = true;
                    let (found, ctx2) = (self.found.clone(), ctx.clone());
                    *found.lock().unwrap() = None;
                    std::thread::spawn(move || {
                        *found.lock().unwrap() = Some(discover(4).map(classify));
                        ctx2.request_repaint();
                    });
                }
                if self.searching {
                    ui.spinner();
                }
                ui.label(egui::RichText::new("Adressen werden gespeichert; Hochladen geht immer an den Drucker.").small().weak());
            });
            let found = self.found.lock().unwrap().clone();
            if let Some(r) = found {
                if self.searching {
                    // First result: fill empty fields automatically.
                    if let Ok(list) = &r {
                        if self.ip.trim().is_empty() {
                            if let Some(f) = list.iter().find(|f| !f.2) {
                                self.ip = f.1.clone();
                                self.last_poll = None;
                            }
                        }
                        if self.mhs_ip.trim().is_empty() {
                            if let Some(f) = list.iter().find(|f| f.2) {
                                self.mhs_ip = f.1.clone();
                            }
                        }
                    }
                }
                self.searching = false;
                match r {
                    Ok(list) if list.is_empty() => {
                        ui.label("Kein Sintratec-Gerät gefunden. IP-Adressen von Hand eingeben.");
                    }
                    Ok(list) => {
                        for (name, ip, mhs) in list {
                            let kind = if mhs { "Reinigungsstation" } else { "Drucker" };
                            if ui.button(format!("{kind}: {name}  ({ip}) übernehmen")).clicked() {
                                if mhs {
                                    self.mhs_ip = ip;
                                } else {
                                    self.ip = ip;
                                    self.last_poll = None;
                                }
                            }
                        }
                    }
                    Err(e) => {
                        ui.label(format!("Suche nicht möglich: {e}"));
                    }
                }
            }
            ui.separator();
            let snap_arc = self.snap.clone();
            let snap = snap_arc.lock().unwrap();
            if let Some(e) = &snap.error {
                ui.colored_label(egui::Color32::from_rgb(235, 90, 90), e);
            }
            if let Some(m) = &snap.meta {
                let f = |k: &str| m[k].as_str().unwrap_or("–").to_string();
                ui.label(egui::RichText::new(format!("{}  ·  {} {}", f("uniqueName"), f("familyName"), f("moduleName"))).strong());
                if let Some(mcu) = &snap.mcu {
                    ui.label(format!("Steuerung: {}", mcu_state(mcu)));
                }
            }
            if let Some(st) = &snap.status {
                let printing = st["printing"].as_bool().unwrap_or(false);
                let job = st["blueprintMeta"]["jobName"].as_str().unwrap_or("–");
                ui.label(format!("Status: {}  ·  Job: {job}", st["agentState"].as_str().unwrap_or("–")));
                if printing || st["progressInPercentage"].as_f64().is_some() {
                    let p = st["progressInPercentage"].as_f64().unwrap_or(0.0) as f32 / 100.0;
                    ui.add(egui::ProgressBar::new(p).show_percentage());
                    ui.label(format!(
                        "Verstrichen {}  ·  Rest {}  ·  bis Entnahme {}",
                        hms(&st["timePrintingElapsed"]),
                        hms(&st["timeEstimatedUntilFinished"]),
                        hms(&st["timeEstimatedUntilSystemCooldownFinished"])
                    ));
                }
                ui.horizontal(|ui| {
                    if printing && ui.button("Druck abbrechen…").clicked() {
                        self.confirm = Some(Confirm::Abort);
                    }
                    if !printing && st["success"].as_bool().is_some() && ui.button("Fertig bestätigen").clicked() {
                        self.action(ctx, "Fertig bestätigen", |ip| post(ip, "lss/printagent/acknowledge-finish", b"ACKNOWLEDGE_FINISH", "text/plain", 10));
                    }
                });
            }
            if snap.meta.is_some() {
                ui.separator();
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new("Druckjob-Speicher").strong());
                    if let Some(b) = snap.free_bytes {
                        ui.label(format!("frei {:.1} GB", b / 1e9));
                    }
                    if ui.button("Hochladen…").clicked() {
                        if let Some(p) = rfd::FileDialog::new().add_filter("Druckjob", &["amprint"]).pick_file() {
                            let mid = crate::amprint::read_file(&p).map(|l| l.job.material_id).ok();
                            if mid.is_some_and(|m| m != material_id) {
                                *self.msg.lock().unwrap() = format!("Achtung: Job hat Material-ID {}, gewählt ist {material_id}. Wird trotzdem hochgeladen.", mid.unwrap_or(0));
                            }
                            let name = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                            self.action(ctx, "Hochladen", move |ip| {
                                let data = std::fs::read(&p).map_err(|e| e.to_string())?;
                                post(ip, &format!("common/printjobstorage/upload?filename={}", enc(&name)), &data, "application/octet-stream", 600)
                            });
                            self.last_poll = None;
                        }
                    }
                });
                egui::Grid::new("lan_jobs").striped(true).num_columns(4).show(ui, |ui| {
                    ui.label("Name");
                    ui.label("Schichten");
                    ui.label("Material");
                    ui.label("");
                    ui.end_row();
                    for j in &snap.jobs {
                        ui.label(&j.name);
                        ui.label(&j.layers);
                        ui.label(&j.material);
                        ui.horizontal(|ui| {
                            if ui.small_button("Drucken…").clicked() {
                                self.confirm = Some(Confirm::Start(j.name.clone()));
                            }
                            if ui.small_button("Entfernen…").clicked() {
                                self.confirm = Some(Confirm::Remove(j.name.clone()));
                            }
                        });
                        ui.end_row();
                    }
                });
            }
            if let Some(img) = &snap.camera {
                let tex = self.tex.get_or_insert_with(|| ctx.load_texture("lan_cam", img.clone(), Default::default()));
                tex.set(img.clone(), Default::default());
                let w = ui.available_width().min(520.0);
                let h = w * img.size[1] as f32 / img.size[0].max(1) as f32;
                ui.image((tex.id(), egui::vec2(w, h)));
            }
            drop(snap);
            if !self.mhs_ip.trim().is_empty() {
                ui.separator();
                let ms_arc = self.mhs_snap.clone();
                let ms = ms_arc.lock().unwrap();
                egui::CollapsingHeader::new(egui::RichText::new(format!("Reinigungsstation  ·  {}", mhs_headline(&ms))).strong())
                    .id_salt("lan_mhs")
                    .default_open(true)
                    .show(ui, |ui| {
                        if let Some(e) = &ms.error {
                            ui.colored_label(egui::Color32::from_rgb(235, 90, 90), e);
                        }
                        if ms.meta.is_none() && ms.error.is_none() {
                            ui.label("Wird abgefragt …");
                        }
                        egui::Grid::new("lan_mhs_grid").striped(true).num_columns(2).show(ui, |ui| {
                            for (k, v) in machine_rows(&ms) {
                                ui.label(k);
                                ui.label(v);
                                ui.end_row();
                            }
                        });
                        if let Some(img) = &ms.camera {
                            let tex = self.mhs_tex.get_or_insert_with(|| ctx.load_texture("lan_mhs_cam", img.clone(), Default::default()));
                            tex.set(img.clone(), Default::default());
                            let w = ui.available_width().min(520.0);
                            let h = w * img.size[1] as f32 / img.size[0].max(1) as f32;
                            ui.image((tex.id(), egui::vec2(w, h)));
                        }
                    });
            } else {
                ui.separator();
                ui.label(egui::RichText::new("Reinigungsstation: oben IP-Adresse eintragen oder „Suchen“ drücken.").weak());
            }
            let m = self.msg.lock().unwrap().clone();
            if !m.is_empty() {
                ui.separator();
                ui.label(m);
            }
            ui.label(egui::RichText::new("Nach dem Central-Code nachgebaut, mit einem echten Drucker noch nicht getestet.").small().weak());
        });
        self.open = open;
        if let Some(c) = self.confirm.clone() {
            let text = match &c {
                Confirm::Start(n) => format!("Druck „{n}“ auf {} starten?", self.ip),
                Confirm::Abort => format!("Laufenden Druck auf {} wirklich abbrechen?", self.ip),
                Confirm::Remove(n) => format!("„{n}“ vom Drucker {} löschen?", self.ip),
            };
            egui::Modal::new(egui::Id::unique("lan_confirm")).show(ctx, |ui| {
                ui.label(egui::RichText::new(text).strong());
                ui.horizontal(|ui| {
                    if ui.button("Ja").clicked() {
                        match c.clone() {
                            Confirm::Start(n) => self.action(ctx, "Druck starten", move |ip| post(ip, "lss/printagent/start", n.as_bytes(), "text/plain", 30)),
                            Confirm::Abort => self.action(ctx, "Druck abbrechen", |ip| post(ip, "lss/printagent/abort", b"ABORT", "text/plain", 30)),
                            Confirm::Remove(n) => self.action(ctx, "Entfernen", move |ip| post(ip, &format!("common/printjobstorage/remove?filename={}", enc(&n)), b"", "text/plain", 30)),
                        }
                        self.confirm = None;
                        self.last_poll = None;
                    }
                    if ui.button("Nein").clicked() {
                        self.confirm = None;
                    }
                });
            });
        }
        (self.ip.clone(), self.mhs_ip.clone()) != ip_before
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader, Read, Write};
    use std::net::TcpListener;

    #[test]
    fn job_list_and_encoding() {
        let v: Value = serde_json::json!([{"jobName": "Lampe", "numberOfLayers": 700, "materialConfigID": "190101", "absolutePath": "/x/Lampe.amprint"}]);
        let j = parse_jobs(&v);
        assert_eq!(j[0], JobMeta { name: "Lampe".into(), layers: "700".into(), material: "190101".into() });
        assert_eq!(enc("Teil 1.amprint"), "Teil%201.amprint");
        assert!(is_mhs("MHS") && is_mhs("Material Handling Module"));
        assert!(!is_mhs("LSS") && !is_mhs("Fusion Module"));
        let s = Snapshot {
            meta: Some(
                serde_json::json!({"uniqueName": "MHS-01", "moduleName": "MHS", "extra": {"a": 1}}),
            ),
            mcu: Some(serde_json::json!({"mcuState": "IDLE"})),
            active: Some(true),
            ..Default::default()
        };
        assert_eq!(mhs_headline(&s), "IDLE · aktiv");
        let rows = machine_rows(&s);
        assert!(rows.contains(&("Name".into(), "MHS-01".into())));
        assert!(rows.contains(&("extra › a".into(), "1".into())));
        assert!(rows.contains(&("Steuerung".into(), "IDLE".into())));
        let off = Snapshot {
            error: Some("x".into()),
            ..Default::default()
        };
        assert_eq!(mhs_headline(&off), "offline");
    }

    /// Tiny HTTP mock: answers one request with `body` and returns what it received.
    fn mock(body: &'static str) -> (u16, std::thread::JoinHandle<String>) {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        let h = std::thread::spawn(move || {
            let (mut s, _) = l.accept().unwrap();
            let mut r = BufReader::new(s.try_clone().unwrap());
            let mut head = String::new();
            let mut len = 0usize;
            loop {
                let mut line = String::new();
                r.read_line(&mut line).unwrap();
                if line.to_lowercase().starts_with("content-length:") {
                    len = line[15..].trim().parse().unwrap();
                }
                if line == "\r\n" {
                    break;
                }
                head.push_str(&line);
            }
            let mut b = vec![0; len];
            r.read_exact(&mut b).unwrap();
            write!(s, "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).unwrap();
            head + &String::from_utf8_lossy(&b)
        });
        (port, h)
    }

    #[test]
    fn rest_calls_against_mock() {
        let (port, h) = mock(r#"{"familyName":"S2","moduleName":"LSS","uniqueName":"S2-001"}"#);
        let v = agent(5).get(format!("http://127.0.0.1:{port}/common/machinemeta")).call().unwrap().body_mut().read_to_string().unwrap();
        let v: Value = serde_json::from_str(&v).unwrap();
        assert_eq!(v["moduleName"], "LSS");
        assert!(h.join().unwrap().starts_with("GET /common/machinemeta"));
        let (port, h) = mock("true");
        let r = agent(5)
            .post(format!("http://127.0.0.1:{port}/common/printjobstorage/upload?filename={}", enc("a b.amprint")))
            .header("Content-Type", "application/octet-stream")
            .send(&b"PK\x03\x04"[..])
            .unwrap()
            .body_mut()
            .read_to_string()
            .unwrap();
        assert_eq!(r, "true");
        let req = h.join().unwrap();
        assert!(req.starts_with("POST /common/printjobstorage/upload?filename=a%20b.amprint"), "{req}");
        assert!(req.ends_with("PK\u{3}\u{4}"));
    }
}
