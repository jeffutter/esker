#![allow(
    clippy::disallowed_methods,
    clippy::disallowed_macros,
    reason = "tests gate on ESKER_BROWSER/ffmpeg from the environment and report skips on stderr; there is no adapter in test code"
)]
//! Runs `esker still` on a project written by `init`. Cases that need a browser are
//! skipped with a message when ESKER_BROWSER is not set.
mod common;

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn bin() -> Command {
    common::esker()
}

fn has_browser() -> bool {
    let ok = std::env::var_os("ESKER_BROWSER").is_some_and(|v| !v.is_empty());
    if !ok {
        eprintln!("ESKER_BROWSER missing: skipping still browser test");
    }
    ok
}

fn init(tmp: &Path) -> PathBuf {
    let dir = tmp.join("proj");
    let out = bin().arg("init").arg(&dir).output().unwrap();
    assert_eq!(out.status.code(), Some(0), "{out:?}");
    dir
}

fn still(dir: &Path, scene: &str, at: &str, out: &Path) -> Output {
    bin()
        .args(["still", scene, "--at", at, "--dir"])
        .arg(dir)
        .arg("--out")
        .arg(out)
        .output()
        .unwrap()
}

fn render_ok(dir: &Path, scene: &str, at: &str, out: &Path) -> Vec<u8> {
    let o = still(dir, scene, at, out);
    assert_eq!(o.status.code(), Some(0), "{o:?}");
    std::fs::read(out).unwrap()
}

/// First cue name in the scene's narration.xml.
fn first_cue(dir: &Path, scene: &str) -> String {
    let xml =
        std::fs::read_to_string(dir.join("scenes").join(scene).join("narration.xml")).unwrap();
    let rest = xml.split("<mark name=\"").nth(1).expect("a mark");
    rest.split('"').next().unwrap().to_string()
}

#[test]
fn writes_a_png_of_the_video_size() {
    if !has_browser() {
        return;
    }
    let tmp = tempfile::tempdir().unwrap();
    let dir = init(tmp.path());
    let cue = first_cue(&dir, "intro");
    let png = render_ok(&dir, "intro", &cue, &tmp.path().join("a.png"));
    assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n");
    assert_eq!(&png[12..16], b"IHDR");
    assert_eq!(u32::from_be_bytes(png[16..20].try_into().unwrap()), 1280);
    assert_eq!(u32::from_be_bytes(png[20..24].try_into().unwrap()), 720);
}

#[test]
fn same_request_gives_identical_bytes_across_runs_and_processes() {
    if !has_browser() {
        return;
    }
    let tmp = tempfile::tempdir().unwrap();
    let dir = init(tmp.path());
    let cue = first_cue(&dir, "intro");
    for at in ["1.2s".to_string(), cue.clone(), format!("{cue}+0.3s")] {
        let a = render_ok(&dir, "intro", &at, &tmp.path().join("a.png"));
        let b = render_ok(&dir, "intro", &at, &tmp.path().join("b.png"));
        assert!(a == b, "{at}: two runs differ");
    }
}

#[test]
fn different_times_give_different_bytes() {
    if !has_browser() {
        return;
    }
    let tmp = tempfile::tempdir().unwrap();
    let dir = init(tmp.path());
    let a = render_ok(&dir, "intro", "0ms", &tmp.path().join("a.png"));
    let b = render_ok(&dir, "intro", "1.5s", &tmp.path().join("b.png"));
    assert!(a != b);
}

#[test]
fn default_out_path_is_under_the_project() {
    if !has_browser() {
        return;
    }
    let tmp = tempfile::tempdir().unwrap();
    let dir = init(tmp.path());
    let o = bin()
        .args(["--json", "still", "intro", "--at", "500ms", "--dir"])
        .arg(&dir)
        .output()
        .unwrap();
    assert_eq!(o.status.code(), Some(0), "{o:?}");
    let v: serde_json::Value = serde_json::from_slice(&o.stdout).unwrap();
    assert_eq!(v["scene"], "intro");
    assert_eq!(v["at_ms"], 500);
    assert_eq!(v["width"], 1280);
    assert_eq!(v["height"], 720);
    let out = PathBuf::from(v["out"].as_str().unwrap());
    assert_eq!(out, dir.join("out").join("intro-500ms.png"));
    assert!(out.is_file());
}

#[test]
fn unknown_scene_is_not_found_and_unknown_cue_is_usage_and_both_name_the_known_ones() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = init(tmp.path());
    let cue = first_cue(&dir, "intro");
    let o = still(&dir, "nope", "0ms", &tmp.path().join("a.png"));
    assert_eq!(o.status.code(), Some(3), "{o:?}");
    assert!(
        String::from_utf8_lossy(&o.stderr).contains("intro"),
        "{o:?}"
    );
    let o = still(&dir, "intro", "bogus", &tmp.path().join("a.png"));
    assert_eq!(o.status.code(), Some(2), "{o:?}");
    assert!(String::from_utf8_lossy(&o.stderr).contains(&cue), "{o:?}");
    assert!(!tmp.path().join("a.png").exists());
}

#[test]
fn dir_defaults_to_the_current_directory() {
    if !has_browser() {
        return;
    }
    let tmp = tempfile::tempdir().unwrap();
    let dir = init(tmp.path());
    let o = bin()
        .args(["still", "intro", "--at", "500ms"])
        .current_dir(&dir)
        .output()
        .unwrap();
    assert_eq!(o.status.code(), Some(0), "{o:?}");
    assert!(dir.join("out/intro-500ms.png").is_file());
}

/// RGB of the pixel at (x, y) in a PNG.
fn pixel(png_bytes: &[u8], x: usize, y: usize) -> [u8; 3] {
    let mut reader = png::Decoder::new(std::io::Cursor::new(png_bytes))
        .read_info()
        .unwrap();
    let mut buf = vec![0; reader.output_buffer_size().unwrap()];
    let info = reader.next_frame(&mut buf).unwrap();
    let n = info.color_type.samples();
    let at = (y * info.width as usize + x) * n;
    [buf[at], buf[at + 1], buf[at + 2]]
}

#[test]
fn the_init_sample_shows_the_paper_background() {
    if !has_browser() {
        return;
    }
    let tmp = tempfile::tempdir().unwrap();
    let dir = init(tmp.path());
    for scene in ["intro", "kit", "outro"] {
        let png = render_ok(
            &dir,
            scene,
            "1.5s",
            &tmp.path().join(format!("{scene}.png")),
        );
        assert_eq!(pixel(&png, 1270, 710), [0xfa, 0xf6, 0xec], "{scene}");
    }
}

#[test]
fn a_browser_that_cannot_start_is_unavailable_with_its_stderr_and_a_doctor_pointer() {
    use std::os::unix::fs::PermissionsExt;
    let tmp = tempfile::tempdir().unwrap();
    let dir = init(tmp.path());
    let browser = tmp.path().join("browser");
    std::fs::write(&browser, "#!/bin/sh\necho 'mach port denied' >&2\nexit 1\n").unwrap();
    std::fs::set_permissions(&browser, std::fs::Permissions::from_mode(0o755)).unwrap();
    let o = bin()
        .args(["still", "intro", "--at", "0", "--dir"])
        .arg(&dir)
        .arg("--out")
        .arg(tmp.path().join("x.png"))
        .env("ESKER_BROWSER", &browser)
        .output()
        .unwrap();
    assert_eq!(o.status.code(), Some(6), "{o:?}");
    let err = String::from_utf8_lossy(&o.stderr);
    assert!(err.contains("mach port denied"), "{err}");
    assert!(err.contains("esker doctor"), "{err}");
}
