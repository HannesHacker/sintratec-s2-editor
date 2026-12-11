//! Update from the GitHub releases of HannesHacker/sintratec-s2-editor: check the latest
//! release, download the asset for this OS, verify its SHA-256, swap the program file and
//! restart. Nothing is replaced without a click.

use sha2::{Digest, Sha256};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

pub const CURRENT: &str = env!("CARGO_PKG_VERSION");
const API: &str = "https://api.github.com/repos/HannesHacker/sintratec-s2-editor/releases/latest";
const DOWNLOAD_PREFIX: &str = "https://github.com/HannesHacker/sintratec-s2-editor/releases/";
pub const RELEASES_PAGE: &str = "https://github.com/HannesHacker/sintratec-s2-editor/releases/latest";
const UA: &str = "S2-Druckjob-Editor";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Os {
    Windows,
    #[allow(clippy::enum_variant_names)]
    MacOs,
    Other,
}

pub fn this_os() -> Os {
    if cfg!(windows) {
        Os::Windows
    } else if cfg!(target_os = "macos") {
        Os::MacOs
    } else {
        Os::Other
    }
}

/// "v1.2.3" or "1.2.3" → (1, 2, 3); pre-releases ("1.2.3-beta") and anything else → None.
pub fn parse_version(s: &str) -> Option<(u64, u64, u64)> {
    let s = s.trim().trim_start_matches('v');
    if s.contains('-') || s.contains('+') {
        return None;
    }
    let mut it = s.split('.').map(|p| p.parse::<u64>().ok());
    let v = (it.next()??, it.next()??, it.next()??);
    if it.next().is_some() {
        return None;
    }
    Some(v)
}

#[derive(Clone, Debug)]
pub struct Asset {
    pub name: String,
    pub url: String,
    pub size: u64,
}

#[derive(Clone, Debug)]
pub struct Release {
    pub version: String,
    /// "2026-12-11" from published_at.
    pub date: String,
    pub body: String,
    pub html_url: String,
    pub asset: Option<Asset>,
    pub sums: Option<Asset>,
}

pub fn asset_names(os: Os) -> (&'static [&'static str], &'static str) {
    match os {
        Os::Windows => (&["S2.Druckjob-Editor.exe", "S2 Druckjob-Editor.exe"], "SHA256SUMS-windows.txt"),
        Os::MacOs => (&["S2-Druckjob-Editor-macOS.tar.gz"], "SHA256SUMS-macos.txt"),
        Os::Other => (&[], ""),
    }
}

/// Reads a releases/latest answer; None for drafts, pre-releases and unreadable tags.
pub fn parse_release(v: &serde_json::Value, os: Os) -> Option<Release> {
    if v["draft"].as_bool().unwrap_or(false) || v["prerelease"].as_bool().unwrap_or(false) {
        return None;
    }
    let tag = v["tag_name"].as_str()?;
    let (a, b, c) = parse_version(tag)?;
    let assets: Vec<Asset> = v["assets"]
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(|x| {
                    Some(Asset { name: x["name"].as_str()?.to_string(), url: x["browser_download_url"].as_str()?.to_string(), size: x["size"].as_u64().unwrap_or(0) })
                })
                .collect()
        })
        .unwrap_or_default();
    let (names, sums) = asset_names(os);
    let find = |n: &str| assets.iter().find(|x| x.name == n).cloned();
    Some(Release {
        version: format!("{a}.{b}.{c}"),
        date: v["published_at"].as_str().unwrap_or_default().chars().take(10).collect(),
        body: v["body"].as_str().unwrap_or_default().to_string(),
        html_url: v["html_url"].as_str().unwrap_or(RELEASES_PAGE).to_string(),
        asset: names.iter().find_map(|n| find(n)),
        sums: if sums.is_empty() { None } else { find(sums) },
    })
}

pub fn is_newer(candidate: &str, current: &str) -> bool {
    matches!((parse_version(candidate), parse_version(current)), (Some(a), Some(b)) if a > b)
}

/// SHA-256 (lowercase hex) for `name` from a "<sha256>  <name>" list.
pub fn sha_for(sums: &str, name: &str) -> Option<String> {
    let norm = |s: &str| s.trim().trim_start_matches('*').replace(' ', ".");
    sums.lines().find_map(|l| {
        let (h, n) = l.trim().split_once(char::is_whitespace)?;
        (norm(n) == norm(name)).then(|| h.to_lowercase())
    })
}

pub fn sha256_hex(data: &[u8]) -> String {
    Sha256::digest(data).iter().map(|b| format!("{b:02x}")).collect()
}

fn agent() -> ureq::Agent {
    ureq::Agent::config_builder().timeout_global(Some(std::time::Duration::from_secs(600))).user_agent(UA).build().into()
}

/// Latest release, if it is newer than this program. Err only for network/API failures.
pub fn check() -> Result<Option<Release>, String> {
    let a: ureq::Agent = ureq::Agent::config_builder().timeout_global(Some(std::time::Duration::from_secs(5))).user_agent(UA).build().into();
    let mut r = a.get(API).header("Accept", "application/vnd.github+json").call().map_err(|e| e.to_string())?;
    let text = r.body_mut().read_to_string().map_err(|e| e.to_string())?;
    let v: serde_json::Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
    Ok(parse_release(&v, this_os()).filter(|r| is_newer(&r.version, CURRENT)))
}

/// All published releases, newest first (drafts and pre-releases left out).
pub fn list_releases() -> Result<Vec<Release>, String> {
    let a: ureq::Agent = ureq::Agent::config_builder().timeout_global(Some(std::time::Duration::from_secs(10))).user_agent(UA).build().into();
    let url = API.replace("/releases/latest", "/releases?per_page=50");
    let mut r = a.get(&url).header("Accept", "application/vnd.github+json").call().map_err(|e| e.to_string())?;
    let text = r.body_mut().read_to_string().map_err(|e| e.to_string())?;
    let v: serde_json::Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
    Ok(parse_release_list(&v, this_os()))
}

pub fn parse_release_list(v: &serde_json::Value, os: Os) -> Vec<Release> {
    let mut out: Vec<Release> = v.as_array().map(|a| a.iter().filter_map(|r| parse_release(r, os)).collect()).unwrap_or_default();
    out.sort_by_key(|r| std::cmp::Reverse(parse_version(&r.version)));
    out
}

fn download(url: &str, size: u64, cancel: &AtomicBool, progress: &mut dyn FnMut(f32)) -> Result<Vec<u8>, String> {
    if !url.starts_with(DOWNLOAD_PREFIX) {
        return Err(format!("Unerwartete Download-Adresse: {url}"));
    }
    let mut r = agent().get(url).call().map_err(|e| e.to_string())?;
    let mut rd = r.body_mut().with_config().limit(500 * 1024 * 1024).reader();
    let mut out = Vec::with_capacity(size as usize);
    let mut buf = [0u8; 64 * 1024];
    loop {
        if cancel.load(Ordering::Relaxed) {
            return Err("Abgebrochen".into());
        }
        let n = rd.read(&mut buf).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        out.extend_from_slice(&buf[..n]);
        if size > 0 {
            progress(out.len() as f32 / size as f32);
        }
    }
    Ok(out)
}

/// Downloads and verifies the asset; returns the new program file's bytes.
pub fn fetch(rel: &Release, cancel: &AtomicBool, progress: &mut dyn FnMut(f32)) -> Result<Vec<u8>, String> {
    let asset = rel.asset.as_ref().ok_or("Für dieses System gibt es keine Datei im Release")?;
    let sums = rel.sums.as_ref().ok_or("Prüfsummen-Datei fehlt im Release")?;
    let sums_text = String::from_utf8_lossy(&download(&sums.url, sums.size, cancel, &mut |_| {})?).into_owned();
    let want = sha_for(&sums_text, &asset.name).ok_or("Prüfsumme für die Datei fehlt")?;
    let data = download(&asset.url, asset.size, cancel, progress)?;
    if (asset.size > 0 && data.len() as u64 != asset.size) || sha256_hex(&data) != want {
        return Err("Download beschädigt, bitte erneut versuchen".into());
    }
    if this_os() == Os::MacOs {
        return untar_single(&data);
    }
    Ok(data)
}

/// macOS asset: a tar.gz with one program file; unpacked with the system's tar.
fn untar_single(data: &[u8]) -> Result<Vec<u8>, String> {
    let dir = std::env::temp_dir().join(format!("s2-update-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let tgz = dir.join("update.tar.gz");
    std::fs::write(&tgz, data).map_err(|e| e.to_string())?;
    let ok = std::process::Command::new("tar").arg("-xzf").arg(&tgz).arg("-C").arg(&dir).status().map_err(|e| e.to_string())?;
    if !ok.success() {
        return Err("Entpacken fehlgeschlagen".into());
    }
    // Since 0.2.5 the archive holds "S2 Druckjob-Editor.app"; the loose file stays for older versions.
    let inner = dir.join("S2 Druckjob-Editor.app").join("Contents").join("MacOS").join("s2-druckjob-editor");
    let path = if inner.exists() { inner } else { dir.join("s2-druckjob-editor") };
    let bin = std::fs::read(path).map_err(|e| format!("Programmdatei im Archiv fehlt: {e}"));
    let _ = std::fs::remove_dir_all(&dir);
    bin
}

pub fn old_path(exe: &Path) -> PathBuf {
    let mut n = exe.file_name().unwrap_or_default().to_os_string();
    n.push(".old");
    exe.with_file_name(n)
}

/// Swaps the program file: running file → "<name>.old", new bytes → original name.
/// On failure the old file is put back.
pub fn replace_exe(exe: &Path, new: &[u8]) -> Result<(), String> {
    let old = old_path(exe);
    let tmp = exe.with_file_name(format!("{}.new", exe.file_name().unwrap_or_default().to_string_lossy()));
    std::fs::write(&tmp, new).map_err(|e| format!("Kein Schreibrecht im Programmordner ({e}). Bitte die neue Version von der Release-Seite herunterladen."))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o755));
    }
    let _ = std::fs::remove_file(&old);
    if let Err(e) = std::fs::rename(exe, &old) {
        let _ = std::fs::remove_file(&tmp);
        return Err(format!("Programmdatei lässt sich nicht umbenennen: {e}"));
    }
    if let Err(e) = std::fs::rename(&tmp, exe) {
        let _ = std::fs::rename(&old, exe);
        let _ = std::fs::remove_file(&tmp);
        return Err(format!("Neue Version konnte nicht abgelegt werden: {e}"));
    }
    Ok(())
}

/// Removes a "<name>.old" left by the last update.
pub fn cleanup_old() {
    if let Ok(exe) = std::env::current_exe() {
        let _ = std::fs::remove_file(old_path(&exe));
    }
}

pub fn restart() -> ! {
    if let Ok(exe) = std::env::current_exe() {
        let _ = std::process::Command::new(exe).args(std::env::args().skip(1)).spawn();
    }
    std::process::exit(0);
}

pub fn open_url(url: &str) {
    #[cfg(windows)]
    let _ = std::process::Command::new("explorer").arg(url).spawn();
    #[cfg(target_os = "macos")]
    let _ = std::process::Command::new("open").arg(url).spawn();
    #[cfg(all(unix, not(target_os = "macos")))]
    let _ = std::process::Command::new("xdg-open").arg(url).spawn();
}

// ---------------------------------------------------------------- UI state

#[derive(Default)]
pub enum State {
    #[default]
    Idle,
    Checking { manual: bool },
    Available(Release),
    UpToDate,
    Offline,
    Downloading { rel: Release, progress: f32 },
    Ready(Vec<u8>),
    Failed(String, Option<String>),
}

type ReleaseList = Arc<Mutex<Option<Result<Vec<Release>, String>>>>;

#[derive(Default)]
pub struct Updater {
    pub state: Arc<Mutex<State>>,
    pub cancel: Arc<AtomicBool>,
    pub dismissed: bool,
    pub show_notes: bool,
    /// "Version wählen" window.
    pub show_versions: bool,
    versions: ReleaseList,
    expanded: Option<String>,
}

/// What the editor should do after showing the banner.
pub enum Action {
    None,
    /// The new file is downloaded and verified: save the project, then call `install`.
    Install,
}

impl Updater {
    pub fn check(&self, ctx: &egui::Context, manual: bool) {
        let st = self.state.clone();
        if matches!(*st.lock().unwrap(), State::Checking { .. } | State::Downloading { .. }) {
            return;
        }
        *st.lock().unwrap() = State::Checking { manual };
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let r = check();
            let mut s = st.lock().unwrap();
            *s = match r {
                Ok(Some(rel)) => State::Available(rel),
                Ok(None) if manual => State::UpToDate,
                Err(_) if manual => State::Offline,
                _ => State::Idle,
            };
            ctx.request_repaint();
        });
    }

    fn start_download(&mut self, ctx: &egui::Context, rel: Release) {
        if rel.asset.is_none() {
            *self.state.lock().unwrap() = State::Failed("Für dieses System gibt es keine Datei im Release.".into(), Some(rel.html_url));
            return;
        }
        self.cancel.store(false, Ordering::Relaxed);
        *self.state.lock().unwrap() = State::Downloading { rel: rel.clone(), progress: 0.0 };
        let (st, cancel, ctx) = (self.state.clone(), self.cancel.clone(), ctx.clone());
        std::thread::spawn(move || {
            let st2 = st.clone();
            let ctx2 = ctx.clone();
            let r = fetch(&rel, &cancel, &mut |f| {
                if let State::Downloading { progress, .. } = &mut *st2.lock().unwrap() {
                    *progress = f;
                }
                ctx2.request_repaint();
            });
            *st.lock().unwrap() = match r {
                Ok(bytes) => State::Ready(bytes),
                Err(e) => State::Failed(e, Some(rel.html_url.clone())),
            };
            ctx.request_repaint();
        });
    }

    /// Opens the version list and loads it from GitHub.
    pub fn open_versions(&mut self, ctx: &egui::Context) {
        self.show_versions = true;
        *self.versions.lock().unwrap() = None;
        let (list, ctx) = (self.versions.clone(), ctx.clone());
        std::thread::spawn(move || {
            *list.lock().unwrap() = Some(list_releases());
            ctx.request_repaint();
        });
    }

    /// Window with every release: install any of them (also older ones) after a click.
    pub fn versions_window(&mut self, ctx: &egui::Context) {
        if !self.show_versions {
            return;
        }
        let mut open = true;
        let mut pick: Option<Release> = None;
        let busy = matches!(*self.state.lock().unwrap(), State::Downloading { .. } | State::Ready(_));
        egui::Window::new("Version wählen").open(&mut open).default_width(480.0).default_height(420.0).show(ctx, |ui| {
            ui.label(format!("Installiert: Version {CURRENT}"));
            ui.label(egui::RichText::new("Ältere Versionen kannst du ebenfalls installieren. Beim nächsten Start bietet der Editor dann wieder die neueste an (abschaltbar unter Datei).").small().weak());
            ui.separator();
            let list = self.versions.lock().unwrap().clone();
            match list {
                None => {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label("Lade Versionen von GitHub …");
                    });
                }
                Some(Err(e)) => {
                    ui.colored_label(egui::Color32::from_rgb(235, 90, 90), format!("Keine Verbindung zu GitHub: {e}"));
                }
                Some(Ok(list)) => {
                    egui::ScrollArea::vertical().show(ui, |ui| {
                        for rel in list {
                            let current = rel.version == CURRENT;
                            ui.horizontal(|ui| {
                                let title = format!("Version {}{}", rel.version, if rel.date.is_empty() { String::new() } else { format!("  ·  {}", rel.date) });
                                ui.label(egui::RichText::new(title).strong());
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    if current {
                                        ui.label(egui::RichText::new("installiert").weak());
                                    } else {
                                        let label = if is_newer(&rel.version, CURRENT) { "Installieren" } else { "Zurück zu dieser" };
                                        if ui.add_enabled(!busy && rel.asset.is_some() && rel.sums.is_some(), egui::Button::new(label)).on_disabled_hover_text("Diese Version hat keine Datei mit Prüfsumme für dieses System").clicked() {
                                            pick = Some(rel.clone());
                                        }
                                    }
                                    let open_notes = self.expanded.as_deref() == Some(rel.version.as_str());
                                    if ui.small_button(if open_notes { "Text ▲" } else { "Text ▼" }).clicked() {
                                        self.expanded = if open_notes { None } else { Some(rel.version.clone()) };
                                    }
                                });
                            });
                            if self.expanded.as_deref() == Some(rel.version.as_str()) {
                                ui.label(if rel.body.trim().is_empty() { "Keine Beschreibung." } else { rel.body.as_str() });
                            }
                            ui.separator();
                        }
                    });
                }
            }
        });
        if let Some(rel) = pick {
            self.dismissed = false;
            self.start_download(ctx, rel);
            open = false;
        }
        self.show_versions = open;
    }

    /// Swaps the program file and restarts; on failure the banner shows the error.
    pub fn install(&self) {
        let bytes = match std::mem::take(&mut *self.state.lock().unwrap()) {
            State::Ready(b) => b,
            other => {
                *self.state.lock().unwrap() = other;
                return;
            }
        };
        let r = std::env::current_exe().map_err(|e| e.to_string()).and_then(|exe| replace_exe(&exe, &bytes));
        match r {
            Ok(()) => restart(),
            Err(e) => *self.state.lock().unwrap() = State::Failed(e, Some(RELEASES_PAGE.into())),
        }
    }

    /// Thin bar at the top of the window; shown only when there is something to say.
    /// True while the banner has something to show (so no empty strip is drawn otherwise).
    pub fn banner_visible(&self) -> bool {
        match &*self.state.lock().unwrap() {
            State::Idle | State::Checking { manual: false } => false,
            State::Available(_) => !self.dismissed,
            _ => true,
        }
    }

    pub fn banner(&mut self, ui: &mut egui::Ui, accent: egui::Color32) -> Action {
        let mut action = Action::None;
        let mut start: Option<Release> = None;
        let mut clear = false;
        {
            let st = self.state.lock().unwrap();
            let visible = match &*st {
                State::Idle | State::Checking { manual: false } => false,
                State::Available(_) => !self.dismissed,
                _ => true,
            };
            if !visible {
                return action;
            }
            egui::Frame::new().fill(accent.gamma_multiply(0.18)).inner_margin(egui::Margin::symmetric(12, 6)).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| match &*st {
                    State::Checking { .. } => {
                        ui.spinner();
                        ui.label("Suche nach Updates …");
                    }
                    State::Available(rel) => {
                        ui.label(egui::RichText::new(format!("Version {} ist verfügbar (du hast {CURRENT}).", rel.version)).strong());
                        if ui.button("Jetzt aktualisieren").clicked() {
                            start = Some(rel.clone());
                        }
                        if ui.button("Was ist neu?").clicked() {
                            self.show_notes = !self.show_notes;
                        }
                        if ui.button("Später").clicked() {
                            self.dismissed = true;
                        }
                    }
                    State::UpToDate => {
                        ui.label(format!("Du hast die neueste Version ({CURRENT})."));
                        if ui.button("OK").clicked() {
                            clear = true;
                        }
                    }
                    State::Offline => {
                        ui.label("Keine Verbindung zu GitHub.");
                        if ui.button("OK").clicked() {
                            clear = true;
                        }
                    }
                    State::Downloading { rel, progress } => {
                        ui.label(format!("Lade Version {} …", rel.version));
                        ui.add(egui::ProgressBar::new(*progress).desired_width(200.0).show_percentage());
                        if ui.button("Abbrechen").clicked() {
                            self.cancel.store(true, Ordering::Relaxed);
                        }
                    }
                    State::Ready(_) => {
                        ui.label(egui::RichText::new("Neue Version geladen und geprüft.").strong());
                        if ui.button("Speichern und neu starten").clicked() {
                            action = Action::Install;
                        }
                    }
                    State::Failed(e, link) => {
                        ui.label(egui::RichText::new(format!("Update fehlgeschlagen: {e}")).color(egui::Color32::from_rgb(235, 90, 90)));
                        if let Some(l) = link {
                            if ui.button("Release-Seite öffnen").clicked() {
                                open_url(l);
                            }
                        }
                        if ui.button("Schließen").clicked() {
                            clear = true;
                        }
                    }
                    State::Idle => {}
                });
                if let (true, State::Available(rel)) = (self.show_notes, &*st) {
                    ui.separator();
                    egui::ScrollArea::vertical().max_height(220.0).show(ui, |ui| {
                        ui.label(if rel.body.trim().is_empty() { "Keine Beschreibung im Release." } else { rel.body.as_str() });
                    });
                }
            });
        }
        if clear {
            *self.state.lock().unwrap() = State::Idle;
        }
        if let Some(rel) = start {
            self.start_download(ui.ctx(), rel);
        }
        action
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn version_compare() {
        assert!(is_newer("v0.2.0", "0.1.0"));
        assert!(is_newer("0.10.0", "0.2.0"));
        assert!(!is_newer("v0.2.0", "0.2.0"));
        assert!(!is_newer("v0.3.0-beta", "0.2.0"));
        assert_eq!(parse_version("v1.2"), None);
    }

    #[test]
    fn release_parsing_picks_asset_per_os() {
        let v: serde_json::Value = serde_json::json!({
            "tag_name": "v0.3.0", "draft": false, "prerelease": false, "body": "neu", "html_url": "https://x",
            "assets": [
                {"name": "S2.Druckjob-Editor.exe", "browser_download_url": "https://github.com/HannesHacker/sintratec-s2-editor/releases/download/v0.3.0/S2.Druckjob-Editor.exe", "size": 5},
                {"name": "SHA256SUMS-windows.txt", "browser_download_url": "u2", "size": 1},
                {"name": "S2-Druckjob-Editor-macOS.tar.gz", "browser_download_url": "u3", "size": 7},
                {"name": "SHA256SUMS-macos.txt", "browser_download_url": "u4", "size": 1}
            ]
        });
        let w = parse_release(&v, Os::Windows).unwrap();
        assert_eq!(w.version, "0.3.0");
        assert_eq!(w.asset.unwrap().size, 5);
        assert_eq!(w.sums.unwrap().url, "u2");
        let m = parse_release(&v, Os::MacOs).unwrap();
        assert_eq!(m.asset.unwrap().url, "u3");
        let mut pre = v.clone();
        pre["prerelease"] = serde_json::json!(true);
        assert!(parse_release(&pre, Os::Windows).is_none());
    }

    #[test]
    fn release_list_sorted_newest_first() {
        let r = |tag: &str, pre: bool| serde_json::json!({"tag_name": tag, "draft": false, "prerelease": pre, "published_at": "2026-12-11T12:00:00Z", "assets": []});
        let v = serde_json::json!([r("v0.2.0", false), r("v0.10.0", false), r("v0.3.0", true), r("v0.2.5", false)]);
        let l = parse_release_list(&v, Os::Windows);
        let names: Vec<&str> = l.iter().map(|r| r.version.as_str()).collect();
        assert_eq!(names, ["0.10.0", "0.2.5", "0.2.0"]);
        assert_eq!(l[0].date, "2026-12-11");
    }

    #[test]
    fn sums_lookup() {
        let sums = "abc123  S2 Druckjob-Editor.exe\ndef456  Central Launcher.exe\n";
        assert_eq!(sha_for(sums, "S2.Druckjob-Editor.exe").as_deref(), Some("abc123"));
        assert_eq!(sha_for(sums, "Central Launcher.exe").as_deref(), Some("def456"));
        assert_eq!(sha_for(sums, "fehlt.exe"), None);
        assert_eq!(sha256_hex(b"abc"), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
    }

    #[test]
    fn replace_and_rollback() {
        let dir = std::env::temp_dir().join(format!("s2-upd-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let exe = dir.join("Editor.exe");
        std::fs::write(&exe, b"alt").unwrap();
        replace_exe(&exe, b"neu").unwrap();
        assert_eq!(std::fs::read(&exe).unwrap(), b"neu");
        assert_eq!(std::fs::read(old_path(&exe)).unwrap(), b"alt");
        // Missing program file: rename fails, nothing is left behind.
        let gone = dir.join("fehlt.exe");
        assert!(replace_exe(&gone, b"x").is_err());
        assert!(!gone.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
