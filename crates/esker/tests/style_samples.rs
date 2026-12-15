#![allow(
    clippy::disallowed_methods,
    clippy::disallowed_macros,
    reason = "tests gate on ESKER_BROWSER from the environment and report skips on stderr; there is no adapter in test code"
)]
//! Every sample scene of the built-in `terminal` style, run through `check`, `layout` and
//! `verify` in a project that has no `styles/` directory, at both densities.
mod common;

use std::path::{Path, PathBuf};
use std::process::Output;

/// An `init` project with its `styles/` removed and `style = "terminal"`, whose three scenes are
/// the style's own samples, taken from `esker docs`-visible source on disk.
fn project(tmp: &Path, density: Option<&str>) -> PathBuf {
    let dir = tmp.join("proj");
    let out = common::esker().arg("init").arg(&dir).output().unwrap();
    assert_eq!(out.status.code(), Some(0));
    std::fs::remove_dir_all(dir.join("styles")).unwrap();
    let toml = std::fs::read_to_string(dir.join("video.toml")).unwrap();
    let density = density.map_or(String::new(), |d| format!("density = \"{d}\"\n"));
    std::fs::write(
        dir.join("video.toml"),
        toml.replace(
            "style = \"paper\"\n",
            &format!("style = \"terminal\"\n{density}"),
        ),
    )
    .unwrap();
    let samples = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/style/terminal/scenes");
    for (scene, sample) in [("intro", "diff"), ("kit", "walkthrough"), ("outro", "diff")] {
        std::fs::copy(
            samples.join(sample).join("scene.ts"),
            dir.join("scenes").join(scene).join("scene.ts"),
        )
        .unwrap();
    }
    dir
}

fn run(command: &str, dir: &Path) -> Output {
    common::esker()
        .args(["--json", command])
        .arg(dir)
        .output()
        .unwrap()
}

fn assert_clean(command: &str, dir: &Path) {
    let out = run(command, dir);
    assert_eq!(
        out.status.code(),
        Some(0),
        "{command}: {}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
}

#[test]
fn docs_style_terminal_prints_its_style_md_and_a_project_needs_no_styles_directory() {
    let out = common::esker()
        .args(["docs", "style", "terminal"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(0));
    let md = std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("src/style/terminal/STYLE.md"),
    )
    .unwrap();
    assert!(String::from_utf8_lossy(&out.stdout).contains(md.lines().next().unwrap()));
    let tmp = tempfile::tempdir().unwrap();
    let dir = project(tmp.path(), None);
    assert!(!dir.join("styles").exists());
    assert_clean("check", &dir);
}

#[test]
fn the_terminal_samples_pass_layout_and_verify_at_both_densities() {
    if std::env::var_os("ESKER_BROWSER").is_none_or(|v| v.is_empty()) {
        eprintln!("ESKER_BROWSER missing: skipping terminal sample browser test");
        return;
    }
    for density in [None, Some("compact")] {
        let tmp = tempfile::tempdir().unwrap();
        let dir = project(tmp.path(), density);
        for command in ["check", "layout", "verify"] {
            assert_clean(command, &dir);
        }
    }
}
