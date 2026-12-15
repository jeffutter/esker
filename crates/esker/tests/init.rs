#![allow(
    clippy::disallowed_methods,
    clippy::disallowed_macros,
    reason = "tests gate on ESKER_BROWSER/ffmpeg from the environment and report skips on stderr; there is no adapter in test code"
)]
//! Runs the real binary: `init`, then `check`, `voice --dry-run`, and (with a browser and
//! ffmpeg) `render`, `verify` and `layout` on what it wrote.
mod common;

use std::path::{Path, PathBuf};
use std::process::Command;

fn bin() -> Command {
    common::esker()
}

fn init(tmp: &Path) -> PathBuf {
    init_with(tmp, &[])
}

fn init_with(tmp: &Path, flags: &[&str]) -> PathBuf {
    let dir = tmp.join("proj");
    let out = bin().arg("init").arg(&dir).args(flags).output().unwrap();
    assert_eq!(
        out.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    dir
}

fn on_path(tool: &str) -> bool {
    Command::new(tool)
        .arg("-version")
        .output()
        .is_ok_and(|o| o.status.success())
}

/// `check` exits 0 with no findings, with `path_env` as `PATH`.
fn assert_check_is_clean(dir: &Path, path_env: &std::ffi::OsStr) {
    let out = bin()
        .args(["--json", "check"])
        .arg(dir)
        .env("PATH", path_env)
        .output()
        .unwrap();
    assert_eq!(
        out.status.code(),
        Some(0),
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(v["findings"].as_array().unwrap().len(), 0, "{v}");
}

#[test]
fn init_then_check_passes_without_a_type_checker() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = init(tmp.path());
    let empty = tempfile::tempdir().unwrap();
    // The sample uses the paper style and passes its raw-colour check with no findings.
    assert_check_is_clean(&dir, empty.path().as_os_str());
}

#[test]
fn blank_init_then_check_passes_without_a_type_checker() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = init_with(tmp.path(), &["--blank"]);
    let empty = tempfile::tempdir().unwrap();
    assert_check_is_clean(&dir, empty.path().as_os_str());
}

#[test]
fn init_then_check_passes_with_the_real_type_checker() {
    let Some(path) = std::env::var_os("PATH") else {
        return;
    };
    let has = |n: &str| std::env::split_paths(&path).any(|p| p.join(n).is_file());
    if !has("tsgo") && !has("tsc") {
        eprintln!("no tsgo or tsc on PATH: skipping");
        return;
    }
    for flags in [&[][..], &["--blank"]] {
        let tmp = tempfile::tempdir().unwrap();
        assert_check_is_clean(&init_with(tmp.path(), flags), &path);
    }
}

#[test]
fn init_json_lists_the_files_and_refuses_a_second_run() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("proj");
    let out = bin().arg("--json").arg("init").arg(&dir).output().unwrap();
    assert_eq!(out.status.code(), Some(0));
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(v["files"].as_array().unwrap().len(), 21);
    let again = bin().arg("init").arg(&dir).output().unwrap();
    // The sample's files already exist, and init refuses to overwrite them.
    assert_eq!(again.status.code(), Some(4));
}

#[test]
fn placeholder_takes_do_not_pass_as_fresh() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = init(tmp.path());
    // `voice` needs a named voice; add one and a config whose provider is never called.
    let toml = dir.join("video.toml");
    let text = std::fs::read_to_string(&toml).unwrap();
    std::fs::write(
        &toml,
        text.replace("# voice = \"narrator\"", "voice = \"stub\""),
    )
    .unwrap();
    let config = tmp.path().join("config.toml");
    std::fs::write(
        &config,
        "[voice.stub]\nspeech = { kind = \"command\", run = [\"/bin/false\"] }\n",
    )
    .unwrap();
    let out = bin()
        .args(["voice", "--dry-run"])
        .arg(&dir)
        .env("ESKER_CONFIG", &config)
        .output()
        .unwrap();
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert_eq!(
        out.status.code(),
        Some(1),
        "{stdout}{}",
        String::from_utf8_lossy(&out.stderr)
    );
    for id in ["intro", "kit", "outro"] {
        assert!(stdout.contains(&format!("{id}: missing")), "{stdout}");
    }
}

#[test]
fn init_then_render_verify_and_layout() {
    if !on_path("ffmpeg") || std::env::var_os("ESKER_BROWSER").is_none() {
        eprintln!("needs ffmpeg and ESKER_BROWSER: skipping");
        return;
    }
    for flags in [&[][..], &["--blank"]] {
        render_and_verify(flags);
    }
}

fn render_and_verify(flags: &[&str]) {
    let tmp = tempfile::tempdir().unwrap();
    let dir = init_with(tmp.path(), flags);
    let timing = dir.clone();
    let mp4 = dir.join("out.mp4");
    let out = bin()
        .arg("render")
        .arg(&timing)
        .arg("--out")
        .arg(&mp4)
        .output()
        .unwrap();
    assert_eq!(
        out.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(std::fs::metadata(&mp4).unwrap().len() > 0);
    for gate in ["verify", "layout"] {
        let out = bin().arg(gate).arg(&timing).output().unwrap();
        assert_eq!(
            out.status.code(),
            Some(0),
            "{gate}: {}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
    }
}
