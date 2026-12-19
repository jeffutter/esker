//! The `[beats]` grid: scene `duration` in bars and beats, and how scene starts follow it.
//! Starts are the single `scene_starts(scene_durations(..))`; render, audio, captions and
//! preview all read the same call, which `consumers_agree_on_starts` pins.

use crate::mix::{overlaps_ms, scene_durations, scene_starts};
use crate::project::{Length, Video};
use crate::project_timing_tests::tone_wav;
use crate::render::Timing;
use std::path::{Path, PathBuf};

fn put(root: &Path, rel: &str, bytes: impl AsRef<[u8]>) {
    let p = root.join(rel);
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, bytes).unwrap();
}

/// A project of `fps` and a `[beats]` body (empty for none) with one scene per `(id, extra)`;
/// `extra` is raw TOML lines for the scene. Scene pages exist; narration only where a test adds it.
fn project(fps: u32, beats: &str, scenes: &[(&str, &str)]) -> (tempfile::TempDir, PathBuf) {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("proj");
    let mut toml = format!("schema = 1\ntitle = \"B\"\nsize = [320, 180]\nfps = {fps}\n\n");
    if !beats.is_empty() {
        toml += &format!("[beats]\n{beats}\n\n");
    }
    for (id, extra) in scenes {
        toml += &format!("[[scene]]\nid = \"{id}\"\n{extra}\n\n");
        put(&dir, &format!("scenes/{id}/index.html"), "<!doctype html>");
        put(
            &dir,
            &format!("scenes/{id}/scene.ts"),
            "export default {};\n",
        );
    }
    put(&dir, "video.toml", toml);
    (tmp, dir)
}

fn starts(dir: &Path) -> Vec<u64> {
    let video = Video::load(dir).unwrap();
    let d = scene_durations(dir, &video).unwrap();
    scene_starts(&d.ms, &overlaps_ms(&video))
}

#[test]
fn beats_table_and_beat_lengths_load() {
    let (_t, dir) = project(
        30,
        "bpm = 120\nbeats_per_bar = 3\noffset_ms = 250",
        &[
            ("a", "duration = \"2 bars\""),
            ("b", "duration = \"1.5 beats\""),
        ],
    );
    let v = Video::load(&dir).unwrap();
    let b = v.beats.unwrap();
    assert_eq!((b.bpm, b.beats_per_bar, b.offset_ms), (120.0, 3, 250));
    assert_eq!(v.scenes[0].duration, Some(Length::Beats(6.0)));
    assert_eq!(v.scenes[1].duration, Some(Length::Beats(1.5)));
}

#[test]
fn a_hundred_and_twenty_one_beat_scenes_do_not_drift() {
    // 128 BPM is 468.75 ms a beat; at 30 fps that is 14.06 frames, so rounding each scene
    // separately would drift by more than half a frame within 100 scenes.
    let scenes: Vec<(String, &str)> = (0..120)
        .map(|i| (format!("s{i}"), "duration = \"1 beat\""))
        .collect();
    let refs: Vec<(&str, &str)> = scenes.iter().map(|(a, b)| (a.as_str(), *b)).collect();
    let (_t, dir) = project(30, "bpm = 128", &refs);
    let s = starts(&dir);
    assert_eq!(s.len(), 120);
    for (k, start) in s.iter().enumerate() {
        let ideal = k as f64 * 468.75;
        assert!(
            (*start as f64 - ideal).abs() <= 1000.0 / 30.0 / 2.0 + 0.5, // half a frame, plus ms rounding
            "scene {k} starts at {start}, ideal {ideal}"
        );
    }
}

#[test]
fn transitions_into_and_out_of_a_bar_scene_leave_starts_on_the_grid() {
    let cut = [
        ("a", "duration = \"1 bar\""),
        ("b", "duration = \"2 bars\""),
        ("c", "duration = \"1 bar\""),
    ];
    let fade = [
        ("a", "duration = \"1 bar\""),
        (
            "b",
            "duration = \"2 bars\"\ntransition = \"crossfade\"\ntransition_ms = 400",
        ),
        (
            "c",
            "duration = \"1 bar\"\ntransition = \"wipe\"\ntransition_ms = 300",
        ),
    ];
    let (_t1, d1) = project(30, "bpm = 120", &cut);
    let (_t2, d2) = project(30, "bpm = 120", &fade);
    // 120 BPM, 4/4: a bar is 2000 ms.
    assert_eq!(starts(&d1), [0, 2000, 6000]);
    assert_eq!(starts(&d2), [0, 2000, 6000]);
}

#[test]
fn a_scene_after_an_off_grid_one_absorbs_the_gap_and_the_next_start_is_on_the_grid() {
    let (_t, dir) = project(
        30,
        "bpm = 120",
        &[
            ("n", ""),
            ("a", "duration = \"2 beats\""),
            ("b", "duration = \"1 beat\""),
        ],
    );
    put(&dir, "scenes/n/narration.xml", "<speak>Hello world</speak>");
    put(&dir, "takes/n.wav", tone_wav(1000));
    put(
        &dir,
        "takes/n.words.json",
        r#"{"text_hash":"t","voice_hash":"v","words":[
            {"word":"Hello","start_ms":100,"end_ms":300},
            {"word":"world","start_ms":500,"end_ms":900}]}"#,
    );
    // The narrated scene ends at 1000 + 700 ms = 1700 ms, off the 500 ms grid. Scene a runs to
    // 2 beats after the next beat (2000 ms), which is 3000 ms.
    assert_eq!(starts(&dir), [0, 1700, 3000]);
}

#[test]
fn the_first_scene_covers_the_offset() {
    // 20 fps: 50 ms frames, so 750 and 1250 ms are whole frames.
    let (_t, dir) = project(
        20,
        "bpm = 120\noffset_ms = 250",
        &[
            ("a", "duration = \"1 beat\""),
            ("b", "duration = \"1 beat\""),
            ("c", "duration = \"1 beat\""),
        ],
    );
    // a lasts offset + 1 beat; every later start is one beat after the downbeat.
    let s = starts(&dir);
    assert_eq!(s, [0, 750, 1250]);
}

#[test]
fn a_project_without_beats_is_timed_as_before() {
    let (_t, dir) = project(
        25,
        "",
        &[("a", "duration = \"1030ms\""), ("b", "duration = \"2s\"")],
    );
    let video = Video::load(&dir).unwrap();
    assert!(video.beats.is_none());
    // 1030 ms at 25 fps is 25.75 -> 26 frames = 1040 ms.
    assert_eq!(starts(&dir), [0, 1040]);
}

fn load_error(fps_beats: &str, scene: &str) -> String {
    let (_t, dir) = project(30, fps_beats, &[("a", scene)]);
    Video::load(&dir).unwrap_err().to_string()
}

#[test]
fn a_beat_length_without_a_tempo_names_the_line_and_the_scene() {
    let e = load_error("", "duration = \"2 bars\"");
    assert!(e.contains("video.toml:7"), "{e}");
    assert!(e.contains("scene a") && e.contains("[beats]"), "{e}");
}

#[test]
fn an_invalid_tempo_names_the_line() {
    for beats in ["bpm = 0", "bpm = -90", "bpm = 5000"] {
        let e = load_error(beats, "duration = \"1 bar\"");
        assert!(
            e.contains("video.toml:7") && e.contains("bpm"),
            "{beats}: {e}"
        );
    }
    let e = load_error("bpm = 120\nbeats_per_bar = 0", "duration = \"1 bar\"");
    assert!(
        e.contains("video.toml:8") && e.contains("beats_per_bar"),
        "{e}"
    );
}

#[test]
fn a_beat_scene_shorter_than_a_frame_or_a_transition_is_an_error_not_a_panic() {
    // 1 beat at 1000 BPM is 60 ms; a 700 ms crossfade into the next scene cannot fit.
    let (_t, dir) = project(
        30,
        "bpm = 1000",
        &[
            ("a", "duration = \"1 beat\""),
            ("b", "duration = \"1 bar\"\ntransition = \"crossfade\""),
        ],
    );
    assert!(Timing::from_project(&dir).is_err());
}

#[test]
fn consumers_agree_on_starts() {
    let (_t, dir) = project(
        30,
        "bpm = 128",
        &[
            ("a", "duration = \"1 bar\""),
            (
                "b",
                "duration = \"3 beats\"\ntransition = \"crossfade\"\ntransition_ms = 400",
            ),
            ("c", "duration = \"1 bar\""),
        ],
    );
    let expect = starts(&dir);
    let t = Timing::from_project(&dir).unwrap();
    // Render's frame starts: each scene's frames less the next scene's overlap.
    let mut at = 0u32;
    let mut frame_starts = Vec::new();
    for (i, s) in t.scenes.iter().enumerate() {
        frame_starts.push(at);
        at += s.frames - t.scenes.get(i + 1).map_or(0, |n| n.overlap_frames);
    }
    for (frame, ms) in frame_starts.iter().zip(&expect) {
        assert!((f64::from(*frame) * 1000.0 / 30.0 - *ms as f64).abs() < 1.0);
    }
}
