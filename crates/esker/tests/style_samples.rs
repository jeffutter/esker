#![allow(
    clippy::disallowed_methods,
    clippy::disallowed_macros,
    reason = "tests gate on ESKER_BROWSER from the environment and report skips on stderr; there is no adapter in test code"
)]
//! Every sample scene of the built-in `terminal`, `blueprint`, `ledger` and `poster` styles, run through `check`, `layout` and
//! `verify` in a project that has no `styles/` directory, at both densities.
mod common;

use std::path::{Path, PathBuf};
use std::process::Output;

/// A built-in style and two of its sample scenes (the third scene reuses the first).
const STYLES: [(&str, [&str; 2]); 4] = [
    ("terminal", ["diff", "walkthrough"]),
    ("blueprint", ["pipeline", "layers"]),
    ("ledger", ["bars", "ranking"]),
    ("poster", ["title", "content"]),
];

/// An `init` project with its `styles/` removed and `style` set to the built-in `style`, whose
/// three scenes are the style's own samples, taken from source on disk.
fn project(tmp: &Path, style: &str, samples: [&str; 2], density: Option<&str>) -> PathBuf {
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
            &format!("style = \"{style}\"\n{density}"),
        ),
    )
    .unwrap();
    let scenes = Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("src/style/{style}/scenes"));
    for (scene, sample) in [
        ("intro", samples[0]),
        ("kit", samples[1]),
        ("outro", samples[0]),
    ] {
        std::fs::copy(
            scenes.join(sample).join("scene.ts"),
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
        "{command} ({}): {}{}",
        std::fs::read_to_string(dir.join("video.toml"))
            .unwrap_or_default()
            .lines()
            .filter(|l| l.starts_with("style") || l.starts_with("density"))
            .collect::<Vec<_>>()
            .join(", "),
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
}

#[test]
fn docs_style_prints_its_style_md_and_a_project_needs_no_styles_directory() {
    for (style, samples) in STYLES {
        let out = common::esker()
            .args(["docs", "style", style])
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(0), "{style}");
        let md = std::fs::read_to_string(
            Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("src/style/{style}/STYLE.md")),
        )
        .unwrap();
        assert!(
            String::from_utf8_lossy(&out.stdout).contains(md.lines().next().unwrap()),
            "{style}"
        );
        let tmp = tempfile::tempdir().unwrap();
        let dir = project(tmp.path(), style, samples, None);
        assert!(!dir.join("styles").exists());
        assert_clean("check", &dir);
    }
}

#[test]
fn the_built_in_samples_pass_layout_and_verify_at_both_densities() {
    if std::env::var_os("ESKER_BROWSER").is_none_or(|v| v.is_empty()) {
        eprintln!("ESKER_BROWSER missing: skipping built-in sample browser test");
        return;
    }
    for (style, samples) in STYLES {
        for density in [None, Some("compact")] {
            let tmp = tempfile::tempdir().unwrap();
            let dir = project(tmp.path(), style, samples, density);
            for command in ["check", "layout", "verify"] {
                assert_clean(command, &dir);
            }
        }
    }
}

#[test]
fn docs_style_scenes_prints_the_samples_in_a_project_without_styles() {
    for (style, samples) in STYLES {
        let tmp = tempfile::tempdir().unwrap();
        let dir = project(tmp.path(), style, samples, None);
        assert!(!dir.join("styles").exists());
        let out = common::esker()
            .current_dir(&dir)
            .args(["docs", "style", style, "--scenes"])
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(0), "{style}");
        let text = String::from_utf8_lossy(&out.stdout);
        for sample in samples {
            assert!(
                text.contains(&format!("== scenes/{sample}/scene.ts ==")),
                "{style} {sample}"
            );
        }
        assert!(text.contains("export default"), "{style}");
        assert!(!dir.join("styles").exists());
    }
}
