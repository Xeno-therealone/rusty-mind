//! Update checks against this app's GitHub releases.

use serde::Deserialize;
use std::time::Duration;

const REPO: &str = "Xeno-therealone/rusty-mind";

/// The version this build was compiled as.
pub const CURRENT: &str = env!("CARGO_PKG_VERSION");

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UpdateStatus {
    Idle,
    Checking,
    UpToDate,
    /// The repository exists but nothing has been released yet.
    NoReleases,
    /// A newer release exists; the URL is its GitHub page.
    Available { version: String, url: String },
    Error(String),
}

#[derive(Deserialize)]
struct Release {
    tag_name: String,
    html_url: String,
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
        UpdateStatus::Available {
            version: latest,
            url: release.html_url,
        }
    } else {
        UpdateStatus::UpToDate
    }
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
