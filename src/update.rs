//! In-app update checks and downloads backed by the latest GitHub release.

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver};
use ureq::ResponseExt;

pub const LATEST_RELEASE: &str = "https://github.com/psnact/simplepresenter-rs/releases/latest";
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

#[derive(Clone, Debug, PartialEq)]
pub struct Release {
    pub version: String,
    pub download_url: String,
    pub release_url: String,
    pub asset_name: String,
}

/// `Ok(Some)` when a newer version is published, `Ok(None)` when up to date.
pub type Outcome = Result<Option<Release>, String>;

pub enum DownloadEvent {
    Progress { done: u64, total: u64 },
    Finished(Result<PathBuf, String>),
}

#[allow(dead_code)]
pub enum OpenedUpdate {
    WindowsInstaller,
    MacDownload,
}

fn version_parts(v: &str) -> Vec<u64> {
    v.trim()
        .trim_start_matches(['v', 'V'])
        .split('.')
        .map(|p| {
            p.chars()
                .take_while(char::is_ascii_digit)
                .collect::<String>()
                .parse()
                .unwrap_or(0)
        })
        .collect()
}

pub fn is_newer(latest: &str, current: &str) -> bool {
    let (a, b) = (version_parts(latest), version_parts(current));
    let n = a.len().max(b.len());
    let at = |v: &[u64], i: usize| v.get(i).copied().unwrap_or(0);
    (0..n)
        .map(|i| at(&a, i).cmp(&at(&b, i)))
        .find(|o| o.is_ne())
        == Some(std::cmp::Ordering::Greater)
}

fn release_asset_name(os: &str) -> Option<&'static str> {
    match os {
        "windows" => Some("SimplePresenter-Setup.exe"),
        "macos" => Some("SimplePresenter-macos-universal.zip"),
        _ => None,
    }
}

fn current_os() -> &'static str {
    #[cfg(windows)]
    {
        "windows"
    }
    #[cfg(target_os = "macos")]
    {
        "macos"
    }
    #[cfg(all(not(windows), not(target_os = "macos")))]
    {
        "other"
    }
}

fn parse_release_uri(uri: &str, current: &str, os: &str) -> Outcome {
    let tag = uri
        .split("/releases/tag/")
        .nth(1)
        .map(|v| v.trim_end_matches('/').trim().to_string())
        .filter(|v| !v.is_empty())
        .ok_or_else(|| "Could not determine the latest release version".to_string())?;
    let version = tag.trim_start_matches(['v', 'V']).to_string();
    if !is_newer(&version, current) {
        return Ok(None);
    }
    let Some(asset) = release_asset_name(os) else {
        return Err("In-app updates are available on Windows and macOS".into());
    };
    let download_base = uri.replace("/releases/tag/", "/releases/download/");
    Ok(Some(Release {
        version,
        download_url: format!("{download_base}/{asset}"),
        release_url: uri.to_string(),
        asset_name: asset.into(),
    }))
}

fn user_agent() -> String {
    format!("SimplePresenter/{VERSION}")
}

/// Follow GitHub's latest-release redirect in the background. This avoids the
/// rate-limited GitHub API and uses deterministic release asset URLs.
pub fn check(ctx: egui::Context) -> Receiver<Outcome> {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let result = ureq::head(LATEST_RELEASE)
            .header("User-Agent", &user_agent())
            .call()
            .map_err(|e| e.to_string())
            .and_then(|r| parse_release_uri(&r.get_uri().to_string(), VERSION, current_os()));
        let _ = tx.send(result);
        ctx.request_repaint();
    });
    rx
}

/// Download the release asset to the app's private updates folder.
pub fn download(release: Release, ctx: egui::Context) -> Receiver<DownloadEvent> {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let progress = |done, total| {
            let _ = tx.send(DownloadEvent::Progress { done, total });
            ctx.request_repaint();
        };
        let result = (|| -> Result<PathBuf, String> {
            let dir = crate::paths::data_dir().join("updates");
            if dir.exists() {
                std::fs::remove_dir_all(&dir)
                    .map_err(|e| format!("Could not clear the updates folder: {e}"))?;
            }
            std::fs::create_dir_all(&dir)
                .map_err(|e| format!("Could not create the updates folder: {e}"))?;
            let path = dir.join(&release.asset_name);
            let mut response = ureq::get(&release.download_url)
                .header("Accept", "application/octet-stream")
                .header("User-Agent", &user_agent())
                .call()
                .map_err(|e| format!("Could not download the update: {e}"))?;
            let total = response
                .headers()
                .get("Content-Length")
                .and_then(|v| v.to_str().ok())
                .and_then(|v| v.parse::<u64>().ok())
                .unwrap_or(0);
            let mut reader = response.body_mut().as_reader();
            let mut file = std::fs::File::create(&path)
                .map_err(|e| format!("Could not save the update: {e}"))?;
            let mut buf = [0u8; 64 * 1024];
            let mut done = 0u64;
            let mut last_report = 0u64;
            progress(0, total);
            loop {
                let n = reader
                    .read(&mut buf)
                    .map_err(|e| format!("The update download was interrupted: {e}"))?;
                if n == 0 {
                    break;
                }
                file.write_all(&buf[..n])
                    .map_err(|e| format!("Could not write the update: {e}"))?;
                done += n as u64;
                if done - last_report >= 512 * 1024 || done == total {
                    progress(done, total);
                    last_report = done;
                }
            }
            file.flush()
                .map_err(|e| format!("Could not finish writing the update: {e}"))?;
            if total != 0 && done != total {
                return Err("The update download was incomplete".into());
            }
            progress(done, total);
            Ok(path)
        })();
        let _ = tx.send(DownloadEvent::Finished(result));
        ctx.request_repaint();
    });
    rx
}

/// Launch the downloaded Windows installer, or extract/reveal the macOS app archive.
pub fn open_downloaded(path: &Path) -> Result<OpenedUpdate, String> {
    #[cfg(windows)]
    {
        std::process::Command::new(path)
            .spawn()
            .map_err(|e| format!("Could not start the installer: {e}"))?;
        return Ok(OpenedUpdate::WindowsInstaller);
    }
    #[cfg(target_os = "macos")]
    {
        let extract = path
            .parent()
            .unwrap_or_else(|| Path::new("."))
            .join("extracted");
        let _ = std::fs::remove_dir_all(&extract);
        let extracted = std::fs::create_dir_all(&extract).is_ok()
            && std::process::Command::new("ditto")
                .arg("-x")
                .arg("-k")
                .arg(path)
                .arg(&extract)
                .status()
                .is_ok_and(|s| s.success());
        let app = extract.join("SimplePresenter.app");
        let result = if extracted && app.exists() {
            std::process::Command::new("open")
                .arg("-R")
                .arg(&app)
                .spawn()
        } else {
            std::process::Command::new("open").arg(path).spawn()
        };
        result.map_err(|e| format!("Could not open the downloaded update: {e}"))?;
        return Ok(OpenedUpdate::MacDownload);
    }
    #[cfg(all(not(windows), not(target_os = "macos")))]
    {
        let _ = path;
        Err("In-app update installation is available on Windows and macOS".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const URI: &str = "https://github.com/psnact/simplepresenter-rs/releases/tag/v3.0.0";

    #[test]
    fn versions() {
        assert!(is_newer("1.0.1", "1.0.0"));
        assert!(is_newer("2.1", "2.0.9"));
        assert!(!is_newer("1.0.1", "2.0.0"));
        assert!(!is_newer("2.0.0", "2.0"));
    }

    #[test]
    fn release_assets() {
        assert_eq!(
            parse_release_uri(URI, "2.0.0", "windows"),
            Ok(Some(Release {
                version: "3.0.0".into(),
                download_url: "https://github.com/psnact/simplepresenter-rs/releases/download/v3.0.0/SimplePresenter-Setup.exe".into(),
                release_url: URI.into(),
                asset_name: "SimplePresenter-Setup.exe".into()
            }))
        );
        assert_eq!(
            parse_release_uri(URI, "2.0.0", "macos")
                .unwrap()
                .unwrap()
                .asset_name,
            "SimplePresenter-macos-universal.zip"
        );
        assert_eq!(parse_release_uri(URI, "3.0.0", "windows"), Ok(None));
        assert!(parse_release_uri("https://github.com/x/y/releases", "2.0.0", "windows").is_err());
        assert!(parse_release_uri(URI, "2.0.0", "other").is_err());
    }
}
