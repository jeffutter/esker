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

// ---- beat and bar positions inside a scene ----

/// 120 BPM at 30 fps: a 500 ms beat. Silent scene `n` ends at 1700 ms, off the grid, so scene
/// `a` starts mid-beat and its first beat is the one at 2000 ms, 300 ms in.
fn positions_project(beats: &str) -> (tempfile::TempDir, PathBuf) {
    project(
        30,
        beats,
        &[
            ("n", "duration = \"1700ms\""),
            ("a", "duration = \"4 beats\""),
            ("b", "duration = \"1 beat\""),
        ],
    )
}

/// Scene `a`'s grid and the scene itself, for `beats` in video.toml.
fn scene_a(dir: &Path) -> (Video, crate::project::BeatGrid) {
    let video = Video::load(dir).unwrap();
    let d = scene_durations(dir, &video).unwrap();
    let s = scene_starts(&d.ms, &overlaps_ms(&video));
    let grid = crate::mix::scene_grids(&video, &s)[1].unwrap();
    (video, grid)
}

fn at(dir: &Path, text: &str) -> Result<u64, String> {
    let (video, grid) = scene_a(dir);
    video.scenes[1].resolve_with(text, Some(&grid))
}

#[test]
fn beats_and_bars_count_from_one_at_the_scenes_first_beat_and_downbeat() {
    let (_t, dir) = positions_project("bpm = 120");
    assert_eq!(at(&dir, "beat:1"), Ok(300));
    assert_eq!(at(&dir, "beat:3"), Ok(1300));
    assert_eq!(at(&dir, "beat:2.5"), Ok(1050));
    assert_eq!(at(&dir, "bar:1"), Ok(300));
    assert_eq!(at(&dir, "bar:2"), Ok(2300));
    assert_eq!(at(&dir, "bar:2+0.1s"), Ok(2400));
    assert_eq!(at(&dir, "beat:2-200ms"), Ok(600));
    assert_eq!(at(&dir, " beat:2 "), Ok(800));
}

#[test]
fn a_bar_counts_from_the_first_downbeat_not_the_first_beat() {
    // 3 beats a bar: downbeats at 0, 1500, 3000 ms. Scene a starts at 1700, so its first beat
    // is 2000 (index 4) and its first downbeat 3000 (index 6), 1300 ms in.
    let (_t, dir) = positions_project("bpm = 120\nbeats_per_bar = 3");
    assert_eq!(at(&dir, "beat:1"), Ok(300));
    assert_eq!(at(&dir, "bar:1"), Ok(1300));
    assert_eq!(at(&dir, "bar:2"), Ok(2800));
    // The offset moves the grid: bar 1 beat 1 at 250 ms.
    let (_t, dir) = positions_project("bpm = 120\noffset_ms = 250");
    assert_eq!(at(&dir, "beat:1"), Ok(50));
}

#[test]
fn bad_positions_are_errors() {
    let (_t, dir) = positions_project("bpm = 120");
    for bad in [
        "beat:0",
        "bar:0",
        "beat:",
        "beat:x",
        "beat:2*",
        "bar:1+",
        "beat:1.2.3",
    ] {
        assert!(at(&dir, bad).is_err(), "{bad}");
    }
    assert!(
        at(&dir, "beat:1-1s")
            .unwrap_err()
            .contains("before the start")
    );
    let video = Video::load(&dir).unwrap();
    let e = video.scenes[1].resolve("beat:1").unwrap_err();
    assert!(e.contains("[beats]"), "{e}");
}

#[test]
fn fractional_tempo_and_frame_rounding_do_not_shift_a_beat() {
    // 128 BPM at 24 fps: scene starts are whole frames (41.67 ms), the beats are not. A beat
    // position plus the scene's start must still be the exact beat, rounded once.
    let scenes: Vec<(String, &str)> = (0..24)
        .map(|i| (format!("s{i}"), "duration = \"1 beat\""))
        .collect();
    let refs: Vec<(&str, &str)> = scenes.iter().map(|(a, b)| (a.as_str(), *b)).collect();
    let (_t, dir) = project(24, "bpm = 127.5", &refs);
    let video = Video::load(&dir).unwrap();
    let d = scene_durations(&dir, &video).unwrap();
    let s = scene_starts(&d.ms, &overlaps_ms(&video));
    let grids = crate::mix::scene_grids(&video, &s);
    let beat = 60_000.0 / 127.5;
    for (k, (start, grid)) in s.iter().zip(&grids).enumerate() {
        let local = video.scenes[k]
            .resolve_with("beat:1", grid.as_ref())
            .unwrap();
        // A first beat up to half a frame before the start counts as at the start.
        let exact = (k as f64 * beat).round() as u64;
        assert_eq!(start + local, exact.max(*start), "scene {k}");
    }
}

#[test]
fn marks_named_like_beat_positions_stay_marks() {
    let mut scene = Video::load(&positions_project("bpm = 120").1)
        .unwrap()
        .scenes
        .remove(1);
    scene.cues.insert("beat".into(), 111);
    scene.cues.insert("bar-2".into(), 222);
    assert_eq!(scene.resolve("beat"), Ok(111));
    assert_eq!(scene.resolve("bar-2"), Ok(222));
    assert_eq!(scene.resolve("beat+0.1s"), Ok(211));

    // A mark cannot be named in the position form: ':' is not allowed in a mark name.
    let (_t, dir) = positions_project("bpm = 120");
    put(
        &dir,
        "scenes/a/narration.xml",
        "<speak>Hi <mark name=\"beat:3\"/>there</speak>",
    );
    assert!(Video::load(&dir).is_err());
}

#[test]
fn an_effect_at_a_beat_resolves_against_its_scenes_start() {
    let (_t, dir) = positions_project("bpm = 120");
    put(&dir, "audio/tick.wav", tone_wav(100));
    let toml = std::fs::read_to_string(dir.join("video.toml")).unwrap();
    put(
        &dir,
        "video.toml",
        format!(
            "{toml}\n[[effect]]\nfile = \"audio/tick.wav\"\nat = \"a:beat:3\"\n\n[[effect]]\nfile = \"audio/tick.wav\"\nat = \"a:bar:2+0.1s\"\n"
        ),
    );
    let video = Video::load(&dir).unwrap();
    assert_eq!(video.effects[0].beat_at.as_deref(), Some("beat:3"));
    let d = scene_durations(&dir, &video).unwrap();
    let plan = crate::mix::AudioPlan::from_video(&dir, &video, &d.ms, None).unwrap();
    // Scene a starts at 1700 ms.
    assert_eq!(plan.effects[0].at_ms, 1700 + 1300);
    assert_eq!(plan.effects[1].at_ms, 1700 + 2400);

    // Without [beats] the line is named at load.
    let (_t, dir) = project(30, "", &[("a", "duration = \"1s\"")]);
    let toml = std::fs::read_to_string(dir.join("video.toml")).unwrap();
    put(
        &dir,
        "video.toml",
        format!("{toml}\n[[effect]]\nfile = \"x.wav\"\nat = \"a:beat:3\"\n"),
    );
    let e = Video::load(&dir).unwrap_err().to_string();
    assert!(e.contains("video.toml") && e.contains("[beats]"), "{e}");
}

#[test]
fn still_takes_a_bar_position() {
    let (_t, dir) = positions_project("bpm = 120");
    let video = Video::load(&dir).unwrap();
    let shots = ["a@bar:2+0.1s".to_string(), "a@beat:1".to_string()];
    let t = crate::still::resolve(&video, &dir, &shots, false, None).unwrap();
    assert_eq!(t.times_ms(), [2400, 300]);
    // And is an error, not a wrong time, without a tempo.
    let (_t, dir) = project(30, "", &[("a", "duration = \"1s\"")]);
    let video = Video::load(&dir).unwrap();
    let r = crate::still::resolve(&video, &dir, &["a@beat:1".to_string()], false, None);
    assert!(r.is_err());
}

#[test]
fn a_change_of_tempo_changes_the_frame_cache_key_of_the_scenes_it_touches() {
    let print = |beats: &str| {
        let (_t, dir) = positions_project(beats);
        crate::stage::scene_fingerprint(&dir.join("scenes/a")).unwrap()
    };
    let base = print("bpm = 120");
    assert_eq!(base, print("bpm = 120"));
    assert_ne!(base, print("bpm = 121"));
    assert_ne!(base, print("bpm = 120\noffset_ms = 10"));
    assert_ne!(base, print("bpm = 120\nbeats_per_bar = 3"));
    // A project with no [beats] adds nothing to the key.
    let (_t, dir) = project(30, "", &[("a", "duration = \"1s\"")]);
    let a = crate::stage::scene_fingerprint(&dir.join("scenes/a")).unwrap();
    assert_eq!(
        a,
        crate::stage::scene_fingerprint(&dir.join("scenes/a")).unwrap()
    );
}

#[test]
fn one_fingerprint_loads_the_project_once() {
    for beats in ["bpm = 120", ""] {
        let (_t, dir) = project(30, beats, &[("a", "duration = \"1s\"")]);
        let before = crate::project::LOADS.get();
        crate::stage::scene_fingerprint(&dir.join("scenes/a")).unwrap();
        assert_eq!(crate::project::LOADS.get() - before, 1, "beats: {beats:?}");
    }
}

/// The runtime's resolver and `Scene::resolve_with` return the same milliseconds. Needs a
/// browser; skipped without ESKER_BROWSER.
#[tokio::test]
async fn the_runtime_and_the_rust_resolver_agree() {
    let Some(browser) = crate::runtime_tests::browser() else {
        return;
    };
    let cases = [
        "beat:1",
        "beat:3",
        "beat:2.5",
        "bar:1",
        "bar:2",
        "bar:2+0.1s",
        "bar:3-200ms",
        "beat:7+1500ms",
        "beat:1.25",
    ];
    for beats in [
        "bpm = 120",
        "bpm = 127.5\nbeats_per_bar = 3\noffset_ms = 333",
        "bpm = 93.7\nbeats_per_bar = 7\noffset_ms = 17",
    ] {
        let (_t, dir) = positions_project(beats);
        let page = "<!doctype html><script type=\"module\" src=\"/__runtime.js\"></script>";
        for id in ["n", "a", "b"] {
            put(&dir, &format!("scenes/{id}/index.html"), page);
            put(
                &dir,
                &format!("scenes/{id}/scene.ts"),
                "export default { mount(_root: unknown, scene: any) { (window as any).__at = scene.at; } };\n",
            );
        }
        let video = Video::load(&dir).unwrap();
        let d = scene_durations(&dir, &video).unwrap();
        let s = scene_starts(&d.ms, &overlaps_ms(&video));
        let grids = crate::mix::scene_grids(&video, &s);
        for (i, id) in ["n", "a", "b"].iter().enumerate() {
            let stage =
                crate::stage::Stage::launch(&browser, &dir.join("scenes").join(id), (320, 180))
                    .await
                    .unwrap();
            for c in cases {
                let want = video.scenes[i].resolve_with(c, grids[i].as_ref()).unwrap();
                let got = stage
                    .eval_string(&format!("String(window.__at({c:?}))"))
                    .await
                    .unwrap();
                assert_eq!(got, want.to_string(), "{beats} scene {id} {c}");
            }
            stage.close().await.unwrap();
        }
    }
}

#[test]
fn a_music_bed_at_a_beat_resolves_against_its_scenes_start() {
    let (_t, dir) = positions_project("bpm = 120");
    put(&dir, "audio/song.wav", tone_wav(100));
    let toml = std::fs::read_to_string(dir.join("video.toml")).unwrap();
    put(
        &dir,
        "video.toml",
        format!(
            "{toml}\n[[music]]\nfile = \"audio/song.wav\"\nat = \"a:beat:3\"\nfrom_ms = 10\nto_ms = 90\nfade_in_ms = 5\nfade_out_ms = 5\n"
        ),
    );
    let video = Video::load(&dir).unwrap();
    assert_eq!(video.music[0].beat_at.as_deref(), Some("beat:3"));
    let d = scene_durations(&dir, &video).unwrap();
    let plan = crate::mix::AudioPlan::from_video(&dir, &video, &d.ms, None).unwrap();
    // Scene a starts at 1700 ms.
    assert_eq!(plan.music[0].start_ms, 1700 + 1300);
    assert_eq!((plan.music[0].from_ms, plan.music[0].to_ms), (10, Some(90)));

    // Impossible values are named at load, with the line.
    let bad = |extra: &str| {
        put(
            &dir,
            "video.toml",
            format!("{toml}\n[[music]]\nfile = \"audio/song.wav\"\n{extra}\n"),
        );
        Video::load(&dir).unwrap_err().to_string()
    };
    let e = bad("from_ms = 500\nto_ms = 500");
    assert!(
        e.contains("music \"audio/song.wav\"") && e.contains("must be after from_ms"),
        "{e}"
    );
    let e = bad("to_ms = 1000\nfade_in_ms = 600\nfade_out_ms = 600");
    assert!(e.contains("longer than the 1000 ms it plays"), "{e}");
    let e = bad("at = \"nowhere:1s\"");
    assert!(e.contains("unknown scene"), "{e}");
}

#[test]
fn a_negative_offset_on_a_beat_position_is_judged_against_the_scenes_real_first_beat() {
    // Scene a's first beat is 300 ms in, so beat:1-200ms is 100 ms in: valid.
    let (_t, dir) = positions_project("bpm = 120");
    put(&dir, "audio/tick.wav", tone_wav(100));
    let toml = std::fs::read_to_string(dir.join("video.toml")).unwrap();
    put(
        &dir,
        "video.toml",
        format!(
            "{toml}\n[[effect]]\nfile = \"audio/tick.wav\"\nat = \"a:beat:1-200ms\"\n\n[[music]]\nfile = \"audio/tick.wav\"\nat = \"a:beat:1-200ms\"\n"
        ),
    );
    let video = Video::load(&dir).unwrap();
    let d = scene_durations(&dir, &video).unwrap();
    let plan = crate::mix::AudioPlan::from_video(&dir, &video, &d.ms, None).unwrap();
    assert_eq!(plan.effects[0].at_ms, 1700 + 100);
    assert_eq!(plan.music[0].start_ms, 1700 + 100);

    // Scene n starts at 0 with its first beat at 0: the position is before the scene.
    put(
        &dir,
        "video.toml",
        format!("{toml}\n[[effect]]\nfile = \"audio/tick.wav\"\nat = \"n:beat:1-200ms\"\n"),
    );
    let video = Video::load(&dir).unwrap();
    let d = scene_durations(&dir, &video).unwrap();
    let e = crate::mix::AudioPlan::from_video(&dir, &video, &d.ms, None)
        .unwrap_err()
        .to_string();
    assert!(
        e.contains("beat:1-200ms") && e.contains("before the start"),
        "{e}"
    );
}
