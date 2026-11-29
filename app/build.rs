//! The launcher stays alive (hidden) while Central 2 runs, which locks its .exe on Windows and
//! makes the next `cargo build` fail with "failed to remove file … os error 5". Windows does allow
//! renaming a running program, so move every name of the old program aside before cargo writes
//! the new one (cargo keeps it under target/<profile>/ and, hard-linked, under build/ or deps/).

use std::path::{Path, PathBuf};

fn main() {
    if std::env::var("CARGO_CFG_WINDOWS").is_err() {
        return;
    }
    let Some(out) = std::env::var_os("OUT_DIR") else { return };
    // OUT_DIR = target/<profile>/build/<pkg>[-<hash>|/<hash>]/out; the profile folder holds `build`.
    let Some(build) = Path::new(&out).ancestors().find(|p| p.file_name().is_some_and(|n| n == "build")) else {
        return;
    };
    let Some(profile) = build.parent() else { return };
    let pkg = std::env::var("CARGO_PKG_NAME").unwrap_or_default();
    let krate = pkg.replace('-', "_");

    let mut names: Vec<PathBuf> = vec![profile.join(format!("{pkg}.exe"))];
    let is_ours = |p: &Path| {
        let n = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        n.starts_with(&krate) && n.ends_with(".exe")
    };
    names.extend(files(&profile.join("deps")).into_iter().filter(|p| is_ours(p)));
    for dir in files(&build.join(&pkg)).into_iter().chain(files(build)) {
        names.extend(files(&dir.join("out")).into_iter().filter(|p| is_ours(p)));
    }

    // Old copies whose program has ended can go; locked ones stay until next time.
    for old in files(profile).into_iter().filter(|p| p.to_string_lossy().ends_with(".exe.old")) {
        let _ = std::fs::remove_file(old);
    }
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    for (i, exe) in names.iter().enumerate() {
        if exe.exists() && std::fs::remove_file(exe).is_err() {
            let moved = std::fs::rename(exe, profile.join(format!("{stamp}-{i}.exe.old"))).is_ok();
            println!("cargo:warning=launcher was running; moved {} aside: {moved}", exe.display());
        }
    }
}

fn files(dir: &Path) -> Vec<PathBuf> {
    std::fs::read_dir(dir).map(|r| r.flatten().map(|e| e.path()).collect()).unwrap_or_default()
}
