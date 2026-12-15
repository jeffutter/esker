#![allow(
    clippy::disallowed_methods,
    clippy::disallowed_macros,
    reason = "tests gate on ESKER_BROWSER/ffmpeg from the environment and report skips on stderr; there is no adapter in test code"
)]
//! Integration tests run `esker check` on projects written for the purpose.
mod common;

use serde_json::Value;
use std::path::{Path, PathBuf};
use std::process::Output;

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name)
}

fn copy_dir(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for e in std::fs::read_dir(from).unwrap() {
        let e = e.unwrap();
        let dest = to.join(e.file_name());
        if e.file_type().unwrap().is_dir() {
            copy_dir(&e.path(), &dest);
        } else {
            std::fs::copy(e.path(), dest).unwrap();
        }
    }
}

/// Runs `check` with PATH set to `path_dir`. An empty directory means no type checker, so the
/// static rules are tested on their own whatever the host has installed.
fn check_with_path(dir: &Path, json: bool, path_dir: impl AsRef<std::ffi::OsStr>) -> Output {
    let mut c = common::esker();
    if json {
        c.arg("--json");
    }
    c.arg("check")
        .arg(dir)
        .env("PATH", path_dir)
        .output()
        .unwrap()
}

fn check(dir: &Path, json: bool) -> Output {
    let empty = tempfile::tempdir().unwrap();
    check_with_path(dir, json, empty.path())
}

/// A `tsc` that prints `stdout` and exits with `code`, alone in a new directory.
fn fake_tsc(stdout: &str, code: i32) -> tempfile::TempDir {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("tsc");
    std::fs::write(
        &p,
        // printf is a shell builtin: PATH holds nothing but this script.
        format!("#!/bin/sh\nprintf '%s\\n' '{stdout}'\nexit {code}\n"),
    )
    .unwrap();
    std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
    dir
}

fn findings(out: &Output) -> Vec<Value> {
    let v: Value = serde_json::from_slice(&out.stdout).expect("stdout is JSON");
    v["findings"].as_array().unwrap().clone()
}

/// (fixture, code, line of the finding)
const CASES: &[(&str, &str, u64)] = &[
    ("check-ex-raf", "EX-RAF", 3),
    ("check-ex-timer", "EX-TIMER", 3),
    ("check-ex-clock", "EX-CLOCK", 3),
    ("check-ex-random", "EX-RANDOM", 3),
    ("check-ex-autoplay", "EX-AUTOPLAY", 3),
    ("check-ex-animated-image", "EX-ANIMATED-IMAGE", 3),
    ("check-ex-scroll-timeline", "EX-SCROLL-TIMELINE", 3),
    ("check-ex-worker-free", "EX-WORKER-FREE", 3),
    ("check-ex-worker-file", "EX-WORKER-FILE", 3),
    ("check-ex-anim-in-seek", "EX-ANIM-IN-SEEK", 3),
    ("check-ex-network", "EX-NETWORK", 3),
    ("check-ex-shadow-closed", "EX-SHADOW-CLOSED", 3),
    ("check-ex-iframe", "EX-IFRAME", 3),
    ("check-ex-svg-color", "EX-SVG-COLOR", 3),
    ("check-ex-shape", "EX-SHAPE", 3),
    ("check-ex-connect", "EX-CONNECT", 3),
    ("check-ex-import", "EX-IMPORT", 3),
    ("check-parse-error", "EX-PARSE", 1),
    ("check-no-scene", "EX-NO-SCENE", 1),
];

#[test]
fn every_failing_fixture_reports_its_code_and_line() {
    for (name, code, line) in CASES {
        let out = check(&fixture(name), true);
        assert_eq!(out.status.code(), Some(1), "{name}: {out:?}");
        let f = findings(&out);
        assert_eq!(f.len(), 1, "{name}: {f:?}");
        assert_eq!(f[0]["code"], *code, "{name}");
        assert_eq!(f[0]["line"], *line, "{name}");
        assert_eq!(f[0]["scene"], "x", "{name}");
        assert!(
            f[0]["file"].as_str().unwrap().ends_with("scene.ts"),
            "{name}"
        );
        assert!(!f[0]["use_instead"].as_str().unwrap().is_empty(), "{name}");
    }
}

#[test]
fn every_code_in_the_rules_table_has_a_fixture() {
    // EX-TYPE needs a type checker, so it is covered by the tests below and not by CASES.
    let mut covered: Vec<&str> = CASES.iter().map(|c| c.1).collect();
    covered.push("EX-TYPE");
    let mut codes: Vec<&str> = Vec::new();
    let src = include_str!("../src/check.rs");
    for l in src.lines() {
        if let Some(rest) = l.trim().strip_prefix("code: \"") {
            codes.push(rest.split('"').next().unwrap());
        }
    }
    assert!(codes.len() >= 15, "{codes:?}");
    for c in codes {
        assert!(covered.contains(&c), "no fixture for {c}");
    }
}

#[test]
fn import_finding_names_the_specifier_and_the_fix() {
    let out = check(&fixture("check-ex-import"), true);
    let f = findings(&out);
    assert_eq!(f.len(), 1, "{f:?}");
    let msg = f[0]["message"].as_str().unwrap();
    assert!(msg.contains("\"../other/helper.ts\""), "{msg}");
    assert!(f[0]["use_instead"].as_str().unwrap().contains("../lib/"));
}

#[test]
fn importing_from_the_project_lib_is_clean_and_type_imports_are_ignored() {
    let out = check(&fixture("check-import-lib"), true);
    assert_eq!(out.status.code(), Some(0), "{out:?}");
    assert!(findings(&out).is_empty());
}

#[test]
fn a_missing_lib_file_and_an_escaping_import_inside_lib_are_reported() {
    let tmp = tempfile::tempdir().unwrap();
    copy_dir(&fixture("check-import-lib"), tmp.path());
    std::fs::write(
        tmp.path().join("lib/ui.ts"),
        "import { y } from \"../scenes/x/other.ts\";\nexport const ui = y;\n",
    )
    .unwrap();
    std::fs::write(
        tmp.path().join("scenes/x/scene.ts"),
        "import { ui } from \"../lib/ui.ts\";\nimport \"../lib/nope.ts\";\nexport default { mount() { return ui; } };\n",
    )
    .unwrap();
    let out = check(tmp.path(), true);
    let f = findings(&out);
    assert_eq!(f.len(), 2, "{f:?}");
    assert!(
        f[0]["file"].as_str().unwrap().ends_with("scene.ts"),
        "{f:?}"
    );
    assert!(f[0]["message"].as_str().unwrap().contains("../lib/nope.ts"));
    assert!(
        f[1]["file"].as_str().unwrap().ends_with("lib/ui.ts"),
        "{f:?}"
    );
    assert!(
        f[1]["message"]
            .as_str()
            .unwrap()
            .contains("../scenes/x/other.ts")
    );
}

#[test]
fn svg_color_finding_names_the_token_to_use() {
    let out = check(&fixture("check-ex-svg-color"), true);
    let f = findings(&out);
    assert_eq!(f.len(), 1, "{f:?}");
    assert!(f[0]["col"].as_u64().unwrap() > 1, "{f:?}");
    assert!(
        f[0]["message"]
            .as_str()
            .unwrap()
            .contains("use var(--fill-blue)"),
        "{f:?}"
    );
    assert!(f[0]["use_instead"].as_str().unwrap().contains("var(--"));
}

#[test]
fn a_scene_using_the_shape_presets_under_paper_has_no_findings() {
    let out = check(&fixture("style-paper-shapes"), true);
    let f = findings(&out);
    assert!(f.is_empty(), "{f:?}");
}

#[test]
fn svg_color_is_found_in_an_svg_split_by_interpolation() {
    let out = check(&fixture("check-ex-svg-color-split"), true);
    let f = findings(&out);
    // A split SVG and a nested template are flagged; the var(--) one is clean.
    assert_eq!(f.len(), 2, "{f:?}");
    let lines: Vec<_> = f.iter().map(|x| x["line"].as_u64().unwrap()).collect();
    assert_eq!(lines, vec![3, 4], "{f:?}");
    assert!(f.iter().all(|x| x["col"].as_u64().unwrap() > 1), "{f:?}");
}

#[test]
fn svg_color_is_not_checked_without_a_style() {
    let tmp = tempfile::tempdir().unwrap();
    copy_dir(&fixture("check-ex-svg-color"), tmp.path());
    let toml = std::fs::read_to_string(tmp.path().join("video.toml")).unwrap();
    std::fs::write(
        tmp.path().join("video.toml"),
        toml.replace("style = \"fx\"\n", ""),
    )
    .unwrap();
    let out = check(tmp.path(), true);
    assert_eq!(out.status.code(), Some(0), "{out:?}");
    assert!(findings(&out).is_empty());
}

#[test]
fn text_output_is_file_line_col_code_message() {
    let out = check(&fixture("check-ex-raf"), false);
    assert_eq!(out.status.code(), Some(1));
    let text = String::from_utf8(out.stdout).unwrap();
    let line = text.lines().next().unwrap();
    assert!(line.contains("scene.ts:3:"), "{line}");
    assert!(line.contains("  EX-RAF  "), "{line}");
    assert!(line.contains("(use: seek(t))"), "{line}");
}

#[test]
fn clean_project_has_no_findings() {
    let out = check(&fixture("check-clean"), true);
    assert_eq!(out.status.code(), Some(0), "{out:?}");
    assert_eq!(findings(&out).len(), 0);
}

#[test]
fn clean_text_run_prints_an_ok_summary_saying_the_type_check_was_skipped() {
    let out = check(&fixture("check-clean"), false);
    assert_eq!(out.status.code(), Some(0), "{out:?}");
    let text = String::from_utf8(out.stdout).unwrap();
    assert!(text.starts_with("check: ok - 1 scenes, "), "{text}");
    assert!(text.contains(" rules, type check skipped"), "{text}");
}

#[test]
fn clean_text_run_prints_an_ok_summary_naming_the_checker_that_ran() {
    let tsc = fake_tsc("", 0);
    let out = check_with_path(&fixture("check-clean"), false, tsc.path());
    assert_eq!(out.status.code(), Some(0), "{out:?}");
    let text = String::from_utf8(out.stdout).unwrap();
    assert!(text.contains("type check ran with tsc"), "{text}");
}

#[test]
fn text_run_with_findings_has_no_ok_line() {
    let out = check(&fixture("check-ex-raf"), false);
    let text = String::from_utf8(out.stdout).unwrap();
    assert!(!text.contains("check: ok"), "{text}");
}

#[test]
fn broken_video_toml_is_invalid_input_exit_four() {
    let out = check(&fixture("check-broken-toml"), true);
    assert_eq!(out.status.code(), Some(4), "{out:?}");
    assert!(out.stdout.is_empty());
}

#[test]
fn animated_file_with_a_still_name_is_found_by_content() {
    let tmp = tempfile::tempdir().unwrap();
    copy_dir(&fixture("check-clean"), tmp.path());
    let scene = tmp.path().join("scenes/x");
    std::fs::write(
        scene.join("scene.ts"),
        "export default {\n  mount(root) { root.innerHTML = `<img src=\"art.png\">`; },\n};\n",
    )
    .unwrap();
    std::fs::write(scene.join("art.png"), b"GIF89a\x01\0\x01\0").unwrap();
    let out = check(tmp.path(), true);
    assert_eq!(out.status.code(), Some(1), "{out:?}");
    let f = findings(&out);
    assert_eq!(f.len(), 1, "{f:?}");
    assert_eq!(f[0]["code"], "EX-ANIMATED-IMAGE");
    assert_eq!(f[0]["line"], 2);

    std::fs::write(scene.join("art.png"), b"\x89PNG\r\n\x1a\nIDAT").unwrap();
    assert_eq!(check(tmp.path(), true).status.code(), Some(0));
}

#[test]
fn a_type_error_reported_by_the_checker_is_a_finding() {
    let tsc = fake_tsc(
        "scenes/x/scene.ts(3,7): error TS2322: bad\n  continuation line is ignored",
        2,
    );
    let out = check_with_path(&fixture("check-clean"), true, tsc.path());
    assert_eq!(out.status.code(), Some(1), "{out:?}");
    let f = findings(&out);
    assert_eq!(f.len(), 1, "{f:?}");
    assert_eq!(f[0]["code"], "EX-TYPE");
    assert_eq!(f[0]["scene"], "x");
    assert_eq!(
        (f[0]["line"].as_u64(), f[0]["col"].as_u64()),
        (Some(3), Some(7))
    );
    assert_eq!(f[0]["message"], "TS2322: bad");
    assert!(
        f[0]["file"]
            .as_str()
            .unwrap()
            .ends_with("scenes/x/scene.ts")
    );
    let v: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(v["typecheck"]["ran"], true);
    assert_eq!(v["typecheck"]["checker"], "tsc");
    assert!(v["typecheck"]["skipped"].is_null());
}

#[test]
fn a_type_error_in_an_imported_helper_is_a_finding_naming_that_file() {
    let tsc = fake_tsc("scenes/x/helper.ts(3,14): error TS2322: bad", 2);
    let out = check_with_path(&fixture("check-ex-type-helper"), true, tsc.path());
    assert_eq!(out.status.code(), Some(1), "{out:?}");
    let f = findings(&out);
    assert_eq!(f.len(), 1, "{f:?}");
    assert_eq!(f[0]["code"], "EX-TYPE");
    assert_eq!(f[0]["scene"], "x");
    assert_eq!(f[0]["line"], 3);
    assert!(
        f[0]["file"]
            .as_str()
            .unwrap()
            .ends_with("scenes/x/helper.ts")
    );
}

#[test]
fn the_real_checker_flags_a_type_error_in_an_imported_helper() {
    let Some(dir) = real_checker_dir() else {
        eprintln!("skipped: neither tsgo nor tsc is on PATH (run inside `nix develop`)");
        return;
    };
    let out = check_with_path(&fixture("check-ex-type-helper"), true, &dir);
    assert_eq!(out.status.code(), Some(1), "{out:?}");
    let f = findings(&out);
    assert_eq!(f.len(), 1, "{f:?}");
    assert_eq!(f[0]["code"], "EX-TYPE");
    assert_eq!(f[0]["line"], 3);
    assert!(
        f[0]["file"]
            .as_str()
            .unwrap()
            .ends_with("scenes/x/helper.ts")
    );
}

#[test]
fn a_passing_checker_adds_no_findings() {
    let tsc = fake_tsc("", 0);
    let out = check_with_path(&fixture("check-clean"), true, tsc.path());
    assert_eq!(out.status.code(), Some(0), "{out:?}");
    assert_eq!(findings(&out).len(), 0);
}

#[test]
fn a_failing_checker_with_no_diagnostics_is_unavailable_exit_six() {
    let tsc = fake_tsc("error TS5023: Unknown compiler option", 1);
    let out = check_with_path(&fixture("check-clean"), true, tsc.path());
    assert_eq!(out.status.code(), Some(6), "{out:?}");
    assert!(String::from_utf8_lossy(&out.stderr).contains("type check failed"));
}

#[test]
fn without_a_checker_check_passes_and_says_the_type_check_was_skipped() {
    let text = check(&fixture("check-clean"), false);
    assert_eq!(text.status.code(), Some(0), "{text:?}");
    assert!(String::from_utf8_lossy(&text.stderr).contains("type check skipped"));
    let out = check(&fixture("check-clean"), true);
    assert_eq!(out.status.code(), Some(0));
    let v: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(v["typecheck"]["ran"], false);
    assert!(v["typecheck"]["checker"].is_null());
    assert!(v["typecheck"]["skipped"].as_str().unwrap().contains("tsc"));
}

/// The host PATH, when it has a real compiler (run inside `nix develop`). The whole PATH is
/// kept because `tsc` is a script that needs `node`.
fn real_checker_dir() -> Option<std::ffi::OsString> {
    let path = std::env::var_os("PATH")?;
    let found = ["tsgo", "tsc"]
        .iter()
        .any(|name| std::env::split_paths(&path).any(|d| d.join(name).is_file()));
    found.then_some(path)
}

#[test]
fn the_real_checker_flags_a_type_error_and_passes_a_typed_scene() {
    let Some(dir) = real_checker_dir() else {
        eprintln!("skipped: neither tsgo nor tsc is on PATH (run inside `nix develop`)");
        return;
    };
    let bad = check_with_path(&fixture("check-ex-type"), true, &dir);
    assert_eq!(bad.status.code(), Some(1), "{bad:?}");
    let f = findings(&bad);
    assert_eq!(f.len(), 1, "{f:?}");
    assert_eq!(f[0]["code"], "EX-TYPE");
    assert_eq!(f[0]["line"], 8);
    assert!(
        f[0]["message"].as_str().unwrap().starts_with("TS2322"),
        "{f:?}"
    );
    let good = check_with_path(&fixture("check-type-clean"), true, &dir);
    assert_eq!(good.status.code(), Some(0), "{good:?}");
    assert_eq!(findings(&good).len(), 0);
}

#[test]
fn video_rich_scene_passes_check() {
    let tmp = tempfile::tempdir().unwrap();
    copy_dir(&fixture("check-clean"), tmp.path());
    std::fs::copy(
        fixture("video-rich").join("scene.ts"),
        tmp.path().join("scenes/x/scene.ts"),
    )
    .unwrap();
    let out = check(tmp.path(), true);
    assert_eq!(
        out.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&out.stdout)
    );
    assert!(findings(&out).is_empty());
}

#[test]
fn unresolvable_mark_is_invalid_input_and_says_to_run_voice() {
    let o = check(&fixture("project-bad-mark"), false);
    assert_eq!(o.status.code(), Some(4), "{o:?}");
    assert!(String::from_utf8_lossy(&o.stderr).contains("esker voice"));
}

#[test]
fn leftover_take_with_no_scene_warns_without_failing() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("p");
    copy_dir(&fixture("check-clean"), &dir);
    std::fs::create_dir_all(dir.join("takes")).unwrap();
    std::fs::write(dir.join("takes/ghost.words.json"), "[]").unwrap();
    let o = check(&dir, false);
    assert_eq!(o.status.code(), Some(0), "{o:?}");
    assert!(
        String::from_utf8_lossy(&o.stderr).contains("ghost"),
        "{o:?}"
    );
}

/// Two scenes with take WAVs: `a` fades by `fade` dB a second, `b` holds steady at the level `a`
/// started at. `None` when ffmpeg is missing.
fn two_takes(fade: f64) -> Option<(tempfile::TempDir, PathBuf)> {
    let path = std::env::var_os("PATH").unwrap();
    let Some(ffmpeg) = std::env::split_paths(&path)
        .map(|d| d.join("ffmpeg"))
        .find(|p| p.is_file())
    else {
        eprintln!("ffmpeg missing: skipping take loudness test");
        return None;
    };
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    std::fs::create_dir(dir.join("takes")).unwrap();
    let mut toml =
        "schema = 1\ntitle = \"t\"\nsize = [320, 180]\nfps = 30\nspeech_leveller = false\n"
            .to_string();
    for (id, source) in [
        (
            "a",
            format!("anoisesrc=d=10:c=pink:a=0.3:seed=1,volume='pow(10,-t*{fade}/20)':eval=frame"),
        ),
        ("b", "anoisesrc=d=10:c=pink:a=0.3:seed=2".to_string()),
    ] {
        toml.push_str(&format!("[[scene]]\nid = \"{id}\"\n"));
        let scene = dir.join("scenes").join(id);
        std::fs::create_dir_all(&scene).unwrap();
        std::fs::write(scene.join("narration.xml"), "<speak>hi</speak>").unwrap();
        std::fs::write(scene.join("index.html"), "<p>x</p>").unwrap();
        std::fs::write(
            scene.join("scene.ts"),
            include_str!("fixtures/check-clean/scenes/x/scene.ts"),
        )
        .unwrap();
        std::fs::write(
            dir.join(format!("takes/{id}.words.json")),
            r#"{"text_hash":"t","voice_hash":"v","words":[{"word":"hi","start_ms":0,"end_ms":500}]}"#,
        )
        .unwrap();
        let ok = std::process::Command::new(&ffmpeg)
            .args(["-v", "error", "-f", "lavfi", "-i", &source])
            .args(["-ar", "44100", "-ac", "1", "-c:a", "pcm_s16le"])
            .arg(dir.join(format!("takes/{id}.wav")))
            .status()
            .unwrap()
            .success();
        assert!(ok);
    }
    std::fs::write(dir.join("video.toml"), toml).unwrap();
    Some((tmp, ffmpeg))
}

#[test]
fn check_reports_take_loudness_and_warns_about_a_jump() {
    // A jump too big for the mix to close.
    let Some((tmp, ffmpeg)) = two_takes(2.0) else {
        return;
    };
    let dir = tmp.path();
    let out = check_with_path(dir, true, ffmpeg.parent().unwrap());
    assert_eq!(out.status.code(), Some(0), "{out:?}");
    let v: Value = serde_json::from_slice(&out.stdout).unwrap();
    let takes = v["takes"].as_array().unwrap();
    assert_eq!(takes.len(), 2, "{v}");
    for (take, scene) in takes.iter().zip(["a", "b"]) {
        assert_eq!(take["scene"], scene, "{v}");
        let lufs = take["integrated_lufs"].as_f64().unwrap();
        assert!((-40.0..0.0).contains(&lufs), "{v}");
    }
    assert!(takes[0]["source_drift_db"].as_f64().unwrap() < -4.0, "{v}");
    assert!(
        takes[1]["source_drift_db"].as_f64().unwrap().abs() < 1.0,
        "{v}"
    );
    assert!(takes[0]["jump_db"].is_null(), "{v}");
    assert!(takes[1]["jump_db"].as_f64().unwrap() > 3.0, "{v}");
    let all = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(all.contains("scene b: speech level jumps"), "{all}");

    // With no voice to run, the way out is another recording, and the old one is not offered.
    assert!(
        all.contains("record takes/b.wav or takes/a.wav again"),
        "{all}"
    );
    assert!(!all.contains("--force"), "{all}");
    assert!(all.contains("speech_leveller = false"), "{all}");

    let text = check_with_path(dir, false, ffmpeg.parent().unwrap());
    let text = String::from_utf8_lossy(&text.stdout);
    assert!(text.contains("take b: "), "{text}");
    assert!(!text.contains("drift"), "{text}");

    let video = dir.join("video.toml");
    let toml = std::fs::read_to_string(&video).unwrap();
    std::fs::write(&video, format!("voice = \"x\"\n{toml}")).unwrap();
    let out = check_with_path(dir, false, ffmpeg.parent().unwrap());
    let err = String::from_utf8_lossy(&out.stderr);
    // A new take of the same text sounds the same, so the warning does not offer one.
    assert!(err.contains("change the narration of b or a"), "{err}");
    assert!(err.contains("would sound the same"), "{err}");
    assert!(!err.contains("make one of the two takes again"), "{err}");

    // Takes but no ffmpeg: said, and not a failure.
    let out = check(dir, true);
    assert_eq!(out.status.code(), Some(0), "{out:?}");
    let v: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert!(v["takes"].as_array().unwrap().is_empty(), "{v}");
}

/// A jump over the threshold that the mix can close is closed: no warning, and `jump_db` is
/// the level change that plays.
#[test]
fn check_does_not_warn_about_a_jump_the_mix_closes() {
    let Some((tmp, ffmpeg)) = two_takes(1.0) else {
        return;
    };
    let out = check_with_path(tmp.path(), true, ffmpeg.parent().unwrap());
    assert_eq!(out.status.code(), Some(0), "{out:?}");
    let v: Value = serde_json::from_slice(&out.stdout).unwrap();
    let jump = v["takes"][1]["jump_db"].as_f64().unwrap();
    assert!(jump.abs() <= 3.0, "{v}");
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(!stderr.contains("speech level jumps"), "{stderr}");
}

/// The `check-import-lib` project with the given files written over it, run through the real
/// checker. `None` when there is no compiler on PATH.
fn check_lib_project(files: &[(&str, &str)]) -> Option<Output> {
    let Some(path) = real_checker_dir() else {
        eprintln!("skipped: neither tsgo nor tsc is on PATH (run inside `nix develop`)");
        return None;
    };
    let tmp = tempfile::tempdir().unwrap();
    copy_dir(&fixture("check-import-lib"), tmp.path());
    for (file, text) in files {
        let dest = tmp.path().join(file);
        std::fs::create_dir_all(dest.parent().unwrap()).unwrap();
        std::fs::write(dest, text).unwrap();
    }
    Some(check_with_path(tmp.path(), true, &path))
}

fn assert_one_type_error(out: &Output, scene: &str, file: &str) {
    assert_eq!(out.status.code(), Some(1), "{out:?}");
    let f = findings(out);
    assert_eq!(f.len(), 1, "{f:?}");
    assert_eq!(f[0]["code"], "EX-TYPE");
    assert_eq!(f[0]["scene"], scene, "{f:?}");
    assert!(f[0]["file"].as_str().unwrap().ends_with(file), "{f:?}");
    assert!(
        f[0]["message"].as_str().unwrap().starts_with("TS2322"),
        "{f:?}"
    );
}

#[test]
fn the_real_checker_resolves_an_import_from_lib() {
    let Some(out) = check_lib_project(&[]) else {
        return;
    };
    assert_eq!(
        out.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&out.stdout)
    );
    assert!(findings(&out).is_empty());
}

#[test]
fn the_real_checker_resolves_lib_from_a_nested_helper_and_scene_types_from_lib() {
    let Some(out) = check_lib_project(&[
        (
            "scenes/x/scene.ts",
            "import { n } from \"./sub/helper.ts\";\nexport default { mount() { return n; } };\n",
        ),
        (
            "scenes/x/sub/helper.ts",
            "import { ui } from \"../../lib/ui.ts\";\nexport const n: number = ui;\n",
        ),
        (
            "lib/ui.ts",
            "import type { SceneModule } from \"../scene\";\nexport const ui: number = 1;\nexport type M = SceneModule;\n",
        ),
    ]) else {
        return;
    };
    assert_eq!(
        out.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&out.stdout)
    );
}

#[test]
fn the_real_checker_type_checks_names_imported_from_lib() {
    let Some(out) = check_lib_project(&[(
        "scenes/x/scene.ts",
        "import { ui } from \"../lib/ui.ts\";\nconst s: string = ui;\nexport default { mount() { return s; } };\n",
    )]) else {
        return;
    };
    assert_one_type_error(&out, "x", "scenes/x/scene.ts");
}

#[test]
fn the_real_checker_reports_a_type_error_inside_lib_with_its_path() {
    let Some(out) = check_lib_project(&[("lib/ui.ts", "export const ui: number = \"no\";\n")])
    else {
        return;
    };
    assert_one_type_error(&out, "lib", "/lib/ui.ts");
    assert!(
        !findings(&out)[0]["file"]
            .as_str()
            .unwrap()
            .contains("scenes")
    );
}

/// The checker then names the file relative to the resolved directory, not the one it was given.
#[test]
fn the_real_checker_reports_a_lib_error_in_a_project_reached_through_symlinks() {
    let Some(path) = real_checker_dir() else {
        eprintln!("skipped: neither tsgo nor tsc is on PATH (run inside `nix develop`)");
        return;
    };
    let tmp = tempfile::tempdir().unwrap();
    let project = tmp.path().join("deep/er/project");
    copy_dir(&fixture("check-import-lib"), &project);
    let shared = tmp.path().join("shared");
    std::fs::rename(project.join("lib"), &shared).unwrap();
    std::os::unix::fs::symlink(&shared, project.join("lib")).unwrap();
    std::fs::write(shared.join("ui.ts"), "export const ui: number = \"no\";\n").unwrap();
    let link = tmp.path().join("link");
    std::os::unix::fs::symlink(&project, &link).unwrap();
    let out = check_with_path(&link, true, &path);
    assert_one_type_error(&out, "lib", "/link/lib/ui.ts");
}

#[test]
fn a_type_error_the_checker_reports_in_lib_is_a_finding() {
    let tsc = fake_tsc("lib/ui.ts(1,14): error TS2322: bad", 2);
    let out = check_with_path(&fixture("check-import-lib"), true, tsc.path());
    assert_one_type_error(&out, "lib", "check-import-lib/lib/ui.ts");
}
