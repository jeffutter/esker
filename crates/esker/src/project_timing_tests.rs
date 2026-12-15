//! `Timing::from_project` and `Timing::resolve`: a project's timing derived from its takes,
//! with no browser. The fixture is written by `fixture()` at 25 fps, where a frame is 40 ms and
//! the durations below land on frame boundaries only after rounding.

use crate::render::Timing;
use std::path::{Path, PathBuf};

/// A 16-bit mono PCM WAV of a 440 Hz tone (silence cannot be loudness-normalised) of `ms` milliseconds.
pub(crate) fn tone_wav(ms: u32) -> Vec<u8> {
    let rate = 8000u32;
    let data = rate * ms / 1000 * 2;
    let mut b = Vec::new();
    b.extend(b"RIFF");
    b.extend((36 + data).to_le_bytes());
    b.extend(b"WAVEfmt ");
    b.extend(16u32.to_le_bytes());
    b.extend(1u16.to_le_bytes());
    b.extend(1u16.to_le_bytes());
    b.extend(rate.to_le_bytes());
    b.extend((rate * 2).to_le_bytes());
    b.extend(2u16.to_le_bytes());
    b.extend(16u16.to_le_bytes());
    b.extend(b"data");
    b.extend(data.to_le_bytes());
    for n in 0..data / 2 {
        let s = (f64::from(n) * 440.0 * std::f64::consts::TAU / f64::from(rate)).sin() * 8000.0;
        b.extend((s as i16).to_le_bytes());
    }
    b
}

fn put(root: &Path, rel: &str, bytes: impl AsRef<[u8]>) {
    let p = root.join(rel);
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, bytes).unwrap();
}

/// Three scenes at 25 fps:
/// - a: take 1980 ms, default tail 700 -> 2680 ms = 67 frames, plus b's crossfade = 85 frames
/// - b: take 2010 ms, default tail -> 2710 ms = 67.75 -> 68 frames = 2720 ms, plus c's wipe
///   = 78 frames; crossfade 700 ms = 17.5 -> 18 frames = 720 ms
/// - c: take 1000 ms, tail 1000 -> 2000 ms = 50 frames; wipe 400 ms = 10 frames
///
/// Starts: a 0, b 2680, c 2680 + 2720 = 5400. Total 7400 ms.
fn fixture(root: &Path) {
    put(
        root,
        "video.toml",
        r#"schema = 1
title = "Timed"
size = [320, 180]
fps = 25

[[scene]]
id = "a"

[[scene]]
id = "b"
transition = "crossfade"

[[scene]]
id = "c"
transition = "wipe"
transition_ms = 400
tail_ms = 1000

[[effect]]
file = "tick.wav"
at = "b:go+0.2s"
"#,
    );
    for (id, ms) in [("a", 1980), ("b", 2010), ("c", 1000)] {
        put(
            root,
            &format!("scenes/{id}/index.html"),
            "<!doctype html><meta charset=\"utf-8\"><body style=\"margin:0;background:#fff\"><script type=\"module\" src=\"/__runtime.js\"></script>",
        );
        put(
            root,
            &format!("scenes/{id}/scene.ts"),
            format!(
                "export default {{ mount(root: ShadowRoot) {{ root.innerHTML = `<h1>{id}</h1>`; }} }};\n"
            ),
        );
        let mark = if id == "b" { "<mark name=\"go\"/>" } else { "" };
        put(
            root,
            &format!("scenes/{id}/narration.xml"),
            format!("<speak>Hello {mark}world</speak>"),
        );
        put(
            root,
            &format!("takes/{id}.words.json"),
            r#"{"text_hash":"t","voice_hash":"v","words":[
                {"word":"Hello","start_ms":100,"end_ms":300},
                {"word":"world","start_ms":500,"end_ms":900}]}"#,
        );
        put(root, &format!("takes/{id}.wav"), tone_wav(ms));
    }
    put(root, "tick.wav", tone_wav(100));
}

pub(crate) fn project() -> (tempfile::TempDir, PathBuf) {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("proj");
    fixture(&dir);
    (tmp, dir)
}

#[test]
fn scene_frames_are_the_take_plus_tail_plus_the_outgoing_transition() {
    let (_tmp, dir) = project();
    let t = Timing::from_project(&dir).unwrap();
    assert_eq!(t.size, (320, 180));
    assert_eq!(t.fps, 25);
    let frames: Vec<u32> = t.scenes.iter().map(|s| s.frames).collect();
    assert_eq!(frames, [85, 78, 50]);
    assert_eq!(t.scenes[0].dir, dir.join("scenes/a"));
    assert!(t.missing_takes.is_empty(), "{:?}", t.missing_takes);
}

#[test]
fn transitions_become_overlap_frames() {
    let (_tmp, dir) = project();
    let t = Timing::from_project(&dir).unwrap();
    let overlaps: Vec<u32> = t.scenes.iter().map(|s| s.overlap_frames).collect();
    assert_eq!(overlaps, [0, 18, 10]);
    assert_eq!(t.total_frames(), (85 + 78 + 50 - 18 - 10) as usize);
}

#[test]
fn narration_and_effects_start_where_their_scene_starts_after_the_overlaps() {
    let (_tmp, dir) = project();
    let plan = Timing::from_project(&dir).unwrap().audio.unwrap();
    let starts: Vec<u64> = plan.narration.iter().map(|n| n.start_ms).collect();
    assert_eq!(starts, [0, 2680, 5400]);
    assert_eq!(plan.narration[1].path, dir.join("takes/b.wav"));
    // The cue "go" is the word "world", at 500 ms in the scene, plus 0.2 s, plus scene b's start.
    assert_eq!(plan.effects.len(), 1);
    assert_eq!(plan.effects[0].at_ms, 2680 + 500 + 200);
    // The last frame of the video is the end of the last scene.
    assert_eq!(plan.total_ms, 5400 + 2000);
}

#[test]
fn the_next_take_waits_tail_ms_after_the_previous_one_for_a_transition_and_a_cut() {
    for cut in [false, true] {
        let (_tmp, dir) = project();
        if cut {
            let toml = dir.join("video.toml");
            let text = std::fs::read_to_string(&toml).unwrap();
            let text = text.replace("transition = \"crossfade\"\n", "");
            std::fs::write(&toml, text).unwrap();
        }
        let t = Timing::from_project(&dir).unwrap();
        assert_eq!(t.scenes[1].overlap_frames, if cut { 0 } else { 18 });
        let plan = t.audio.unwrap();
        // (take, tail) of each scene that has a successor.
        for (i, (take_ms, tail_ms)) in [(1980, 700), (2010, 700)].into_iter().enumerate() {
            let gap = plan.narration[i + 1].start_ms - (plan.narration[i].start_ms + take_ms);
            // At least the tail, and less than one 40 ms frame more.
            assert!(
                (tail_ms..tail_ms + 40).contains(&gap),
                "cut {cut}, after scene {i}: {gap} ms"
            );
        }
    }
}

#[test]
fn a_missing_take_wav_warns_and_lasts_as_long_as_its_words() {
    let (_tmp, dir) = project();
    std::fs::remove_file(dir.join("takes/a.wav")).unwrap();
    let t = Timing::from_project(&dir).unwrap();
    // The last word ends at 900 ms; 900 + 700 tail = 1600 ms = 40 frames, plus b's 18.
    assert_eq!(t.scenes[0].frames, 58);
    assert_eq!(t.missing_takes, ["a"]);
    let plan = t.audio.unwrap();
    assert_eq!(plan.narration.len(), 2);
}

#[test]
fn a_scene_with_no_index_html_is_an_input_error() {
    let (_tmp, dir) = project();
    std::fs::remove_file(dir.join("scenes/b/index.html")).unwrap();
    let e = Timing::from_project(&dir).unwrap_err();
    assert!(e.message.contains("scene 1"), "{}", e.message);
    assert!(e.message.contains("has no index.html"), "{}", e.message);
    assert_eq!(e.category, belay_core::Category::Invalid);
}

#[test]
fn a_transition_longer_than_the_scene_is_refused_with_the_fix() {
    let (_tmp, dir) = project();
    let toml = dir.join("video.toml");
    let text = std::fs::read_to_string(&toml).unwrap();
    std::fs::write(
        &toml,
        text.replace("transition_ms = 400", "transition_ms = 4000"),
    )
    .unwrap();
    let e = Timing::from_project(&dir).unwrap_err();
    assert!(
        e.message.contains("transitions in and out"),
        "{}",
        e.message
    );
    assert!(e.message.contains("tail_ms"), "{}", e.message);
}

#[test]
fn a_wav_without_its_words_json_keeps_path_and_line() {
    let (_tmp, dir) = project();
    std::fs::remove_file(dir.join("takes/a.words.json")).unwrap();
    let e = Timing::from_project(&dir).unwrap_err();
    assert!(e.message.contains("a.words.json:1:"), "{}", e.message);
    assert_eq!(e.category, belay_core::Category::Invalid);
}

#[test]
fn a_malformed_words_json_keeps_path_and_line() {
    let (_tmp, dir) = project();
    std::fs::write(dir.join("takes/a.words.json"), "{ nope").unwrap();
    let e = Timing::from_project(&dir).unwrap_err();
    assert!(e.message.contains("a.words.json:1:"), "{}", e.message);
    assert_eq!(e.category, belay_core::Category::Invalid);
}

#[test]
fn a_scene_with_no_take_loads_with_placeholder_words() {
    let (_tmp, dir) = project();
    std::fs::remove_file(dir.join("takes/b.words.json")).unwrap();
    std::fs::remove_file(dir.join("takes/b.wav")).unwrap();
    let v = crate::project::Video::load(&dir).unwrap();
    let b = v.scenes.iter().find(|s| s.id == "b").unwrap();
    // "Hello" then "world", 300 ms each; the mark sits on "world".
    assert_eq!(b.resolve("go").unwrap(), 300);
    let t = Timing::from_project(&dir).unwrap();
    assert_eq!(t.missing_takes, ["b"]);
}

#[test]
fn a_hand_added_scene_passes_load() {
    let (_tmp, dir) = project();
    let toml = std::fs::read_to_string(dir.join("video.toml")).unwrap();
    put(
        &dir,
        "video.toml",
        format!("{toml}\n[[scene]]\nid = \"d\"\n"),
    );
    put(&dir, "scenes/d/index.html", "<!doctype html>");
    put(&dir, "scenes/d/scene.ts", "export default {};\n");
    put(&dir, "scenes/d/narration.xml", "<speak>One two</speak>");
    crate::project::Video::load(&dir).unwrap();
}

#[test]
fn resolve_takes_a_directory_a_video_toml_or_a_timing_file() {
    let (_tmp, dir) = project();
    let by_dir = Timing::resolve(&dir).unwrap();
    let by_toml = Timing::resolve(&dir.join("video.toml")).unwrap();
    assert_eq!(by_dir, by_toml);
    assert_eq!(by_dir.scenes.len(), 3);

    // Any other .toml is the hand-written timing file, parsed as before.
    put(
        &dir,
        "timing.toml",
        "schema = 1\nsize = [64, 36]\nfps = 10\n[[scene]]\ndir = \"scenes/a\"\nduration_ms = 1000\n",
    );
    let by_file = Timing::resolve(&dir.join("timing.toml")).unwrap();
    assert_eq!(by_file.size, (64, 36));
    assert_eq!(by_file.scenes.len(), 1);
    assert!(by_file.audio.is_none());
}
