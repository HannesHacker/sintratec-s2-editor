//! Install / update / launch logic of the Central 2 launcher. See MECHANICS.md for the sources.

use std::fs;
use std::io::{self, BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};

pub const PERCENT_OF_RAM_FOR_JVM: u64 = 70;
pub const MAX_HEAP_KEY: &str = "settings.jvmOptions.maxHeap";

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum State {
    Launching,
    Extracting,
    Updating,
}

impl State {
    pub fn word(self) -> &'static str {
        match self {
            State::Launching => "launching",
            State::Extracting => "extracting",
            State::Updating => "updating",
        }
    }
}

/// What the worker tells the window.
pub struct Shared {
    pub state: State,
    /// Name of the zip entry being written (shown only while extracting).
    pub entry: String,
    /// Central 2 printed its first line: hide the launcher window.
    pub hide: bool,
    pub error: Option<String>,
}

pub type SharedRef = Arc<Mutex<Shared>>;

/// Folder layout under the per-user data folder (OsFileTools + Launcher constants).
pub struct Paths {
    pub base: PathBuf, // <data>/Sintratec/
    pub home: PathBuf, // <data>/Sintratec/Central2/
}

impl Paths {
    pub fn new() -> Self {
        let base = user_data_dir().join("Sintratec");
        Paths { home: base.join("Central2"), base }
    }
    pub fn app(&self) -> PathBuf { self.home.join("app") }
    pub fn lib(&self) -> PathBuf { self.app().join("lib") }
    pub fn main_jar(&self) -> PathBuf { self.app().join("Sintratec_Central2.jar") }
    pub fn update_zip(&self) -> PathBuf { self.base.join("Central2.zip") }
    pub fn update_dir(&self) -> PathBuf { self.home.join("update") }
    pub fn update_vector(&self) -> PathBuf { self.update_dir().join("update-vector.xml") }
    pub fn update_main_jar(&self) -> PathBuf { self.update_dir().join("app").join("Sintratec_Central2.jar") }
    pub fn update_lib(&self) -> PathBuf { self.update_dir().join("app").join("lib") }
    pub fn native_exe(&self) -> PathBuf { self.home.join("Central2.exe") }
    pub fn runtime_java(&self) -> PathBuf {
        let java = if cfg!(windows) { "java.exe" } else { "java" };
        self.home.join("runtime").join("bin").join(java)
    }
    pub fn etc(&self) -> PathBuf { self.home.join("etc") }
}

/// user.home + AppData/Local (Windows), Library/Application Support (macOS), .local/share (other).
fn user_data_dir() -> PathBuf {
    let home = std::env::home_dir().unwrap_or_else(|| PathBuf::from("."));
    if cfg!(windows) {
        home.join("AppData").join("Local")
    } else if cfg!(target_os = "macos") {
        home.join("Library").join("Application Support")
    } else {
        home.join(".local").join("share")
    }
}

/// The state the launcher will be in first, without touching anything (for the screenshot).
pub fn planned_state(p: &Paths) -> State {
    if p.update_zip().exists() || !p.main_jar().exists() {
        State::Extracting
    } else if p.update_vector().exists() {
        State::Updating
    } else {
        State::Launching
    }
}

fn set_state(shared: &SharedRef, s: State) {
    shared.lock().unwrap().state = s;
}

fn set_entry(shared: &SharedRef, name: &str) {
    shared.lock().unwrap().entry = name.to_string();
}

/// Where the first-install package comes from. The original carried it inside its own jar,
/// which its native starter found through app/Central2_Launcher.cfg (app.classpath).
pub fn find_install_package() -> Option<PathBuf> {
    let exe_dir = std::env::current_exe().ok()?.parent()?.to_path_buf();
    let zip = exe_dir.join("Central2.zip");
    if zip.exists() {
        return Some(zip);
    }
    let cfg_jars = JpackageCfg::read(&exe_dir, "Central2_Launcher").map(|c| c.classpath).unwrap_or_default();
    cfg_jars
        .into_iter()
        .chain([exe_dir.join("Central2_Launcher.jar"), exe_dir.join("app").join("Central2_Launcher.jar")])
        .find(|jar| {
            fs::File::open(jar)
                .ok()
                .and_then(|f| zip::ZipArchive::new(f).ok())
                .is_some_and(|z| z.index_for_name("Central2.zip").is_some())
        })
}

/// The `<name>.cfg` a jpackage starter (Central2_Launcher.exe, Central2.exe) reads from `<root>/app/`.
/// Sources: 0x1400048b0 (path, $APPDIR/$BINDIR/$ROOTDIR), 0x140005920 (app.runtime),
/// 0x1400135d0 (how the Java command line is built).
#[derive(Debug, Default, PartialEq)]
pub struct JpackageCfg {
    pub classpath: Vec<PathBuf>,
    pub main_class: Option<String>,
    pub main_jar: Option<PathBuf>,
    pub runtime: Option<PathBuf>,
    pub java_options: Vec<String>,
    pub arguments: Vec<String>,
}

impl JpackageCfg {
    pub fn read(root: &Path, name: &str) -> Option<Self> {
        let text = fs::read_to_string(root.join("app").join(format!("{name}.cfg"))).ok()?;
        Some(Self::parse(&text, root))
    }

    pub fn parse(text: &str, root: &Path) -> Self {
        let app_dir = root.join("app");
        let expand = |v: &str| {
            let v = v
                .replace("$APPDIR", &app_dir.to_string_lossy())
                .replace("$BINDIR", &root.to_string_lossy())
                .replace("$ROOTDIR", &root.to_string_lossy());
            // The cfg was written on Windows; use this system's separator.
            if cfg!(windows) { v } else { v.replace('\\', "/") }
        };
        let mut cfg = JpackageCfg::default();
        let mut section = String::new();
        for line in text.lines().map(str::trim) {
            if line.starts_with('[') && line.ends_with(']') {
                section = line[1..line.len() - 1].to_string();
                continue;
            }
            let Some((k, v)) = line.split_once('=') else { continue };
            let v = expand(v.trim());
            match (section.as_str(), k.trim()) {
                ("Application", "app.classpath") => cfg.classpath.push(PathBuf::from(v)),
                ("Application", "app.mainclass") => cfg.main_class = Some(v),
                ("Application", "app.mainjar") => cfg.main_jar = Some(PathBuf::from(v)),
                ("Application", "app.runtime") => cfg.runtime = Some(PathBuf::from(v)),
                ("JavaOptions", "java-options") => cfg.java_options.push(v),
                ("ArgOptions", "arguments") => cfg.arguments.push(v),
                _ => {}
            }
        }
        cfg
    }

    /// Java arguments in the starter's order: -classpath, java-options, -Djpackage.app-path,
    /// main class, -jar main jar, then the user's arguments (or the cfg's defaults if none).
    pub fn java_args(&self, app_path: &Path, user_args: &[String]) -> Vec<String> {
        let mut a = Vec::new();
        if !self.classpath.is_empty() {
            let sep = if cfg!(windows) { ";" } else { ":" };
            let cp: Vec<String> = self.classpath.iter().map(|p| p.to_string_lossy().into_owned()).collect();
            a.push("-classpath".into());
            a.push(cp.join(sep));
        }
        a.extend(self.java_options.iter().cloned());
        a.push(format!("-Djpackage.app-path={}", app_path.display()));
        if let Some(c) = &self.main_class {
            a.push(c.clone());
        }
        if let Some(j) = &self.main_jar {
            a.push("-jar".into());
            a.push(j.to_string_lossy().into_owned());
        }
        a.extend(if user_args.is_empty() { self.arguments.clone() } else { user_args.to_vec() });
        a
    }
}

/// Write every entry of `archive` under `dest`, reporting each name.
fn extract_all<R: io::Read + io::Seek>(
    archive: &mut zip::ZipArchive<R>,
    dest: &Path,
    shared: &SharedRef,
    force_writable: bool,
) -> io::Result<()> {
    for i in 0..archive.len() {
        let mut entry = archive.by_index(i).map_err(io::Error::other)?;
        let name = entry.name().map_err(io::Error::other)?.into_owned();
        set_entry(shared, &name);
        println!("name: {:<20} | size: {:6} | compressed size: {:6}", name, entry.size(), entry.compressed_size());
        // Refuse entries that would leave the target folder.
        let Some(rel) = entry.enclosed_name() else { continue };
        let out = dest.join(rel);
        if name.ends_with('/') {
            fs::create_dir_all(&out)?;
            continue;
        }
        if let Some(parent) = out.parent() {
            fs::create_dir_all(parent)?;
        }
        if force_writable && out.exists() {
            println!("File {} exists. Enforce writable", out.display());
            make_writable(&out);
        }
        let mut f = fs::File::create(&out)?;
        io::copy(&mut entry, &mut f)?;
        #[cfg(unix)]
        if let Some(mode) = entry.unix_mode() {
            use std::os::unix::fs::PermissionsExt;
            let _ = fs::set_permissions(&out, fs::Permissions::from_mode(mode));
        }
    }
    Ok(())
}

fn make_writable(p: &Path) {
    if let Ok(meta) = fs::metadata(p) {
        let mut perm = meta.permissions();
        #[allow(clippy::permissions_set_readonly_false)]
        perm.set_readonly(false);
        let _ = fs::set_permissions(p, perm);
    }
}

/// First start: unpack the install package into the Central 2 home folder.
fn initial_extract(p: &Paths, shared: &SharedRef) -> io::Result<()> {
    println!("Initial extracting of Central2.zip");
    // Java's File.delete() only removes an empty folder; same here.
    let _ = fs::remove_dir(&p.home);
    fs::create_dir_all(&p.home)?;
    let pkg = find_install_package().ok_or_else(|| {
        io::Error::new(io::ErrorKind::NotFound, "Installationspaket (Central2.zip oder Central2_Launcher.jar) nicht gefunden")
    })?;
    let is_jar = pkg.extension().is_some_and(|e| e.eq_ignore_ascii_case("jar"));
    if !is_jar {
        let mut zip = zip::ZipArchive::new(fs::File::open(&pkg)?).map_err(io::Error::other)?;
        return extract_all(&mut zip, &p.home, shared, false);
    }
    // ponytail: copies the nested Central2.zip to a temp file first (~100 MB); stream it if disk space matters.
    let tmp = std::env::temp_dir().join(format!("central2-install-{}.zip", std::process::id()));
    {
        let mut jar = zip::ZipArchive::new(fs::File::open(&pkg)?).map_err(io::Error::other)?;
        let mut inner = jar.by_name("Central2.zip").map_err(io::Error::other)?;
        io::copy(&mut inner, &mut fs::File::create(&tmp)?)?;
    }
    let result = zip::ZipArchive::new(fs::File::open(&tmp)?)
        .map_err(io::Error::other)
        .and_then(|mut zip| extract_all(&mut zip, &p.home, shared, false));
    let _ = fs::remove_file(&tmp);
    result
}

/// A downloaded Central2.zip next to the home folder: replace the app folder with it.
fn full_update(p: &Paths, shared: &SharedRef) -> io::Result<()> {
    println!("Doing full update");
    let _ = fs::remove_dir(&p.home);
    fs::create_dir_all(&p.home)?;
    if let Err(e) = fs::remove_dir_all(p.app()) {
        if e.kind() != io::ErrorKind::NotFound {
            println!("Could not delete directory {} - {}", p.app().display(), e);
        }
    }
    {
        let mut zip = zip::ZipArchive::new(fs::File::open(p.update_zip())?).map_err(io::Error::other)?;
        extract_all(&mut zip, &p.home, shared, true)?;
    }
    make_writable(&p.update_zip());
    println!("Deleting update zip: {}", fs::remove_file(p.update_zip()).is_ok());
    Ok(())
}

/// One instruction of update-vector.xml.
#[derive(Debug, PartialEq)]
pub enum UpdateOp {
    MainJar,
    RemoveLib(String),
    CopyLib(String),
}

/// `<mainjar/>` copies the new main jar; `<lib n="x.jar" operation="rm|cp"/>` removes or copies a library.
pub fn parse_update_vector(xml: &str) -> Result<Vec<UpdateOp>, quick_xml::Error> {
    use quick_xml::events::Event;
    let mut reader = quick_xml::Reader::from_str(xml);
    let mut ops = Vec::new();
    loop {
        match reader.read_event()? {
            Event::Start(e) | Event::Empty(e) => match e.local_name().as_ref() {
                b"mainjar" => ops.push(UpdateOp::MainJar),
                b"lib" => {
                    let attr = |key: &[u8]| {
                        e.attributes().flatten().find(|a| a.key.local_name().as_ref() == key).and_then(|a| {
                            a.unescape_value().ok().map(|v| v.into_owned())
                        })
                    };
                    if let (Some(n), Some(op)) = (attr(b"n"), attr(b"operation")) {
                        match op.as_str() {
                            "rm" => ops.push(UpdateOp::RemoveLib(n)),
                            "cp" => ops.push(UpdateOp::CopyLib(n)),
                            _ => {}
                        }
                    }
                }
                _ => {}
            },
            Event::Eof => break,
            _ => {}
        }
    }
    Ok(ops)
}

/// Apply a partial update prepared by Central 2 in update/.
fn vector_update(p: &Paths) -> io::Result<()> {
    println!("Found update-vector");
    let xml = fs::read_to_string(p.update_vector())?;
    let ops = parse_update_vector(&xml).map_err(io::Error::other)?;
    for op in ops {
        match op {
            UpdateOp::MainJar => {
                println!("Updating main jar");
                fs::copy(p.update_main_jar(), p.main_jar())?;
            }
            UpdateOp::RemoveLib(n) => {
                println!("Removing lib {n}");
                let _ = fs::remove_file(p.lib().join(&n));
            }
            UpdateOp::CopyLib(n) => {
                println!("Updating lib {n}");
                fs::create_dir_all(p.lib())?;
                fs::copy(p.update_lib().join(&n), p.lib().join(&n))?;
            }
        }
    }
    println!("Deleting vector xml: {}", fs::remove_file(p.update_vector()).is_ok());
    make_writable(&p.update_dir());
    // Like the original (File.delete), this only succeeds if the folder is empty.
    println!("Deleting update folder: {}", fs::remove_dir(p.update_dir()).is_ok());
    Ok(())
}

/// Java .properties reader: `key = value`, `#`/`!` comments, backslash escapes.
pub fn read_properties(text: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for line in text.lines() {
        let line = line.trim_start();
        if line.is_empty() || line.starts_with('#') || line.starts_with('!') {
            continue;
        }
        let Some(i) = line.find(['=', ':']) else { continue };
        let unescape = |s: &str| {
            let mut r = String::new();
            let mut chars = s.chars();
            while let Some(c) = chars.next() {
                if c == '\\' {
                    if let Some(n) = chars.next() { r.push(n) }
                } else {
                    r.push(c)
                }
            }
            r
        };
        out.push((line[..i].trim().to_string(), unescape(line[i + 1..].trim())));
    }
    out
}

/// Look up a setting: dev.config wins over settings.config (ConfigManager order).
/// The encrypted internalsettings.config is not read.
pub fn config_value(p: &Paths, key: &str) -> Option<String> {
    ["dev.config", "settings.config"].iter().find_map(|f| {
        let text = fs::read_to_string(p.etc().join(f)).ok()?;
        read_properties(&text).into_iter().find(|(k, _)| k == key).map(|(_, v)| v)
    })
}

/// The maker's update server answers "not found" for current-version.xml, and Central 2 shows an
/// "Auto Update Failed" window for that on every start (updating.c.b, no way to turn it off).
/// Only an unknown host takes the other path (updating.a.b: UnknownHostException -> updating.c.c),
/// whose window obeys settings.hideNoInternetConnectionInfo. So point the update server at a name
/// that can never resolve (.invalid, RFC 2606) and tick that box. The other update.* values are the
/// defaults from defaultUpdateSettings.config, written too because Central 2 may skip loading those
/// defaults once an `update.` key exists. Keys the person already has are left alone.
pub const QUIET_UPDATE_SETTINGS: &[(&str, &str)] = &[
    ("settings.hideNoInternetConnectionInfo", "true"),
    ("update.BASE_URL", "http://central2-update.invalid"),
    ("update.PATH_S3_VERSION_XML", "release/software/Central2/app/current-version.xml"),
    ("update.PATH_S3_LIB_DIR", "release/software/Central2/app/lib/"),
    ("update.PATH_S3_CENTRAL_JAR", "release/software/Central2/app/Sintratec_Central2.jar"),
    ("update.PATH_S3_CENTRAL2_ZIP", "release/software/Central2/Central2.zip"),
    ("update.forceUpdateJarAndLibs", "false"),
    ("update.forceMajorUpdate", "false"),
];

/// `text` plus a line for every QUIET_UPDATE_SETTINGS key it doesn't have yet.
pub fn with_quiet_update_settings(text: &str) -> String {
    let have = read_properties(text);
    let mut out = text.to_string();
    for (k, v) in QUIET_UPDATE_SETTINGS {
        if !have.iter().any(|(hk, _)| hk == k) {
            if !out.is_empty() && !out.ends_with('\n') {
                out.push('\n');
            }
            out.push_str(&format!("{k} = {v}\n"));
        }
    }
    out
}

fn quiet_dead_update_server(p: &Paths) -> io::Result<()> {
    let path = p.etc().join("settings.config");
    let text = fs::read_to_string(&path).unwrap_or_default();
    let new = with_quiet_update_settings(&text);
    if new != text {
        fs::create_dir_all(p.etc())?;
        fs::write(&path, new)?;
    }
    Ok(())
}

/// `-Xmx<N>M` from settings.jvmOptions.maxHeap ("auto" = 70 % of the computer's memory), else empty.
pub fn jvm_options(max_heap: Option<&str>, total_ram_bytes: u64) -> String {
    match max_heap {
        None => String::new(),
        Some("auto") => format!("-Xmx{}M", total_ram_bytes / 1024 / 1024 * PERCENT_OF_RAM_FOR_JVM / 100),
        Some(v) => format!("-Xmx{v}M"),
    }
}

fn total_ram() -> u64 {
    let Ok(mut sys) = sysinfo::System::new() else { return 0 };
    sys.refresh_memory();
    sys.total_memory()
}

/// The command that starts Central 2.
fn launch_command(p: &Paths, args: &[String]) -> Command {
    let opts = jvm_options(config_value(p, MAX_HEAP_KEY).as_deref(), total_ram());
    let cfg = JpackageCfg::read(&p.home, "Central2");
    let java = |runtime: Option<&PathBuf>| {
        let exe = if cfg!(windows) { "java.exe" } else { "java" };
        match runtime.map(|r| r.join("bin").join(exe)).filter(|j| j.exists()) {
            Some(j) => j,
            None if p.runtime_java().exists() => p.runtime_java(),
            None => system_java(),
        }
    };
    let mut cmd = if !opts.is_empty() {
        // Original: runtime/bin/java.exe -Xmx<N>M -jar app/Sintratec_Central2.jar <args>
        let mut c = Command::new(java(None));
        c.arg(opts).arg("-jar").arg(p.main_jar()).args(args);
        c
    } else if cfg!(windows) && p.native_exe().exists() {
        // Original: Central2.exe <args>
        let mut c = Command::new(p.native_exe());
        c.args(args);
        c
    } else if let Some(cfg) = cfg {
        // No Central2.exe here (macOS/Linux): do what that starter does with app/Central2.cfg.
        let mut c = Command::new(java(cfg.runtime.as_ref()));
        c.args(cfg.java_args(&p.native_exe(), args));
        c
    } else {
        let mut c = Command::new(java(None));
        c.arg("-jar").arg(p.main_jar()).args(args);
        c
    };
    cmd.current_dir(&p.home);
    #[cfg(windows)]
    {
        // We have no console ourselves; keep java.exe from opening one.
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    cmd
}

fn system_java() -> PathBuf {
    let java = if cfg!(windows) { "java.exe" } else { "java" };
    match std::env::var_os("JAVA_HOME") {
        Some(h) => PathBuf::from(h).join("bin").join(java),
        None => PathBuf::from(java),
    }
}

/// Start Central 2 and wait for it. Its first output line hides the launcher window.
fn launch(p: &Paths, args: &[String], shared: &SharedRef) -> io::Result<()> {
    let mut cmd = launch_command(p, args);
    println!("Command: {cmd:?}");
    let mut child = cmd.stdout(Stdio::piped()).spawn()?;
    println!("Launching Central with new runtime");
    let stdout = child.stdout.take().expect("piped stdout");
    for line in BufReader::new(stdout).lines() {
        let line = line?;
        shared.lock().unwrap().hide = true;
        println!("Central: {line}");
    }
    let _ = child.wait();
    println!("Launcher: Central exited.");
    Ok(())
}

/// The whole procedure (Launcher.updateAndLaunch).
pub fn update_and_launch(args: &[String], shared: &SharedRef) -> io::Result<()> {
    let p = Paths::new();
    if !p.main_jar().exists() && !p.update_zip().exists() {
        set_state(shared, State::Extracting);
        initial_extract(&p, shared)?;
    }
    if p.update_zip().exists() {
        set_state(shared, State::Extracting);
        full_update(&p, shared)?;
    } else if p.update_vector().exists() {
        set_state(shared, State::Updating);
        vector_update(&p)?;
    }
    if p.main_jar().exists() {
        set_state(shared, State::Launching);
        if let Err(e) = quiet_dead_update_server(&p) {
            println!("Could not update settings.config: {e}");
        }
        launch(&p, args, shared)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn heap_and_vector_and_properties() {
        assert_eq!(jvm_options(None, 0), "");
        assert_eq!(jvm_options(Some("4096"), 0), "-Xmx4096M");
        // 16 GiB -> 16384 MB * 70 / 100 = 11468 MB
        assert_eq!(jvm_options(Some("auto"), 16 * 1024 * 1024 * 1024), "-Xmx11468M");

        let ops = parse_update_vector(
            r#"<update><mainjar/><lib n="a.jar" operation="rm"/><lib n="b.jar" operation="cp"></lib><lib n="c.jar"/></update>"#,
        )
        .unwrap();
        assert_eq!(ops, vec![UpdateOp::MainJar, UpdateOp::RemoveLib("a.jar".into()), UpdateOp::CopyLib("b.jar".into())]);

        let props = read_properties("# c\nsettings.jvmOptions.maxHeap = auto\nimport.dir = C:\\\\Users\\\\x\n");
        assert_eq!(props[0], ("settings.jvmOptions.maxHeap".into(), "auto".into()));
        assert_eq!(props[1].1, "C:\\Users\\x");
    }

    #[test]
    fn quiet_update_settings_only_add_missing_keys() {
        let text = "settings.hideNoInternetConnectionInfo = true\nupdate.forceMajorUpdate = true";
        let out = with_quiet_update_settings(text);
        assert!(out.starts_with(text));
        assert!(out.contains("\nupdate.BASE_URL = http://central2-update.invalid\n"));
        assert_eq!(out.matches("hideNoInternetConnectionInfo").count(), 1);
        assert_eq!(out.matches("forceMajorUpdate").count(), 1);
        assert_eq!(with_quiet_update_settings(&out), out);
    }

    #[test]
    fn jpackage_cfg() {
        let root = Path::new("R");
        let cfg = JpackageCfg::parse(
            "[Application]\napp.classpath=$APPDIR\\Main.jar\napp.mainclass=a.B\napp.classpath=$APPDIR\\lib\\x.jar\n\n[JavaOptions]\njava-options=-Djpackage.app-version=1.0\n",
            root,
        );
        assert_eq!(cfg.main_class.as_deref(), Some("a.B"));
        assert_eq!(cfg.classpath.len(), 2);
        let args = cfg.java_args(Path::new("R/C.exe"), &["--x".into()]);
        assert_eq!(args[0], "-classpath");
        assert_eq!(&args[2..], ["-Djpackage.app-version=1.0", "-Djpackage.app-path=R/C.exe", "a.B", "--x"]);
    }
}
