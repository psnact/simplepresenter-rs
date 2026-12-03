//! Application folders.

use std::path::{Path, PathBuf};

/// Per-user writable data folder (Bibles, songs, services, media, settings).
pub fn data_dir() -> PathBuf {
    directories::ProjectDirs::from("com", "psnact", "SimplePresenter")
        .map(|d| d.data_dir().to_path_buf())
        .unwrap_or_else(|| PathBuf::from("SimplePresenterData"))
}

/// Folder with bundled read-only resources (fonts, default Bibles, logo, remote.html).
pub fn resource_dir() -> PathBuf {
    if let Ok(dir) = std::env::var("SIMPLEPRESENTER_RESOURCES") {
        return PathBuf::from(dir);
    }
    let exe_dir = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|p| p.to_path_buf()))
        .unwrap_or_default();
    for cand in [
        exe_dir.join("resources"),
        exe_dir.join("../Resources/resources"),
        exe_dir.join("../../resources"),
        PathBuf::from("resources"),
    ] {
        if cand.join("Logo.png").is_file() {
            return cand;
        }
    }
    exe_dir.join("resources")
}

pub fn songs_dir() -> PathBuf {
    sub("songs")
}

pub fn services_dir() -> PathBuf {
    let dir = sub("services");
    import_legacy_services(&dir);
    dir
}

fn import_legacy_services(dest: &Path) {
    for src in legacy_service_dirs() {
        if src == dest {
            continue;
        }
        let Ok(entries) = std::fs::read_dir(src) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_file()
                || !path.extension().is_some_and(|e| {
                    e.eq_ignore_ascii_case("spp") || e.eq_ignore_ascii_case("service")
                })
            {
                continue;
            }
            let Some(name) = path.file_name() else {
                continue;
            };
            let target = dest.join(name);
            if !target.exists() {
                let _ = std::fs::copy(&path, &target);
            }
        }
    }
}

fn legacy_service_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Some(exe_dir) = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|p| p.to_path_buf()))
    {
        dirs.push(exe_dir.join("data").join("services"));
    }
    #[cfg(windows)]
    {
        if let Some(appdata) = std::env::var_os("APPDATA") {
            dirs.push(
                PathBuf::from(appdata)
                    .join("SimplePresenter")
                    .join("SimplePresenter")
                    .join("services"),
            );
        }
        dirs.push(PathBuf::from(r"C:\SimplePresenter\data\services"));
    }
    #[cfg(not(windows))]
    {
        if let Some(base) = directories::BaseDirs::new() {
            let data = base.data_dir();
            dirs.push(
                data.join("SimplePresenter")
                    .join("SimplePresenter")
                    .join("services"),
            );
            dirs.push(data.join("SimplePresenter").join("services"));
        }
    }
    dirs.sort();
    dirs.dedup();
    dirs
}

pub fn media_dir() -> PathBuf {
    sub("media")
}

pub fn backgrounds_dir() -> PathBuf {
    sub("backgrounds")
}

fn sub(name: &str) -> PathBuf {
    let p = data_dir().join(name);
    let _ = std::fs::create_dir_all(&p);
    p
}
