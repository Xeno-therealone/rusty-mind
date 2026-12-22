//! Update checks against this app's GitHub releases.

use serde::Deserialize;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::Duration;

const REPO: &str = "Xeno-therealone/rusty-mind";

/// A downloaded installer is never this big; refuse anything larger.
const MAX_INSTALLER_BYTES: u64 = 200 * 1024 * 1024;

/// The version this build was compiled as.
pub const CURRENT: &str = env!("CARGO_PKG_VERSION");

/// The installer attached to a release.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Download {
    pub version: String,
    pub url: String,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UpdateStatus {
    Idle,
    Checking,
    UpToDate,
    /// The repository exists but nothing has been released yet.
    NoReleases,
    /// A newer release exists. `download` is `None` when it carries no installer.
    Available {
        version: String,
        page: String,
        download: Option<Download>,
    },
    Downloading {
        version: String,
    },
    Error(String),
}

#[derive(Deserialize)]
struct Release {
    tag_name: String,
    html_url: String,
    #[serde(default)]
    assets: Vec<Asset>,
}

#[derive(Deserialize)]
struct Asset {
    name: String,
    browser_download_url: String,
}

/// Fetches the latest release. Blocking; call it off the UI thread.
pub fn check() -> UpdateStatus {
    let url = format!("https://api.github.com/repos/{REPO}/releases/latest");

    let request = ureq::get(&url)
        .set("User-Agent", "RustyMind-updater")
        .set("Accept", "application/vnd.github+json")
        .timeout(Duration::from_secs(10));

    let response = match request.call() {
        Ok(response) => response,
        Err(ureq::Error::Status(404, _)) => return UpdateStatus::NoReleases,
        Err(ureq::Error::Status(code, _)) => {
            return UpdateStatus::Error(format!("GitHub answered with HTTP {code}"));
        }
        Err(ureq::Error::Transport(err)) => {
            return UpdateStatus::Error(format!("No connection: {err}"));
        }
    };

    let release: Release = match serde_json::from_reader(response.into_reader()) {
        Ok(release) => release,
        Err(_) => return UpdateStatus::Error("Unexpected reply from GitHub".to_owned()),
    };

    let latest = release.tag_name.trim_start_matches('v').to_owned();

    if is_newer(&latest, CURRENT) {
        let download = release
            .assets
            .into_iter()
            .find(|asset| {
                let name = asset.name.to_ascii_lowercase();
                name.starts_with("rustymind-setup") && name.ends_with(".exe")
            })
            .map(|asset| Download {
                version: latest.clone(),
                url: asset.browser_download_url,
                name: asset.name,
            });

        UpdateStatus::Available {
            version: latest,
            page: release.html_url,
            download,
        }
    } else {
        UpdateStatus::UpToDate
    }
}

/// Saves an installer into `dir`, returning its path. Blocking; call it off
/// the UI thread.
pub fn download(installer: &Download, dir: &Path) -> Result<PathBuf, String> {
    let request = ureq::get(&installer.url)
        .set("User-Agent", "RustyMind-updater")
        .timeout(Duration::from_secs(120));

    let response = request
        .call()
        .map_err(|err| format!("Download failed: {err}"))?;

    // The name comes from the release; keep it to a bare file name so a
    // crafted release cannot steer the write anywhere else.
    let safe: String = installer
        .name
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
        .collect();

    if !safe.ends_with(".exe") || safe.starts_with('.') {
        return Err("The release's installer has an unexpected name.".into());
    }

    std::fs::create_dir_all(dir).map_err(|err| format!("Could not prepare a download folder: {err}"))?;

    let path = dir.join(safe);
    let mut file = std::fs::File::create(&path)
        .map_err(|err| format!("Could not write the installer: {err}"))?;

    let copied = std::io::copy(
        &mut response.into_reader().take(MAX_INSTALLER_BYTES + 1),
        &mut file,
    )
    .map_err(|err| format!("Download interrupted: {err}"))?;

    if copied == 0 {
        return Err("The download was empty.".into());
    }

    if copied > MAX_INSTALLER_BYTES {
        let _ = std::fs::remove_file(&path);
        return Err("The installer was far larger than expected.".into());
    }

    Ok(path)
}

/// Runs the installer and leaves, so it can replace the running exe.
pub fn run_installer(path: &Path) -> Result<(), String> {
    use std::os::windows::process::CommandExt;

    const DETACHED_PROCESS: u32 = 0x0000_0008;
    const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;

    std::process::Command::new(path)
        // No /NORESTART: the installer's [Run] entry relaunches the app,
        // so the user lands back in RustyMind on the new version.
        .args(["/SILENT", "/CLOSEAPPLICATIONS"])
        .creation_flags(DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP)
        .spawn()
        .map(|_| ())
        .map_err(|err| format!("Could not start the installer: {err}"))
}

/// True when `candidate` is a strictly higher dotted numeric version.
fn is_newer(candidate: &str, current: &str) -> bool {
    fn parts(version: &str) -> Vec<u64> {
        version
            .split(['.', '-', '+'])
            .map_while(|part| part.parse::<u64>().ok())
            .collect()
    }

    let (a, b) = (parts(candidate), parts(current));

    for i in 0..a.len().max(b.len()) {
        let x = a.get(i).copied().unwrap_or(0);
        let y = b.get(i).copied().unwrap_or(0);

        if x != y {
            return x > y;
        }
    }

    false
}

/// Opens a release page in the default browser.
pub fn open_in_browser(url: &str) {
    #[cfg(windows)]
    {
        use windows_sys::Win32::UI::Shell::ShellExecuteW;
        use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

        let to_wide = |s: &str| -> Vec<u16> {
            s.encode_utf16().chain(std::iter::once(0)).collect()
        };

        let url = to_wide(url);
        let verb = to_wide("open");

        // SAFETY: both strings are NUL-terminated and outlive the call.
        unsafe {
            ShellExecuteW(
                std::ptr::null_mut(),
                verb.as_ptr(),
                url.as_ptr(),
                std::ptr::null(),
                std::ptr::null(),
                SW_SHOWNORMAL,
            );
        }
    }

    #[cfg(not(windows))]
    {
        let _ = std::process::Command::new("xdg-open").arg(url).spawn();
    }
}

#[cfg(test)]
mod tests {
    use super::is_newer;

    #[test]
    fn compares_versions() {
        assert!(is_newer("0.2.0", "0.1.0"));
        assert!(is_newer("1.0", "0.9.9"));
        assert!(!is_newer("0.1.0", "0.1.0"));
        assert!(!is_newer("0.1", "0.1.0"));
        assert!(!is_newer("0.0.9", "0.1.0"));
        assert!(!is_newer("0.1.0-beta.2", "0.1.0"));
    }
}
