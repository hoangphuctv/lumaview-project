use std::io::{Read, Write};
use std::path::PathBuf;
use std::process::Command;
use std::sync::mpsc;

use winit::event_loop::ActiveEventLoop;

use crate::{App, debug_log};

const LATEST_RELEASE_URL: &str =
    "https://api.github.com/repos/hoangphuctv/lumaview-project/releases/latest";
const USER_AGENT: &str = "LumaView-Updater";

pub(crate) const CURRENT_VERSION: &str = env!("CARGO_PKG_VERSION");

#[derive(Clone)]
pub(crate) struct UpdateInfo {
    pub version: String,
    pub release_url: String,
    pub asset_url: Option<String>,
    pub asset_name: Option<String>,
    pub digest: Option<String>,
}

pub(crate) enum CheckResult {
    Available(UpdateInfo),
    UpToDate,
    Failed(String),
}

#[derive(serde::Deserialize)]
struct Release {
    tag_name: String,
    html_url: String,
    #[serde(default)]
    assets: Vec<Asset>,
}

#[derive(serde::Deserialize)]
struct Asset {
    name: String,
    browser_download_url: String,
    #[serde(default)]
    digest: Option<String>,
}

fn check_for_update() -> CheckResult {
    let body = match ureq::get(LATEST_RELEASE_URL)
        .set("User-Agent", USER_AGENT)
        .set("Accept", "application/vnd.github+json")
        .call()
    {
        Ok(response) => match response.into_string() {
            Ok(body) => body,
            Err(error) => return CheckResult::Failed(format!("read release: {error}")),
        },
        Err(error) => return CheckResult::Failed(format!("request release: {error}")),
    };

    let release: Release = match serde_json::from_str(&body) {
        Ok(release) => release,
        Err(error) => return CheckResult::Failed(format!("parse release: {error}")),
    };

    let latest = release.tag_name.trim_start_matches('v');
    if !is_newer(latest, CURRENT_VERSION) {
        return CheckResult::UpToDate;
    }

    // On Windows the installer is a "-setup.exe"; other platforms fall back to
    // the release page since only Windows installers are published.
    let asset = release
        .assets
        .iter()
        .find(|asset| asset.name.ends_with("-setup.exe"));

    CheckResult::Available(UpdateInfo {
        version: latest.to_string(),
        release_url: release.html_url,
        asset_url: asset.map(|asset| asset.browser_download_url.clone()),
        asset_name: asset.map(|asset| asset.name.clone()),
        digest: asset.and_then(|asset| asset.digest.clone()),
    })
}

fn is_newer(latest: &str, current: &str) -> bool {
    match (parse_version(latest), parse_version(current)) {
        (Some(latest), Some(current)) => latest > current,
        _ => false,
    }
}

fn parse_version(version: &str) -> Option<(u64, u64, u64)> {
    let core = version.trim().trim_start_matches('v');
    let mut parts = core.split('.');
    let major = parts.next()?.parse().ok()?;
    let minor = parts.next()?.parse().ok()?;
    let patch = parts.next()?;
    let digits: String = patch.chars().take_while(|c| c.is_ascii_digit()).collect();
    Some((major, minor, digits.parse().ok()?))
}

fn download_installer(info: &UpdateInfo) -> Result<PathBuf, String> {
    let Some(url) = info.asset_url.as_deref() else {
        return Err("no installer asset".to_string());
    };
    if !url.starts_with("https://") {
        return Err(format!("refusing non-https download: {url}"));
    }
    let Some(expected) = info.digest.as_deref().and_then(expected_sha256) else {
        return Err("missing or unsupported asset digest".to_string());
    };

    let name = info
        .asset_name
        .clone()
        .unwrap_or_else(|| "lumaview-update.exe".to_string());
    let path = std::env::temp_dir().join(name);

    let response = ureq::get(url)
        .set("User-Agent", USER_AGENT)
        .call()
        .map_err(|error| format!("download: {error}"))?;

    let mut reader = response.into_reader();
    let mut file = std::fs::File::create(&path).map_err(|error| format!("create temp: {error}"))?;
    let mut hasher = ring::digest::Context::new(&ring::digest::SHA256);
    let mut buffer = [0u8; 64 * 1024];

    loop {
        let read = reader
            .read(&mut buffer)
            .map_err(|error| format!("read download: {error}"))?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
        file.write_all(&buffer[..read])
            .map_err(|error| format!("write download: {error}"))?;
    }

    if hasher.finish().as_ref() != expected.as_slice() {
        let _ = std::fs::remove_file(&path);
        return Err("download checksum mismatch".to_string());
    }

    Ok(path)
}

fn expected_sha256(digest: &str) -> Option<Vec<u8>> {
    let hex = digest.strip_prefix("sha256:")?;
    if hex.len() != 64 {
        return None;
    }

    let mut bytes = Vec::with_capacity(32);
    let (chunks, _) = hex.as_bytes().as_chunks::<2>();
    for chunk in chunks {
        bytes.push(u8::from_str_radix(std::str::from_utf8(chunk).ok()?, 16).ok()?);
    }
    Some(bytes)
}

fn launch_installer(path: &PathBuf) -> Result<(), String> {
    Command::new(path)
        .spawn()
        .map(|_| ())
        .map_err(|error| format!("launch installer: {error}"))
}

fn open_in_browser(url: &str) -> Result<(), String> {
    let mut command = if cfg!(target_os = "windows") {
        let mut command = Command::new("cmd");
        command.args(["/C", "start", "", url]);
        command
    } else if cfg!(target_os = "macos") {
        let mut command = Command::new("open");
        command.arg(url);
        command
    } else {
        let mut command = Command::new("xdg-open");
        command.arg(url);
        command
    };

    command
        .spawn()
        .map(|_| ())
        .map_err(|error| error.to_string())
}

impl App {
    pub(crate) fn start_update_check(&mut self) {
        self.spawn_update_check(false);
    }

    pub(crate) fn force_update_check(&mut self) {
        self.spawn_update_check(true);
    }

    fn spawn_update_check(&mut self, manual: bool) {
        if manual {
            self.manual_update_check = true;
            self.show_toast("Checking for updates...");
        }
        if self.update_rx.is_some() {
            return;
        }

        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let _ = tx.send(check_for_update());
        });
        self.update_rx = Some(rx);
    }

    pub(crate) fn poll_update(&mut self) {
        let Some(rx) = self.update_rx.as_ref() else {
            return;
        };

        let result = match rx.try_recv() {
            Ok(result) => result,
            Err(mpsc::TryRecvError::Empty) => return,
            Err(mpsc::TryRecvError::Disconnected) => {
                self.update_rx = None;
                self.manual_update_check = false;
                return;
            }
        };
        self.update_rx = None;
        let manual = std::mem::take(&mut self.manual_update_check);

        match result {
            CheckResult::Available(info) => {
                if self.verbose {
                    debug_log(format!(
                        "[DEBUG] update available: v{} ({})",
                        info.version, info.release_url
                    ));
                }
                let notice = format!("Update v{} ready - press U", info.version);
                self.update_notice = Some(notice.clone());
                self.update_info = Some(info);
                self.update_window_title();
                if manual {
                    self.show_toast(notice);
                } else if let Some(window) = self.window {
                    window.request_redraw();
                }
            }
            CheckResult::UpToDate => {
                if self.verbose {
                    debug_log(format!(
                        "[DEBUG] update check: up to date (v{CURRENT_VERSION})"
                    ));
                }
                if manual {
                    self.show_toast(format!("Up to date (v{CURRENT_VERSION})"));
                }
            }
            CheckResult::Failed(error) => {
                if self.verbose {
                    debug_log(format!("[DEBUG] update check failed: {error}"));
                }
                if manual {
                    self.show_toast(format!("Update check failed: {error}"));
                }
            }
        }
    }

    pub(crate) fn apply_update(&mut self, event_loop: &ActiveEventLoop) {
        let Some(info) = self.update_info.clone() else {
            return;
        };

        if !cfg!(target_os = "windows") || info.asset_url.is_none() {
            if let Err(error) = open_in_browser(&info.release_url) {
                debug_log(format!("[DEBUG] open release page failed: {error}"));
                self.update_notice = Some("Update: cannot open page".to_string());
                self.update_window_title();
            }
            return;
        }

        self.update_notice = Some(format!("Downloading v{}...", info.version));
        self.update_window_title();

        match download_installer(&info) {
            Ok(path) => match launch_installer(&path) {
                Ok(()) => {
                    self.save_config();
                    event_loop.exit();
                }
                Err(error) => {
                    debug_log(format!("[DEBUG] update launch failed: {error}"));
                    self.update_notice = Some("Update failed - see log".to_string());
                    self.update_window_title();
                }
            },
            Err(error) => {
                debug_log(format!("[DEBUG] update download failed: {error}"));
                self.update_notice = Some("Update failed - opening page".to_string());
                self.update_window_title();
                let _ = open_in_browser(&info.release_url);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn manual_check_reports_up_to_date() {
        let mut app = App::new();
        let (tx, rx) = mpsc::channel();
        app.update_rx = Some(rx);
        app.manual_update_check = true;
        tx.send(CheckResult::UpToDate).unwrap();

        app.poll_update();

        assert!(app.update_rx.is_none());
        assert!(!app.manual_update_check);
        let expected = format!("Up to date (v{CURRENT_VERSION})");
        assert_eq!(app.active_toast(), Some(expected.as_str()));
    }

    #[test]
    fn automatic_check_stays_silent_when_up_to_date() {
        let mut app = App::new();
        let (tx, rx) = mpsc::channel();
        app.update_rx = Some(rx);
        tx.send(CheckResult::UpToDate).unwrap();

        app.poll_update();

        assert!(app.update_rx.is_none());
        assert_eq!(app.active_toast(), None);
    }

    #[test]
    fn manual_check_advertises_available_update() {
        let mut app = App::new();
        let (tx, rx) = mpsc::channel();
        app.update_rx = Some(rx);
        app.manual_update_check = true;
        tx.send(CheckResult::Available(UpdateInfo {
            version: "9.9.9".to_string(),
            release_url: "https://example.test/release".to_string(),
            asset_url: None,
            asset_name: None,
            digest: None,
        }))
        .unwrap();

        app.poll_update();

        assert_eq!(
            app.update_notice.as_deref(),
            Some("Update v9.9.9 ready - press U")
        );
        assert_eq!(
            app.update_info.as_ref().map(|info| info.version.as_str()),
            Some("9.9.9")
        );
        assert_eq!(app.active_toast(), Some("Update v9.9.9 ready - press U"));
    }

    #[test]
    fn manual_check_reports_failure() {
        let mut app = App::new();
        let (tx, rx) = mpsc::channel();
        app.update_rx = Some(rx);
        app.manual_update_check = true;
        tx.send(CheckResult::Failed("network down".to_string()))
            .unwrap();

        app.poll_update();

        assert_eq!(
            app.active_toast(),
            Some("Update check failed: network down")
        );
    }

    #[test]
    fn force_check_marks_inflight_check_manual() {
        let mut app = App::new();
        let (_tx, rx) = mpsc::channel();
        app.update_rx = Some(rx);

        app.force_update_check();

        assert!(app.manual_update_check);
        assert!(app.update_rx.is_some());
        assert_eq!(app.active_toast(), Some("Checking for updates..."));
    }

    #[test]
    fn parses_versions_with_v_prefix() {
        assert_eq!(parse_version("v0.1.8"), Some((0, 1, 8)));
        assert_eq!(parse_version("1.2.3"), Some((1, 2, 3)));
        assert_eq!(parse_version("0.2.0-beta"), Some((0, 2, 0)));
    }

    #[test]
    fn compares_versions() {
        assert!(is_newer("0.1.9", "0.1.8"));
        assert!(is_newer("0.2.0", "0.1.9"));
        assert!(is_newer("1.0.0", "0.9.9"));
        assert!(!is_newer("0.1.8", "0.1.8"));
        assert!(!is_newer("0.1.7", "0.1.8"));
    }

    #[test]
    fn rejects_malformed_versions() {
        assert!(!is_newer("not-a-version", "0.1.8"));
        assert!(!is_newer("0.1.8", ""));
    }

    #[test]
    fn parses_sha256_digest() {
        let bytes = expected_sha256(
            "sha256:000102030405060708090a0b0c0d0e0f101112131415161718191a1b1c1d1e1f",
        )
        .expect("valid digest");
        assert_eq!(bytes.len(), 32);
        assert_eq!(bytes[0], 0x00);
        assert_eq!(bytes[31], 0x1f);

        assert!(expected_sha256("md5:abcdef").is_none());
        assert!(expected_sha256("sha256:xyz").is_none());
        assert!(expected_sha256("sha256:00").is_none());
    }
}
