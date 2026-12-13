//! Integration tests run the real binary against fake tools written for the purpose.
mod common;

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Output;
use tempfile::TempDir;

fn fake(dir: &Path, name: &str, version: &str) -> PathBuf {
    let p = dir.join(name);
    std::fs::write(&p, format!("#!/bin/sh\necho '{version}'\n")).unwrap();
    std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
    p
}

struct Env {
    dir: TempDir,
    browser: Option<PathBuf>,
}

impl Env {
    fn new(ffmpeg: bool, browser: bool, tsc: bool) -> Self {
        let dir = tempfile::tempdir().unwrap();
        if ffmpeg {
            fake(dir.path(), "ffmpeg", "ffmpeg version 9.9");
        }
        if tsc {
            fake(dir.path(), "tsc", "Version 7.7");
        }
        let browser = browser.then(|| fake(dir.path(), "browser", "Fake Browser 1.2"));
        Env { dir, browser }
    }

    fn run(&self, args: &[&str]) -> Output {
        let mut c = common::explainer();
        c.args(args)
            .env("PATH", self.dir.path())
            .env("HOME", self.dir.path())
            .env_remove("EXPLAINER_BROWSER");
        if let Some(b) = &self.browser {
            c.env("EXPLAINER_BROWSER", b);
        }
        c.output().unwrap()
    }
}

#[test]
fn all_found_exits_0_and_reports_versions() {
    let out = Env::new(true, true, true).run(&["doctor", "--json"]);
    assert_eq!(out.status.code(), Some(0));
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert!(v.get("ok").is_none() && v.get("problems").is_none());
    assert_eq!(v["ffmpeg"]["version"], "ffmpeg version 9.9");
    assert_eq!(v["browser"]["version"], "Fake Browser 1.2");
    assert_eq!(v["tsc"]["version"], "Version 7.7");
    assert_eq!(v["format"]["format"], "json");
    assert!(v["config"]["path"].as_str().unwrap().contains("explainer"));
    assert!(v["cache"]["path"].as_str().unwrap().contains("explainer"));
}

#[test]
fn text_shows_each_program_and_the_paths() {
    let out = Env::new(true, true, true).run(&["doctor", "--text"]);
    assert_eq!(out.status.code(), Some(0));
    let t = String::from_utf8_lossy(&out.stdout);
    for prefix in [
        "format: text",
        "config: ",
        "cache: ",
        "ffmpeg: {",
        "browser: {",
        "tsc: {",
    ] {
        assert!(t.contains(prefix), "{prefix} missing from {t}");
    }
    assert!(t.ends_with('\n'));
}

#[test]
fn missing_browser_exits_1() {
    let out = Env::new(true, false, true).run(&["doctor", "--json"]);
    assert_eq!(out.status.code(), Some(1));
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(v["browser"]["found"], false);
    assert!(v["problems"][0].as_str().unwrap().starts_with("browser:"));
}

#[test]
fn missing_ffmpeg_exits_1() {
    let out = Env::new(false, true, true).run(&["doctor", "--text"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&out.stdout).contains("problem: ffmpeg:"));
}

#[test]
fn missing_tsc_exits_0() {
    let out = Env::new(true, true, false).run(&["doctor", "--json"]);
    assert_eq!(out.status.code(), Some(0));
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(v["tsc"]["found"], false);
}

#[test]
fn bad_usage_exits_2() {
    let out = Env::new(true, true, true).run(&["doctor", "--bogus"]);
    assert_eq!(out.status.code(), Some(2));
}

#[cfg(target_os = "macos")]
mod install {
    use super::*;
    use sha2::{Digest, Sha256};
    use std::io::{Read, Write};
    use std::net::TcpListener;

    fn platform() -> &'static str {
        if cfg!(target_arch = "aarch64") {
            "mac-arm64"
        } else {
            "mac-x64"
        }
    }

    /// A zip laid out like Chrome for Testing's, holding a fake browser script.
    fn fake_zip() -> Vec<u8> {
        let mut w = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        let opts = zip::write::SimpleFileOptions::default().unix_permissions(0o755);
        w.start_file(
            format!("chrome-headless-shell-{}/chrome-headless-shell", platform()),
            opts,
        )
        .unwrap();
        w.write_all(b"#!/bin/sh\necho 'Fake Chrome 156'\n").unwrap();
        w.finish().unwrap().into_inner()
    }

    /// Serve `body` to every request on 127.0.0.1; returns the URL and a request counter.
    fn serve(body: Vec<u8>) -> (String, std::sync::Arc<std::sync::atomic::AtomicUsize>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/browser.zip", listener.local_addr().unwrap());
        let hits = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let counter = hits.clone();
        std::thread::spawn(move || {
            for mut conn in listener.incoming().flatten() {
                let mut req = [0u8; 4096];
                let _ = conn.read(&mut req);
                counter.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                let head = format!(
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                );
                let _ = conn.write_all(head.as_bytes());
                let _ = conn.write_all(&body);
            }
        });
        (url, hits)
    }

    fn run(home: &Path, url: &str, sha: &str, args: &[&str]) -> Output {
        let bin = tempfile::tempdir().unwrap();
        fake(bin.path(), "ffmpeg", "ffmpeg version 9.9");
        super::common::explainer()
            .args(args)
            .env("PATH", bin.path())
            .env("HOME", home)
            .env_remove("EXPLAINER_BROWSER")
            .env_remove("EXPLAINER_CACHE")
            .env_remove("XDG_CACHE_HOME")
            .env("EXPLAINER_BROWSER_URL", url)
            .env("EXPLAINER_BROWSER_SHA256", sha)
            .output()
            .unwrap()
    }

    fn cache(home: &Path) -> PathBuf {
        home.join(".cache/explainer/browser")
    }

    #[test]
    fn checksum_mismatch_is_unavailable_and_installs_nothing() {
        let home = tempfile::tempdir().unwrap();
        let (url, _) = serve(fake_zip());
        let out = run(home.path(), &url, &"0".repeat(64), &["doctor", "--install"]);
        assert_eq!(out.status.code(), Some(6));
        assert!(String::from_utf8_lossy(&out.stderr).contains("checksum mismatch"));
        let left: Vec<_> = std::fs::read_dir(cache(home.path()))
            .map(|d| d.flatten().collect())
            .unwrap_or_default();
        assert!(left.is_empty(), "left behind: {left:?}");
    }

    #[test]
    fn install_succeeds_then_doctor_finds_the_browser_and_rerun_is_a_noop() {
        let home = tempfile::tempdir().unwrap();
        let zip = fake_zip();
        let sha = format!("{:x}", Sha256::digest(&zip));
        let (url, hits) = serve(zip);

        let out = run(home.path(), &url, &sha, &["doctor", "--install"]);
        assert_eq!(
            out.status.code(),
            Some(0),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        assert_eq!(hits.load(std::sync::atomic::Ordering::SeqCst), 1);

        let out = run(home.path(), &url, &sha, &["doctor", "--json"]);
        let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
        assert_eq!(v["browser"]["version"], "Fake Chrome 156");

        let out = run(home.path(), &url, &sha, &["doctor", "--install"]);
        assert_eq!(out.status.code(), Some(0));
        assert!(String::from_utf8_lossy(&out.stderr).contains("already installed"));
        assert_eq!(
            hits.load(std::sync::atomic::Ordering::SeqCst),
            1,
            "rerun must not download"
        );
    }

    #[test]
    fn url_without_checksum_is_refused() {
        let home = tempfile::tempdir().unwrap();
        let out = super::common::explainer()
            .args(["doctor", "--install"])
            .env("HOME", home.path())
            .env("EXPLAINER_BROWSER_URL", "http://127.0.0.1:1/x.zip")
            .env_remove("EXPLAINER_BROWSER_SHA256")
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(6));
    }
}

#[test]
fn unrunnable_tool_is_a_finding() {
    let env = Env::new(true, true, true);
    std::fs::write(env.dir.path().join("ffmpeg"), "#!/nonexistent/interp\n").unwrap();
    let out = env.run(&["doctor", "--json"]);
    assert_eq!(out.status.code(), Some(1));
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert!(
        v["problems"][0]
            .as_str()
            .unwrap()
            .contains("ffmpeg was found but cannot run")
    );
}
