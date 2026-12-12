//! Integration tests run the real binary against fake tools written for the purpose.
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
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
        let mut c = Command::new(env!("CARGO_BIN_EXE_explainer"));
        c.args(args)
            .env("PATH", self.dir.path())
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
    assert_eq!(v["ok"], true);
    assert_eq!(v["tools"][0]["version"], "ffmpeg version 9.9");
    assert_eq!(v["tools"][1]["version"], "Fake Browser 1.2");
    assert_eq!(v["tools"][2]["version"], "Version 7.7");
}

#[test]
fn missing_browser_exits_1() {
    let out = Env::new(true, false, true).run(&["doctor"]);
    assert_eq!(out.status.code(), Some(1));
}

#[test]
fn missing_ffmpeg_exits_1() {
    let out = Env::new(false, true, true).run(&["doctor"]);
    assert_eq!(out.status.code(), Some(1));
}

#[test]
fn missing_tsc_exits_0() {
    let out = Env::new(true, true, false).run(&["doctor", "--json"]);
    assert_eq!(out.status.code(), Some(0));
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(v["tools"][2]["found"], false);
}

#[test]
fn bad_usage_exits_2() {
    let out = Env::new(true, true, true).run(&["doctor", "--bogus"]);
    assert_eq!(out.status.code(), Some(2));
}

#[test]
fn install_is_not_implemented_exits_3() {
    let out = Env::new(true, true, true).run(&["doctor", "--install"]);
    assert_eq!(out.status.code(), Some(3));
}

#[test]
fn unrunnable_tool_exits_3() {
    let env = Env::new(true, true, true);
    std::fs::write(env.dir.path().join("ffmpeg"), "#!/nonexistent/interp\n").unwrap();
    let out = env.run(&["doctor"]);
    assert_eq!(out.status.code(), Some(3));
}
