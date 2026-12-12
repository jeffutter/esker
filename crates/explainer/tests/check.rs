//! Integration tests run `explainer check` on projects written for the purpose.
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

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

fn check(dir: &Path, json: bool) -> Output {
    let mut c = Command::new(env!("CARGO_BIN_EXE_explainer"));
    if json {
        c.arg("--json");
    }
    c.arg("check").arg(dir).output().unwrap()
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
    let covered: Vec<&str> = CASES.iter().map(|c| c.1).collect();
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
fn broken_video_toml_exits_two() {
    let out = check(&fixture("check-broken-toml"), true);
    assert_eq!(out.status.code(), Some(2), "{out:?}");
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
