use std::path::Path;

use crate::init;
use crate::project::{Script, Video};
use crate::render::Timing;
use belay_core::Category;

fn init_into(parent: &Path) -> std::path::PathBuf {
    let dir = parent.join("proj");
    init::run(&dir, false).unwrap();
    dir
}

#[test]
fn writes_the_expected_file_set() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("nested/proj");
    let files = init::run(&dir, false).unwrap();
    let names: Vec<String> = files.iter().map(|f| f.display().to_string()).collect();
    assert_eq!(
        names,
        [
            "scenes/intro/index.html",
            "scenes/intro/narration.xml",
            "scenes/intro/scene.ts",
            "scenes/kit/index.html",
            "scenes/kit/narration.xml",
            "scenes/kit/scene.ts",
            "scenes/outro/index.html",
            "scenes/outro/narration.xml",
            "scenes/outro/scene.ts",
            "styles/paper/STYLE.md",
            "styles/paper/compact.css",
            "styles/paper/fonts/caveat-700.woff2",
            "styles/paper/fonts/nunito-400.woff2",
            "styles/paper/scenes/before-after/scene.ts",
            "styles/paper/scenes/cutaway/scene.ts",
            "styles/paper/scenes/title/scene.ts",
            "styles/paper/tokens.css",
            "takes/intro.words.json",
            "takes/kit.words.json",
            "takes/outro.words.json",
            "video.toml",
        ]
    );
    for f in &files {
        assert!(dir.join(f).is_file(), "{}", f.display());
    }
}

#[test]
fn the_project_loads_and_every_cue_resolves() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = init_into(tmp.path());
    let video = Video::load(&dir).unwrap();
    assert_eq!(video.scenes.len(), 3);
    assert_eq!(video.scenes[1].transition.as_deref(), Some("crossfade"));
    assert!(video.scenes[0].cues.contains_key("subtitle"));
    assert!(video.scenes[1].cues.contains_key("draw"));
    // Placeholder words are spread evenly, so cues are in narration order.
    assert!(video.scenes[0].cues["subtitle"] > 0);
}

#[test]
fn the_project_derives_its_timing_without_a_timing_file() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = init_into(tmp.path());
    assert!(!dir.join("timing.toml").exists());
    let timing = Timing::resolve(&dir).unwrap();
    assert_eq!(timing.size, (1280, 720));
    assert_eq!(timing.fps, 30);
    assert_eq!(timing.scenes.len(), 3);
    assert!(timing.scenes[0].transition.is_none());
    assert!(timing.scenes[1].transition.is_some());
    assert!(timing.scenes[2].transition.is_none());
    // Placeholder takes have no WAV, so the sample warns that it has no narration.
    assert_eq!(timing.missing_takes, ["intro", "kit", "outro"]);
    // Each scene outlasts its placeholder narration.
    let script = Script::load(&dir).unwrap();
    for (scene, t) in script.scenes.iter().zip(&timing.scenes) {
        let words: usize = scene
            .segments
            .iter()
            .map(|s| s.text.split_whitespace().count())
            .sum();
        assert!(u64::from(t.frames) * 1000 / 30 > words as u64 * 300);
    }
}

#[test]
fn a_directory_holding_an_unrelated_file_is_accepted_and_keeps_it() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("proj");
    std::fs::create_dir(&dir).unwrap();
    std::fs::write(dir.join("keep.txt"), "mine").unwrap();
    init::run(&dir, false).unwrap();
    assert_eq!(
        std::fs::read_to_string(dir.join("keep.txt")).unwrap(),
        "mine"
    );
    assert!(dir.join("video.toml").is_file());
}

#[test]
fn refuses_to_overwrite_a_sample_file_and_writes_nothing() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("proj");
    std::fs::create_dir(&dir).unwrap();
    std::fs::write(dir.join("video.toml"), "mine").unwrap();
    let e = init::run(&dir, false).unwrap_err();
    assert_eq!(e.category, Category::Refused);
    assert_eq!(
        std::fs::read_to_string(dir.join("video.toml")).unwrap(),
        "mine"
    );
    assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1);
    // No scratch directory is left beside it.
    assert_eq!(std::fs::read_dir(tmp.path()).unwrap().count(), 1);
}

#[cfg(unix)]
#[test]
fn refuses_a_symlink_below_the_target_and_writes_through_nothing() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("proj");
    let elsewhere = tmp.path().join("elsewhere");
    std::fs::create_dir(&dir).unwrap();
    std::fs::create_dir(&elsewhere).unwrap();
    std::os::unix::fs::symlink(&elsewhere, dir.join("scenes")).unwrap();
    let e = init::run(&dir, false).unwrap_err();
    assert_eq!(e.category, Category::Refused);
    assert_eq!(std::fs::read_dir(&elsewhere).unwrap().count(), 0);
    assert!(!dir.join("video.toml").exists());
}

#[cfg(unix)]
#[test]
fn refuses_a_dangling_symlink_at_a_sample_path() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("proj");
    std::fs::create_dir(&dir).unwrap();
    std::os::unix::fs::symlink(tmp.path().join("nowhere"), dir.join("video.toml")).unwrap();
    let e = init::run(&dir, false).unwrap_err();
    assert_eq!(e.category, Category::Refused);
    assert!(!tmp.path().join("nowhere").exists());
}

#[test]
fn accepts_an_existing_empty_directory() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("proj");
    std::fs::create_dir(&dir).unwrap();
    init::run(&dir, false).unwrap();
    assert!(dir.join("video.toml").is_file());
    assert_eq!(std::fs::read_dir(tmp.path()).unwrap().count(), 1);
}

#[test]
fn refuses_a_file_path() {
    let tmp = tempfile::tempdir().unwrap();
    let file = tmp.path().join("f");
    std::fs::write(&file, "x").unwrap();
    assert_eq!(
        init::run(&file, false).unwrap_err().category,
        Category::Invalid
    );
}

#[test]
fn sample_scenes_use_the_documented_parameter_name_and_no_stale_claims() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = init_into(tmp.path());
    for id in ["intro", "kit", "outro"] {
        let ts = std::fs::read_to_string(dir.join("scenes").join(id).join("scene.ts")).unwrap();
        assert!(ts.contains("mount(root, scene)"), "{id}");
        assert!(!ts.contains("ctx"), "{id}");
        assert!(!ts.contains("do not work"), "{id}");
        assert_no_numbers_claim(id, &ts);
    }
    assert_no_numbers_claim("scene.d.ts", crate::contract::SCENE_DTS);
    let intro = std::fs::read_to_string(dir.join("scenes/intro/scene.ts")).unwrap();
    assert!(intro.contains("at: \"subtitle\""));
}

/// Kit options take cue strings, so no text may say they take numbers only. Comment markers
/// and line breaks are dropped first, because the claim may wrap.
fn assert_no_numbers_claim(name: &str, text: &str) {
    let words: Vec<&str> = text
        .split_whitespace()
        .filter(|w| !matches!(*w, "//" | "*"))
        .collect();
    assert!(!words.join(" ").contains("take numbers"), "{name}");
}

#[test]
fn kit_scene_follows_the_layout_guidance() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = init_into(tmp.path());
    let ts = std::fs::read_to_string(dir.join("scenes/kit/scene.ts")).unwrap();
    for w in ["display: grid", "padding: 64px", "figcaption"] {
        assert!(ts.contains(w), "{w}");
    }
    // Only the root frame is absolutely positioned.
    assert_eq!(ts.matches("position: absolute").count(), 1);
}

#[test]
fn the_project_names_the_paper_style_and_carries_an_editable_copy() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = init_into(tmp.path());
    let toml = std::fs::read_to_string(dir.join("video.toml")).unwrap();
    assert!(toml.contains("style = \"paper\""), "{toml}");
    let video = Video::load(&dir).unwrap();
    assert_eq!(video.style.as_ref().unwrap().name, "paper");
    assert!(dir.join("styles/paper/tokens.css").is_file());
    assert!(dir.join("styles/paper/STYLE.md").is_file());
}

#[test]
fn sample_scenes_take_colours_from_tokens_only() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = init_into(tmp.path());
    for id in ["intro", "kit", "outro"] {
        let ts = std::fs::read_to_string(dir.join("scenes").join(id).join("scene.ts")).unwrap();
        assert!(ts.contains("var(--color-bg)"), "{id}");
        assert!(
            !ts.replace("#verbs", "").contains('#'),
            "{id}: a raw colour"
        );
    }
}

#[test]
fn blank_writes_one_empty_scene_and_refuses_a_second_run() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("proj");
    let files = init::run(&dir, true).unwrap();
    let names: Vec<String> = files.iter().map(|f| f.display().to_string()).collect();
    let (style, project): (Vec<String>, Vec<String>) =
        names.into_iter().partition(|n| n.starts_with("styles/"));
    assert_eq!(
        project,
        [
            "scenes/main/index.html",
            "scenes/main/narration.xml",
            "scenes/main/scene.ts",
            "takes/main.words.json",
            "video.toml",
        ]
    );
    assert!(style.contains(&"styles/paper/tokens.css".to_string()));
    let video = Video::load(&dir).unwrap();
    let ids: Vec<&str> = video.scenes.iter().map(|s| s.id.as_str()).collect();
    assert_eq!(ids, ["main"]);
    assert!(video.scenes[0].cues.is_empty());
    assert_eq!(video.style.as_ref().unwrap().name, "paper");
    let ts = std::fs::read_to_string(dir.join("scenes/main/scene.ts")).unwrap();
    assert!(ts.contains("page(scene, "), "starts from the kit's page");
    assert!(!ts.contains('#'), "a raw colour");
    let again = init::run(&dir, true).unwrap_err();
    assert_eq!(again.category, Category::Refused);
}
