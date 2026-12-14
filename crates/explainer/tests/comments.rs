#![allow(
    clippy::disallowed_methods,
    clippy::disallowed_macros,
    reason = "tests run the built binary; there is no adapter in test code"
)]
//! Runs `explainer comments` on a project written by `init`. No browser or ffmpeg is needed.
mod common;

use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::process::Output;

fn init(tmp: &Path) -> PathBuf {
    let dir = tmp.join("proj");
    let out = common::explainer().arg("init").arg(&dir).output().unwrap();
    assert_eq!(out.status.code(), Some(0), "{out:?}");
    dir
}

fn run(dir: &Path, json: bool, args: &[&str]) -> Output {
    let mut c = common::explainer();
    if json {
        c.arg("--json");
    }
    c.arg("comments").args(args).arg("--dir").arg(dir);
    c.output().unwrap()
}

fn out(o: &Output) -> String {
    String::from_utf8_lossy(&o.stdout).into_owned()
}

fn err(o: &Output) -> String {
    String::from_utf8_lossy(&o.stderr).into_owned()
}

#[test]
fn add_list_resolve_reopen_round_trip() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = init(tmp.path());
    let o = run(
        &dir,
        false,
        &["add", "intro", "--at", "1500", "title too small"],
    );
    assert_eq!(o.status.code(), Some(0), "{o:?}");
    assert_eq!(out(&o), "#1 [open] intro @1500ms  title too small\n");
    let file = std::fs::read_to_string(dir.join("comments.json")).unwrap();
    assert!(file.contains("\"time_ms\": 1500"), "{file}");

    let o = run(&dir, false, &[]);
    assert_eq!(o.status.code(), Some(0), "{o:?}");
    assert_eq!(out(&o), "#1 [open] intro @1500ms  title too small\n");

    let o = run(&dir, false, &["resolve", "1", "--note", "bigger"]);
    assert_eq!(o.status.code(), Some(0), "{o:?}");
    assert!(out(&o).contains("[addressed]") && out(&o).contains("note: bigger"));

    let o = run(&dir, false, &[]);
    assert_eq!(out(&o), "no open comments\n", "{o:?}");
    let o = run(&dir, false, &["--all"]);
    assert!(out(&o).contains("[addressed]") && out(&o).contains("note: bigger"));

    let o = run(&dir, false, &["reopen", "1"]);
    assert_eq!(o.status.code(), Some(0), "{o:?}");
    assert!(out(&o).contains("[reopened]"));
    let o = run(&dir, false, &[]);
    assert!(out(&o).contains("#1 [reopened]"), "{o:?}");
}

#[test]
fn json_shape_is_stable() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = init(tmp.path());
    run(&dir, false, &["add", "intro", "--at", "10", "a"]);
    run(&dir, false, &["add", "intro", "--at", "20", "b"]);
    run(&dir, false, &["resolve", "2", "--note", "n"]);
    let o = run(&dir, true, &[]);
    let v: Value = serde_json::from_str(&out(&o)).unwrap();
    assert_eq!(
        v,
        json!({"comments": [
            {"id": 1, "scene": "intro", "time_ms": 10, "text": "a", "status": "open"}
        ]})
    );
    let o = run(&dir, true, &["--all"]);
    let v: Value = serde_json::from_str(&out(&o)).unwrap();
    assert_eq!(
        v["comments"][1],
        json!({"id": 2, "scene": "intro", "time_ms": 20, "text": "b",
               "status": "addressed", "note": "n"})
    );
    let o = run(&dir, true, &["add", "intro", "--at", "5", "c"]);
    let v: Value = serde_json::from_str(&out(&o)).unwrap();
    assert_eq!(v["id"], 3);
}

#[test]
fn unknown_scene_and_unknown_id_are_not_found_with_a_clear_message() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = init(tmp.path());
    let o = run(&dir, false, &["add", "nope", "--at", "0", "t"]);
    assert_eq!(o.status.code(), Some(3), "{o:?}");
    assert!(err(&o).contains("unknown scene \"nope\"") && err(&o).contains("intro"));
    assert!(!dir.join("comments.json").exists());

    for args in [&["resolve", "7"][..], &["reopen", "7"][..]] {
        let o = run(&dir, false, args);
        assert_eq!(o.status.code(), Some(3), "{o:?}");
        assert!(err(&o).contains("unknown comment id 7"), "{o:?}");
    }
}

#[test]
fn docs_and_schema_describe_comments() {
    let o = common::explainer()
        .args(["docs", "comments"])
        .output()
        .unwrap();
    assert_eq!(o.status.code(), Some(0), "{o:?}");
    assert!(out(&o).contains("comments.json") && out(&o).contains("project root"));
    let o = common::explainer()
        .args(["schema", "comments"])
        .output()
        .unwrap();
    assert_eq!(o.status.code(), Some(0), "{o:?}");
}
