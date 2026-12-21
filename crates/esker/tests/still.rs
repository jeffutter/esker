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
        .args(["still", &format!("{scene}@{at}"), "--dir"])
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
fn help_documents_beat_and_bar_times() {
    let o = bin().args(["still", "--help"]).output().unwrap();
    let text = String::from_utf8_lossy(&o.stdout);
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    assert!(
        text.contains("with `[beats]` in video.toml `beat:3`"),
        "{text}"
    );
    assert!(text.contains("`bar:2` or `bar:2+0.1s`"), "{text}");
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
        .args(["--json", "still", "intro@500ms", "--dir"])
        .arg(&dir)
        .output()
        .unwrap();
    assert_eq!(o.status.code(), Some(0), "{o:?}");
    let v: serde_json::Value = serde_json::from_slice(&o.stdout).unwrap();
    assert_eq!(v["frames"][0]["scene"], "intro");
    assert_eq!(v["frames"][0]["at_ms"], 500);
    assert!(v["sheet"].is_null());
    assert_eq!(v["width"], 1280);
    assert_eq!(v["height"], 720);
    let out = PathBuf::from(v["frames"][0]["out"].as_str().unwrap());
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
        .args(["still", "intro@500ms"])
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
    let tmp = tempfile::tempdir().unwrap();
    let dir = init(tmp.path());
    let browser = common::failing_browser(tmp.path());
    let o = bin()
        .args(["still", "intro@0", "--dir"])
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

/// Width and height from a PNG's IHDR.
fn size(png: &[u8]) -> (u32, u32) {
    let word = |at: usize| u32::from_be_bytes(png[at..at + 4].try_into().unwrap());
    (word(16), word(20))
}

#[test]
fn several_shots_in_one_call_write_the_same_bytes_as_one_at_a_time() {
    if !has_browser() {
        return;
    }
    let tmp = tempfile::tempdir().unwrap();
    let dir = init(tmp.path());
    let cue = first_cue(&dir, "intro");
    // Scenes interleaved, so the report order is not the order the scenes are opened in.
    let shots = [
        ("intro", cue.as_str()),
        ("outro", "500ms"),
        ("intro", "1.5s"),
    ];
    let o = bin()
        .args(["--json", "still", "--dir"])
        .arg(&dir)
        .args(shots.map(|(scene, at)| format!("{scene}@{at}")))
        .output()
        .unwrap();
    assert_eq!(o.status.code(), Some(0), "{o:?}");
    let v: serde_json::Value = serde_json::from_slice(&o.stdout).unwrap();
    let frames = v["frames"].as_array().unwrap();
    assert_eq!(frames.len(), shots.len());
    for (frame, (scene, at)) in frames.iter().zip(shots) {
        assert_eq!(frame["scene"], scene);
        let together = std::fs::read(frame["out"].as_str().unwrap()).unwrap();
        let alone = render_ok(&dir, scene, at, &tmp.path().join("alone.png"));
        assert!(together == alone, "{scene}@{at} differs");
    }
}

#[test]
fn a_sheet_with_no_shots_tiles_every_scene_at_the_times_layout_samples() {
    if !has_browser() {
        return;
    }
    let tmp = tempfile::tempdir().unwrap();
    let dir = init(tmp.path());
    let json = |args: &[&str]| -> serde_json::Value {
        let o = bin().arg("--json").args(args).arg(&dir).output().unwrap();
        serde_json::from_slice(&o.stdout).unwrap_or_else(|e| panic!("{e}: {o:?}"))
    };
    let v = json(&["still", "--sheet", "--dir"]);
    let frames = v["frames"].as_array().unwrap();
    assert_eq!(
        frames.len() as u64,
        json(&["layout"])["sampled"].as_u64().unwrap()
    );
    for scene in ["intro", "kit", "outro"] {
        let of_scene: Vec<_> = frames.iter().filter(|f| f["scene"] == scene).collect();
        assert!(of_scene.len() >= 3, "{scene}: {of_scene:?}");
        assert_eq!(of_scene[0]["at_ms"], 0, "{scene}");
        assert!(of_scene.iter().all(|f| f.get("out").is_none()));
    }
    let out = dir.join("out").join("sheet.png");
    assert_eq!(v["sheet"]["out"].as_str().unwrap(), out.to_str().unwrap());
    let (width, height) = size(&std::fs::read(&out).unwrap());
    assert_eq!(v["sheet"]["width"], width);
    assert_eq!(v["sheet"]["height"], height);
    let written: Vec<_> = std::fs::read_dir(dir.join("out")).unwrap().collect();
    assert_eq!(written.len(), 1, "{written:?}");
}

#[test]
fn a_sheet_far_taller_than_a_frame_is_drawn_to_its_last_tile() {
    if !has_browser() {
        return;
    }
    let tmp = tempfile::tempdir().unwrap();
    let dir = init(tmp.path());
    let out = tmp.path().join("sheet.png");
    // 40 rows of tiles.
    let o = bin()
        .args(["still", "--sheet", "--dir"])
        .arg(&dir)
        .arg("--out")
        .arg(&out)
        .args((0..160).map(|i| format!("intro@{}ms", 1000 + i * 10)))
        .output()
        .unwrap();
    assert_eq!(o.status.code(), Some(0), "{o:?}");
    let png = std::fs::read(&out).unwrap();
    let (width, height) = size(&png);
    assert!(height > 720 * 4, "{height}");
    // The bottom right corner of the last tile and of the first: the paper background.
    let paper = [0xfa, 0xf6, 0xec];
    assert_eq!(pixel(&png, 327, 187), paper);
    assert_eq!(
        pixel(&png, width as usize - 12, height as usize - 36),
        paper
    );
}

#[test]
fn requests_that_name_no_frames_are_usage_errors_without_a_browser() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = init(tmp.path());
    let out = tmp.path().join("a.png");
    let out = out.to_str().unwrap();
    for args in [
        vec!["still"],
        vec!["still", "intro@0", "intro@1s", "--out", out],
        vec!["still", "intro"],
        vec!["still", "--sheet", "intro"],
    ] {
        let o = bin()
            .args(&args)
            .arg("--dir")
            .arg(&dir)
            .env_remove("ESKER_BROWSER")
            .output()
            .unwrap();
        assert_eq!(o.status.code(), Some(2), "{args:?}: {o:?}");
    }
    assert!(!dir.join("out").exists());
}

fn review(dir: &Path) -> Output {
    bin().args(["--json", "review"]).arg(dir).output().unwrap()
}

#[test]
fn review_of_a_clean_project_exits_0_and_writes_the_sheet() {
    if !has_browser() {
        return;
    }
    let tmp = tempfile::tempdir().unwrap();
    let dir = init(tmp.path());
    let o = review(&dir);
    assert_eq!(o.status.code(), Some(0), "{o:?}");
    let v: serde_json::Value = serde_json::from_slice(&o.stdout).unwrap();
    assert_eq!(v["check"]["findings"], serde_json::json!([]));
    assert_eq!(v["layout"]["findings"], serde_json::json!([]));
    assert!(v["sheet"]["sheet"]["out"].is_string());
    assert!(dir.join("out/sheet.png").is_file());
}

#[test]
fn review_reports_check_and_layout_findings_and_still_writes_the_sheet() {
    if !has_browser() {
        return;
    }
    let tmp = tempfile::tempdir().unwrap();
    let dir = init(tmp.path());
    let page = dir.join("scenes/intro/index.html");
    let mut html = std::fs::read_to_string(&page).unwrap();
    html.push_str("<div style=\"position:absolute;left:-200px;top:10px\">off the canvas</div>");
    std::fs::write(&page, html).unwrap();
    let scene = dir.join("scenes/kit/scene.ts");
    let mut ts = std::fs::read_to_string(&scene).unwrap();
    ts.push_str("\nsetTimeout(() => {}, 1);\n");
    std::fs::write(&scene, ts).unwrap();
    let o = review(&dir);
    assert_eq!(o.status.code(), Some(1), "{o:?}");
    let v: serde_json::Value = serde_json::from_slice(&o.stdout).unwrap();
    assert_ne!(v["check"]["findings"], serde_json::json!([]), "{v}");
    assert_ne!(v["layout"]["findings"], serde_json::json!([]), "{v}");
    assert!(dir.join("out/sheet.png").is_file());
}

#[test]
fn review_keeps_the_check_findings_when_a_later_step_fails() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = init(tmp.path());
    let scene = dir.join("scenes/kit/scene.ts");
    let mut ts = std::fs::read_to_string(&scene).unwrap();
    ts.push_str("\nsetTimeout(() => {}, 1);\n");
    std::fs::write(&scene, ts).unwrap();
    std::fs::remove_file(dir.join("scenes/intro/index.html")).unwrap();
    let o = review(&dir);
    assert_eq!(o.status.code(), Some(4), "{o:?}");
    let err = String::from_utf8_lossy(&o.stderr);
    assert!(err.contains("scene.ts"), "{err}");
    assert!(err.contains("index.html"), "{err}");
}
