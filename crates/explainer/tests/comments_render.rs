#![allow(
    clippy::disallowed_methods,
    clippy::disallowed_macros,
    reason = "tests gate on EXPLAINER_BROWSER/ffmpeg from the environment and report skips on stderr; there is no adapter in test code"
)]
//! Review comments must never change what the tool renders or verifies. The render cases need a
//! browser and are skipped with a message when EXPLAINER_BROWSER is not set.
mod common;

use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Output;

fn init(tmp: &Path) -> PathBuf {
    let dir = tmp.join("proj");
    let out = common::explainer().arg("init").arg(&dir).output().unwrap();
    assert_eq!(out.status.code(), Some(0), "{out:?}");
    dir
}

fn has_browser() -> bool {
    let ok = std::env::var_os("EXPLAINER_BROWSER").is_some_and(|v| !v.is_empty());
    if !ok {
        eprintln!("EXPLAINER_BROWSER missing: skipping comments render test");
    }
    ok
}

fn comments(dir: &Path, args: &[&str]) {
    let o = common::explainer()
        .arg("comments")
        .args(args)
        .arg("--dir")
        .arg(dir)
        .output()
        .unwrap();
    assert_eq!(o.status.code(), Some(0), "{o:?}");
}

/// Three comments on the sample project, one of them resolved.
fn add_comments(dir: &Path) {
    comments(dir, &["add", "intro", "--at", "500", "first note"]);
    comments(dir, &["add", "intro", "--at", "1500", "second note"]);
    comments(dir, &["add", "intro", "--at", "2500", "third note"]);
    comments(dir, &["resolve", "2", "--note", "done"]);
    assert!(dir.join("comments.json").is_file());
}

fn render_frames(dir: &Path, out: &Path) -> BTreeMap<String, String> {
    let o = common::explainer()
        .arg("render")
        .arg(dir)
        .arg("--frames")
        .arg(out)
        .output()
        .unwrap();
    assert_eq!(o.status.code(), Some(0), "{o:?}");
    let mut hashes = BTreeMap::new();
    for entry in std::fs::read_dir(out).unwrap() {
        let path = entry.unwrap().path();
        let bytes = std::fs::read(&path).unwrap();
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        hashes.insert(name, format!("{:x}", Sha256::digest(&bytes)));
    }
    hashes
}

fn verify(dir: &Path) -> Output {
    common::explainer().arg("verify").arg(dir).output().unwrap()
}

#[test]
fn comments_do_not_change_rendered_frames_or_verify() {
    if !has_browser() {
        return;
    }
    let tmp = tempfile::tempdir().unwrap();
    let dir = init(tmp.path());
    assert!(!dir.join("comments.json").exists());

    let before = render_frames(&dir, &tmp.path().join("before"));
    let verify_before = verify(&dir);
    assert!(!before.is_empty(), "no frames rendered");

    add_comments(&dir);
    let after = render_frames(&dir, &tmp.path().join("after"));
    let verify_after = verify(&dir);

    assert_eq!(before, after, "frames differ once comments.json exists");
    assert_eq!(verify_before.status.code(), verify_after.status.code());
    assert_eq!(verify_before.stdout, verify_after.stdout);
}

#[test]
fn malformed_comments_file_does_not_break_check() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = init(tmp.path());
    let clean = common::explainer().arg("check").arg(&dir).output().unwrap();

    std::fs::write(dir.join("comments.json"), "{ not json").unwrap();
    let with = common::explainer().arg("check").arg(&dir).output().unwrap();

    assert_eq!(clean.status.code(), with.status.code(), "{with:?}");
    assert_eq!(clean.stdout, with.stdout);
}
