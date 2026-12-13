//! `doctor --install`: download the pinned chrome-headless-shell (Chrome for Testing) into the
//! user's cache. Nix users never reach this; the flake wraps a browser and sets EXPLAINER_BROWSER.
//!
//! The pinned zip's sha256 is compiled in and checked before anything is extracted. The download
//! is made by this process, which does not set `com.apple.quarantine`, so no quarantine handling
//! is needed (a browser-downloaded copy hangs on first launch; see PLAN-explainer-maker.md).
//!
//! EXPLAINER_BROWSER_URL and EXPLAINER_BROWSER_SHA256 replace the source for a mirror or an
//! air-gapped copy; both must be set together.

use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

/// The result of `install`.
pub struct Installed {
    pub path: PathBuf,
    /// `None` when the browser was already there.
    pub downloaded_from: Option<String>,
}

pub const BROWSER_VERSION: &str = "156.0.8078.4";

struct Source {
    platform: &'static str,
    sha256: &'static str,
}

const SOURCES: &[Source] = &[
    Source {
        platform: "mac-arm64",
        sha256: "94e4337b70cbc5638f0935fbc46b9f242bc7416f657e3fbe924baf348404b53d",
    },
    Source {
        platform: "mac-x64",
        sha256: "8a9e4a32ba5b1a796f8b16d01896e355cf6662544d9743296394fd999d782331",
    },
];

fn platform() -> Result<&'static str, String> {
    match (std::env::consts::OS, std::env::consts::ARCH) {
        ("macos", "aarch64") => Ok("mac-arm64"),
        ("macos", "x86_64") => Ok("mac-x64"),
        (os, arch) => Err(format!(
            "no browser download for {os}/{arch}; set EXPLAINER_BROWSER to a chrome-headless-shell {BROWSER_VERSION}"
        )),
    }
}

/// `~/Library/Caches/explainer/browser/<version>`; HOME is required.
fn install_dir() -> Option<PathBuf> {
    let home = std::env::var_os("HOME").filter(|h| !h.is_empty())?;
    Some(
        PathBuf::from(home)
            .join("Library/Caches/explainer/browser")
            .join(BROWSER_VERSION),
    )
}

fn binary_in(dir: &Path, platform: &str) -> PathBuf {
    dir.join(format!(
        "chrome-headless-shell-{platform}/chrome-headless-shell"
    ))
}

/// Where a previous `doctor --install` left the browser, if it is there and runnable.
pub fn installed_browser() -> Option<PathBuf> {
    let p = binary_in(&install_dir()?, platform().ok()?);
    crate::doctor::is_executable(&p).then_some(p)
}

fn download(url: &str, want_sha256: &str, dest: &Path) -> Result<(), String> {
    let mut resp = reqwest::blocking::get(url)
        .and_then(|r| r.error_for_status())
        .map_err(|e| format!("download of {url} failed: {e}"))?;
    let mut out = std::fs::File::create(dest).map_err(|e| format!("cannot write zip: {e}"))?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 1 << 16];
    loop {
        let n = resp
            .read(&mut buf)
            .map_err(|e| format!("download of {url} failed: {e}"))?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
        out.write_all(&buf[..n])
            .map_err(|e| format!("cannot write zip: {e}"))?;
    }
    let got = format!("{:x}", hasher.finalize());
    if !got.eq_ignore_ascii_case(want_sha256) {
        return Err(format!(
            "checksum mismatch for {url}: expected sha256 {want_sha256}, got {got}; nothing was installed"
        ));
    }
    Ok(())
}

/// Install the pinned browser unless it is already there. Returns the browser path and the URL
/// it was downloaded from, if a download happened. Extraction goes to a sibling `.partial` directory and is renamed into
/// place, so an interrupted install never looks installed.
pub fn install() -> Result<Installed, String> {
    let platform = platform()?;
    let dir = install_dir().ok_or("HOME is not set; cannot choose an install directory")?;
    let bin = binary_in(&dir, platform);
    if crate::doctor::is_executable(&bin) {
        return Ok(Installed {
            path: bin,
            downloaded_from: None,
        });
    }

    let override_url = std::env::var("EXPLAINER_BROWSER_URL")
        .ok()
        .filter(|v| !v.is_empty());
    let override_sha = std::env::var("EXPLAINER_BROWSER_SHA256")
        .ok()
        .filter(|v| !v.is_empty());
    let (url, sha256) = match (override_url, override_sha) {
        (Some(u), Some(s)) => (u, s),
        (None, None) => {
            let src = SOURCES
                .iter()
                .find(|s| s.platform == platform)
                .ok_or_else(|| format!("no pinned checksum for {platform}"))?;
            (
                format!(
                    "https://storage.googleapis.com/chrome-for-testing-public/{BROWSER_VERSION}/{platform}/chrome-headless-shell-{platform}.zip"
                ),
                src.sha256.to_owned(),
            )
        }
        _ => {
            return Err(
                "EXPLAINER_BROWSER_URL and EXPLAINER_BROWSER_SHA256 must be set together".into(),
            );
        }
    };

    let parent = dir.parent().expect("install dir has a parent");
    std::fs::create_dir_all(parent)
        .map_err(|e| format!("cannot create {}: {e}", parent.display()))?;
    let partial = parent.join(format!("{BROWSER_VERSION}.partial"));
    let _ = std::fs::remove_dir_all(&partial);
    std::fs::create_dir_all(&partial)
        .map_err(|e| format!("cannot create {}: {e}", partial.display()))?;

    let result = (|| {
        let zip_path = partial.join("browser.zip");
        download(&url, &sha256, &zip_path)?;
        let file = std::fs::File::open(&zip_path).map_err(|e| e.to_string())?;
        let mut archive = zip::ZipArchive::new(file).map_err(|e| format!("bad zip: {e}"))?;
        archive
            .extract(partial.join("x"))
            .map_err(|e| format!("cannot extract zip: {e}"))?;
        std::fs::remove_file(&zip_path).map_err(|e| e.to_string())?;
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::rename(partial.join("x"), &dir).map_err(|e| format!("cannot move into place: {e}"))
    })();
    let _ = std::fs::remove_dir_all(&partial);
    result?;

    if !crate::doctor::is_executable(&bin) {
        return Err(format!(
            "the zip did not contain an executable at {}",
            bin.display()
        ));
    }
    Ok(Installed {
        path: bin,
        downloaded_from: Some(url),
    })
}
