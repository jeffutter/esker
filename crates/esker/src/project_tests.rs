use crate::project::*;
use std::path::PathBuf;

fn fixture(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name)
}

fn load_err(name: &str) -> String {
    Video::load(&fixture(name))
        .expect_err("fixture should fail")
        .to_string()
}

#[test]
fn basic_fixture_resolves_every_mark() {
    let v = Video::load(&fixture("project-basic")).expect("load");
    assert_eq!(v.title, "Fixture video");
    assert_eq!(v.size, [1280, 720]);
    let s = &v.scenes[0];
    assert_eq!(s.transition.as_deref(), Some("wipe"));
    assert_eq!(s.cues.len(), 2);
    assert_eq!(s.cues["two-hashes"], 3100);
    assert_eq!(s.cues["repeat"], 7000);
    // "3" heard as "three", "HTTP2" heard as "HTTP two"
    let times = s.words.iter().find(|w| w.caption == "3").unwrap();
    assert_eq!((times.start_ms, times.end_ms), (Some(7500), Some(7900)));
    let http = s.words.iter().find(|w| w.caption == "HTTP2.").unwrap();
    assert_eq!((http.start_ms, http.end_ms), (Some(9000), Some(9500)));
    // acronym aliased to spoken words keeps its caption and spans the alias
    let hash = s.words.iter().find(|w| w.caption == "XXH64").unwrap();
    assert_eq!((hash.start_ms, hash.end_ms), (Some(3800), Some(5000)));
    // heard as three letters: only the start is mapped, spanning the run
    let cpu = s.words.iter().find(|w| w.caption == "CPU").unwrap();
    assert_eq!((cpu.start_ms, cpu.end_ms), (Some(8500), Some(8800)));
    assert_eq!(
        s.breaks,
        vec![Break {
            before_word: 14,
            ms: 1500
        }]
    );
    assert_eq!(v.music[0].gain_db, Some(-18.0));
    assert_eq!(v.effects[0].at_ms, 3400);
}

#[test]
fn resolve_syntax() {
    let v = Video::load(&fixture("project-basic")).unwrap();
    let s = &v.scenes[0];
    assert_eq!(s.resolve("repeat"), Ok(7000));
    assert_eq!(s.resolve("repeat+0.3s"), Ok(7300));
    assert_eq!(s.resolve("two-hashes-200ms"), Ok(2900));
    assert_eq!(s.resolve("two-hashes"), Ok(3100));
    assert_eq!(s.resolve("0.5s"), Ok(500));
    assert_eq!(s.resolve("1200"), Ok(1200));
    assert!(
        s.resolve("repeat-9s")
            .unwrap_err()
            .contains("before the start")
    );
    let e = s.resolve("nope").unwrap_err();
    assert!(
        e.contains("unknown cue \"nope\"") && e.contains("repeat, two-hashes"),
        "{e}"
    );
}

#[test]
fn resolve_cue_names_that_look_like_offsets() {
    let s = Scene {
        id: "s".into(),
        transition: None,
        transition_ms: None,
        tail_ms: None,
        duration: None,
        allow_bleed: false,
        silent: false,
        words: vec![],
        breaks: vec![],
        cues: [("step-2s".to_string(), 5000), ("step".to_string(), 1000)].into(),
    };
    assert_eq!(s.resolve("step-2s"), Ok(5000));
    assert_eq!(s.resolve("step-2s+1s"), Ok(6000));
    assert_eq!(s.resolve("step-500ms"), Ok(500));
    assert!(
        s.resolve("other-2s")
            .unwrap_err()
            .contains("unknown cue \"other-2s\"")
    );
}

#[test]
fn token_normalization() {
    assert_eq!(tokens("XXH64"), ["xxh", "64"]);
    assert_eq!(tokens("HTTP2."), ["http", "2"]);
    assert_eq!(tokens("don't"), ["don", "t"]);
    assert_eq!(
        tokens("X X hash sixty four"),
        ["x", "x", "hash", "sixty", "four"]
    );
    assert!(tokens("-- ...").is_empty());
}

#[test]
fn unresolvable_mark_names_file_and_line() {
    let e = load_err("project-bad-mark");
    assert!(e.contains("scenes/intro/narration.xml:3:"), "{e}");
    assert!(
        e.contains("mark \"gone\"") && e.contains("\"brave\""),
        "{e}"
    );
}

#[test]
fn unsupported_element_names_file_and_line() {
    let e = load_err("project-bad-xml");
    assert!(
        e.contains("scenes/intro/narration.xml:3:") && e.contains("<emphasis>"),
        "{e}"
    );
}

#[test]
fn unknown_cue_in_effect_names_video_toml_line() {
    let e = load_err("project-bad-cue");
    assert!(
        e.contains("video.toml:11:") && e.contains("unknown cue \"nope\""),
        "{e}"
    );
}

#[test]
fn unresolvable_mark_tells_the_user_to_run_voice() {
    let e = load_err("project-bad-mark");
    assert!(e.contains("esker voice"), "{e}");
}

#[test]
fn orphan_takes_lists_takes_without_a_scene_sorted() {
    let tmp = tempfile::tempdir().unwrap();
    let takes = tmp.path().join("takes");
    std::fs::create_dir(&takes).unwrap();
    for f in [
        "intro.words.json",
        "intro.wav",
        "z.wav",
        "old.words.json",
        "notes.txt",
        // A take `voice` is still writing.
        ".intro.wav.Ab12Cd.wav",
        ".new.words.json.Ab12Cd.json",
    ] {
        std::fs::write(takes.join(f), "").unwrap();
    }
    let got = orphan_takes(tmp.path(), &["intro".to_string()]);
    assert_eq!(
        got,
        [
            PathBuf::from("takes/old.words.json"),
            PathBuf::from("takes/z.wav")
        ]
    );
    assert!(orphan_takes(&tmp.path().join("none"), &[]).is_empty());
    assert_eq!(
        orphan_warning(&got[0]),
        "takes/old.words.json has no scene \"old\" in video.toml (delete it)"
    );
}

fn style_project(video_extra: &str, with_style: bool) -> tempfile::TempDir {
    let tmp = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(tmp.path().join("scenes")).unwrap();
    let toml = format!("schema = 1\ntitle = \"t\"\nsize = [320, 180]\nfps = 30\n{video_extra}\n");
    std::fs::write(tmp.path().join("video.toml"), toml).unwrap();
    if with_style {
        let d = tmp.path().join("styles/ink");
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("tokens.css"), ":root { --a: 1; }").unwrap();
        std::fs::write(d.join("STYLE.md"), "x").unwrap();
    }
    tmp
}

#[test]
fn style_key_loads_the_named_style() {
    let tmp = style_project("style = \"ink\"", true);
    let v = Video::load(tmp.path()).expect("load");
    assert_eq!(v.style.unwrap().name, "ink");
    let tmp = style_project("", false);
    assert!(Video::load(tmp.path()).unwrap().style.is_none());
}

#[test]
fn unknown_style_names_video_toml_line() {
    let tmp = style_project("style = \"gone\"", false);
    let e = Video::load(tmp.path()).unwrap_err().to_string();
    assert!(
        e.contains("video.toml:5:") && e.contains("style \"gone\" not found"),
        "{e}"
    );
}

#[test]
fn density_selects_the_styles_compact_css() {
    for (extra, shrunk) in [
        ("", false),
        ("density = \"normal\"", false),
        ("density = \"compact\"", true),
    ] {
        let tmp = style_project(&format!("style = \"ink\"\n{extra}"), true);
        std::fs::write(
            tmp.path().join("styles/ink/compact.css"),
            ":root { --compact: 1; }",
        )
        .unwrap();
        let v = Video::load(tmp.path()).expect("load");
        let loaded = Video::load_style(tmp.path()).expect("load_style");
        for style in [v.style.unwrap(), loaded.unwrap()] {
            assert_eq!(style.tokens_css().contains("--compact"), shrunk, "{extra}");
        }
    }
}

#[test]
fn bad_density_names_video_toml_line() {
    let fail = |extra: &str| {
        let tmp = style_project(extra, false);
        Video::load(tmp.path()).unwrap_err().to_string()
    };
    let e = fail("style = \"paper\"\ndensity = \"tiny\"");
    assert!(e.contains("video.toml:6:") && e.contains("compact"), "{e}");
    let e = fail("density = \"compact\"");
    assert!(
        e.contains("video.toml:5:") && e.contains("needs a style"),
        "{e}"
    );
    // The default spelled out asks for nothing a style has to provide.
    let tmp = style_project("density = \"normal\"", false);
    assert!(Video::load(tmp.path()).unwrap().style.is_none());
}

#[test]
fn a_malformed_project_shape_fails_the_load_with_path_and_fix() {
    let tmp = tempfile::tempdir().unwrap();
    let from = fixture("shape-project");
    let copy = |rel: &str| {
        let to = tmp.path().join(rel);
        std::fs::create_dir_all(to.parent().unwrap()).unwrap();
        std::fs::copy(from.join(rel), to).unwrap();
    };
    for f in [
        "video.toml",
        "scenes/a/narration.xml",
        "scenes/b/narration.xml",
        "scenes/a/scene.ts",
        "scenes/b/scene.ts",
        "scenes/a/index.html",
        "scenes/b/index.html",
        "takes/a.words.json",
        "takes/b.words.json",
    ] {
        copy(f);
    }
    std::fs::create_dir(tmp.path().join("shapes")).unwrap();
    assert!(Video::load(tmp.path()).is_ok());
    std::fs::write(tmp.path().join("shapes/foo.svg"), "<g/>").unwrap();
    let e = Video::load(tmp.path()).unwrap_err().to_string();
    assert!(e.contains("shapes/foo.svg"), "{e}");
    assert!(e.contains("add `<!-- params:"), "{e}");
}

#[test]
fn allow_bleed_loads_defaults_to_false_and_must_be_a_boolean() {
    let dir = fixture("layout-bleed");
    let video = Video::load(&dir).unwrap();
    let flags: Vec<(&str, bool)> = video
        .scenes
        .iter()
        .map(|s| (s.id.as_str(), s.allow_bleed))
        .collect();
    assert_eq!(
        flags,
        [("bleed", true), ("plain", false), ("spectacle", true)]
    );

    let tmp = tempfile::tempdir().unwrap();
    let toml = std::fs::read_to_string(dir.join("video.toml")).unwrap();
    std::fs::write(
        tmp.path().join("video.toml"),
        toml.replacen("allow_bleed = true", "allow_bleed = \"yes\"", 1),
    )
    .unwrap();
    assert!(Video::load(tmp.path()).is_err());
}
