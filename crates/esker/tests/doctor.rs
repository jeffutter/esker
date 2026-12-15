#![allow(
    clippy::disallowed_methods,
    clippy::disallowed_macros,
    reason = "the real-browser test gates on ESKER_BROWSER and reports its skip on stderr; there is no adapter in test code"
)]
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

/// The real browser named by `ESKER_BROWSER`, or None with a note on stderr.
fn real_browser() -> Option<PathBuf> {
    let p = std::env::var_os("ESKER_BROWSER").filter(|v| !v.is_empty());
    if p.is_none() {
        eprintln!("ESKER_BROWSER missing: skipping real browser doctor test");
    }
    p.map(PathBuf::from)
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
        let mut c = common::esker();
        c.args(args)
            .env("PATH", self.dir.path())
            .env("HOME", self.dir.path())
            .env_remove("ESKER_BROWSER");
        if let Some(b) = &self.browser {
            c.env("ESKER_BROWSER", b);
        }
        c.output().unwrap()
    }
}

#[test]
fn reports_versions_and_paths_for_every_program() {
    // A fake cannot speak DevTools, so its launch probe fails; the versions are still reported.
    let out = Env::new(true, true, true).run(&["doctor", "--json"]);
    assert_eq!(out.status.code(), Some(1));
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert!(v["problems"][0].as_str().unwrap().contains("launch failed"));
    assert_eq!(v["ffmpeg"]["version"], "ffmpeg version 9.9");
    assert_eq!(v["browser"]["version"], "Fake Browser 1.2");
    assert_eq!(v["tsc"]["version"], "Version 7.7");
    assert_eq!(v["format"]["format"], "json");
    assert!(v["config"]["path"].as_str().unwrap().contains("esker"));
    assert!(v["cache"]["path"].as_str().unwrap().contains("esker"));
}

#[test]
fn text_shows_each_program_and_the_paths() {
    let out = Env::new(true, true, true).run(&["doctor", "--text"]);
    assert_eq!(out.status.code(), Some(1));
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
fn missing_tsc_is_not_a_problem() {
    let out = Env::new(true, true, false).run(&["doctor", "--json"]);
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    // Only the fake browser's launch failure is a problem; tsc is optional.
    assert_eq!(v["problems"].as_array().unwrap().len(), 1);
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(v["tsc"]["found"], false);
}

#[test]
fn browser_that_cannot_launch_is_a_problem_with_its_stderr() {
    let env = Env::new(true, false, true);
    let browser = common::failing_browser(env.dir.path());
    let env = Env {
        browser: Some(browser),
        ..env
    };
    let out = env.run(&["doctor", "--json"]);
    assert_eq!(out.status.code(), Some(1));
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(v["browser"]["found"], true);
    let problem = v["problems"][0].as_str().unwrap();
    assert!(problem.contains("launch failed"), "{problem}");
    assert!(problem.contains("mach port denied"), "{problem}");
}

/// The browser exits as soon as it has written its reason, so the exit and the stderr are ready
/// together; under load the reason must still reach the report every time.
#[test]
fn stderr_of_a_browser_that_exits_at_once_is_never_lost() {
    let env = Env::new(true, false, true);
    // Written once, before the threads: running a script another thread is writing is ETXTBSY.
    let browser = common::failing_browser(env.dir.path());
    let env = Env {
        browser: Some(browser),
        ..env
    };
    std::thread::scope(|s| {
        for _ in 0..8 {
            s.spawn(|| {
                for _ in 0..25 {
                    let out = env.run(&["doctor", "--json"]);
                    let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
                    let problem = v["problems"][0].as_str().unwrap();
                    assert!(problem.contains("mach port denied"), "{problem}");
                }
            });
        }
    });
}

/// The fake browser runs with a PATH that holds only fakes, so its script names `sleep` in full.
fn sleep_program() -> PathBuf {
    let path = std::env::var_os("PATH").unwrap_or_default();
    std::env::split_paths(&path)
        .map(|d| d.join("sleep"))
        .find(|p| p.is_file())
        .expect("sleep on PATH")
}

/// The DevTools line is not the end of what a browser has to say: if connecting then fails, what
/// it writes while dying is the reason.
///
/// The order is fixed by the test, not by timing. The DevTools address is a listener here that
/// drops the connection; only then does the test release the fake browser's second line, which
/// waits for a byte on a FIFO. The wait is not a program the script starts (`sleep`): starting
/// one can take longer than the launch grace period on a busy runner.
#[test]
fn stderr_written_after_a_refused_devtools_url_is_reported() {
    use std::io::Write;
    let env = Env::new(true, false, true);
    let fifo = env.dir.path().join("go");
    assert!(
        std::process::Command::new("mkfifo")
            .arg(&fifo)
            .status()
            .unwrap()
            .success()
    );
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let port = listener.local_addr().unwrap().port();
    let browser = common::browser_script(
        env.dir.path(),
        &format!(
            "echo 'DevTools listening on ws://127.0.0.1:{port}/devtools/browser/x' >&2\nread line < '{}'\necho 'mach port denied' >&2\nexit 1",
            fifo.display()
        ),
    );
    let env = Env {
        browser: Some(browser),
        ..env
    };
    // Open for reading and writing, which does not block on a FIFO: the byte waits in the pipe
    // until the browser reads it.
    let mut go = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(&fifo)
        .unwrap();
    let out = std::thread::scope(|s| {
        s.spawn(|| {
            // Bounded, so that a run that never connects fails on its assertions, not by hanging.
            let give_up = std::time::Instant::now() + std::time::Duration::from_secs(20);
            while std::time::Instant::now() < give_up {
                if let Ok((connection, _)) = listener.accept() {
                    drop(connection);
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
            go.write_all(b"go\n").unwrap();
        });
        env.run(&["doctor", "--json"])
    });
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    let problem = v["problems"][0].as_str().unwrap();
    assert!(problem.contains("cannot connect to it"), "{problem}");
    assert!(problem.contains("mach port denied"), "{problem}");
}

/// A process the browser started can keep stderr open after the browser is gone; that must not
/// hold the report until the launch times out. The bytes that are not UTF-8 must not lose it.
#[test]
fn a_child_of_the_browser_holding_stderr_does_not_delay_the_report() {
    let env = Env::new(true, false, true);
    let browser = common::browser_script(
        env.dir.path(),
        &format!(
            "printf '\\377 mach port denied\\n' >&2\n'{}' 30 >/dev/null &\nexit 1",
            sleep_program().display()
        ),
    );
    let env = Env {
        browser: Some(browser),
        ..env
    };
    let started = std::time::Instant::now();
    let out = env.run(&["doctor", "--json"]);
    let took = started.elapsed();
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    let problem = v["problems"][0].as_str().unwrap();
    assert!(problem.contains("mach port denied"), "{problem}");
    assert!(
        took < std::time::Duration::from_secs(8),
        "{took:?}: {problem}"
    );
}

#[test]
fn working_browser_launches_and_doctor_exits_0() {
    let Some(browser) = real_browser() else {
        return;
    };
    let dir = tempfile::tempdir().unwrap();
    fake(dir.path(), "ffmpeg", "ffmpeg version 9.9");
    let out = common::esker()
        .args(["doctor", "--json"])
        .env("PATH", dir.path())
        .env("HOME", dir.path())
        .env("ESKER_BROWSER", browser)
        .output()
        .unwrap();
    assert_eq!(
        out.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&out.stdout)
    );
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
        super::common::esker()
            .args(args)
            .env("PATH", bin.path())
            .env("HOME", home)
            .env_remove("ESKER_BROWSER")
            .env_remove("ESKER_CACHE")
            .env_remove("XDG_CACHE_HOME")
            .env("ESKER_BROWSER_URL", url)
            .env("ESKER_BROWSER_SHA256", sha)
            .output()
            .unwrap()
    }

    fn cache(home: &Path) -> PathBuf {
        home.join(".cache/esker/browser")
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

        // The installed fake cannot speak DevTools, so doctor exits 1 on its launch probe; what
        // this test pins is that the install happened and found the browser.
        let out = run(home.path(), &url, &sha, &["doctor", "--install"]);
        let err = String::from_utf8_lossy(&out.stderr);
        assert!(err.contains("installed"), "{err}");
        assert_eq!(hits.load(std::sync::atomic::Ordering::SeqCst), 1);

        let out = run(home.path(), &url, &sha, &["doctor", "--json"]);
        let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
        assert_eq!(v["browser"]["version"], "Fake Chrome 156");

        let out = run(home.path(), &url, &sha, &["doctor", "--install"]);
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
        let out = super::common::esker()
            .args(["doctor", "--install"])
            .env("HOME", home.path())
            .env("ESKER_BROWSER_URL", "http://127.0.0.1:1/x.zip")
            .env_remove("ESKER_BROWSER_SHA256")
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
