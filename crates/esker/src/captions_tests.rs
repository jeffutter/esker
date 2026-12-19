//! Tests for `captions`: cues from the committed project-basic fixture and from synthetic
//! videos, and the SRT and WebVTT writers. The burn-in test lives in render_tests.rs.

use crate::captions::{CaptionCue, cues, to_srt, to_vtt};
use crate::mix::scene_starts;
use crate::project::{Break, Scene, Video, Word};
use std::collections::BTreeMap;
use std::path::Path;

fn word(caption: &str, start: Option<u64>, end: Option<u64>) -> Word {
    Word {
        caption: caption.into(),
        start_ms: start,
        end_ms: end,
    }
}

fn scene(id: &str, words: Vec<Word>, breaks: Vec<Break>) -> Scene {
    Scene {
        id: id.into(),
        transition: None,
        transition_ms: None,
        tail_ms: None,
        duration: None,
        allow_bleed: false,
        silent: false,
        words,
        breaks,
        cues: BTreeMap::new(),
    }
}

fn video(scenes: Vec<Scene>) -> Video {
    Video {
        title: "t".into(),
        size: [320, 180],
        fps: 10,
        browser: None,
        voice: None,
        style: None,
        loudness_lufs: None,
        speech_leveller: true,
        beats: None,
        scenes,
        music: vec![],
        effects: vec![],
    }
}

fn cue(start_ms: u64, end_ms: u64, text: &str) -> CaptionCue {
    CaptionCue {
        start_ms,
        end_ms,
        text: text.into(),
    }
}

fn basic() -> Video {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/project-basic");
    Video::load(&dir).unwrap()
}

#[test]
fn cues_reproduce_the_narration_exactly() {
    let v = basic();
    let narration: Vec<&str> = v.scenes[0]
        .words
        .iter()
        .map(|w| w.caption.as_str())
        .collect();
    let c = cues(&v, &[0]);
    let joined: Vec<&str> = c.iter().map(|c| c.text.as_str()).collect();
    assert_eq!(joined.join(" "), narration.join(" "));
    // The authored text, not what the aligner heard ("3", not "three").
    assert!(
        joined
            .join(" ")
            .contains("It runs 3 times on the CPU over HTTP2.")
    );
    assert!(joined.join(" ").contains("XXH64"));
}

#[test]
fn cues_follow_the_word_times() {
    let c = cues(&basic(), &[0]);
    assert_eq!(
        c,
        vec![
            cue(
                0,
                2900,
                "Most rebuilds don't change anything a user can see."
            ),
            cue(3100, 5500, "It takes two XXH64 hashes."),
            cue(7000, 9500, "It runs 3 times on the CPU over HTTP2."),
        ]
    );
}

#[test]
fn a_later_scene_is_offset_by_its_start() {
    let v = video(vec![
        scene("a", vec![word("One.", Some(0), Some(500))], vec![]),
        scene("b", vec![word("Two.", Some(100), Some(600))], vec![]),
    ]);
    let c = cues(&v, &scene_starts(&[4500, 2000], &[0, 0]));
    assert_eq!(c, vec![cue(0, 500, "One."), cue(4600, 5100, "Two.")]);
}

#[test]
fn missing_times_come_from_the_neighbours() {
    let v = video(vec![scene(
        "a",
        vec![
            word("a", Some(100), Some(200)),
            word("b", None, None),
            word("c", Some(500), Some(600)),
        ],
        vec![],
    )]);
    assert_eq!(cues(&v, &[0]), vec![cue(100, 600, "a b c")]);
}

#[test]
fn a_scene_without_timed_words_has_no_cue() {
    let v = video(vec![scene(
        "a",
        vec![word("a", None, None), word("b", None, None)],
        vec![],
    )]);
    assert!(cues(&v, &[0]).is_empty());
}

#[test]
fn a_break_or_a_sentence_end_starts_a_new_cue() {
    let v = video(vec![scene(
        "a",
        vec![
            word("one", Some(0), Some(100)),
            word("two", Some(100), Some(200)),
            word("three.", Some(200), Some(300)),
            word("four", Some(300), Some(400)),
        ],
        vec![Break {
            before_word: 1,
            ms: 500,
        }],
    )]);
    let texts: Vec<String> = cues(&v, &[0]).into_iter().map(|c| c.text).collect();
    assert_eq!(texts, ["one", "two three.", "four"]);
}

#[test]
fn long_text_and_long_spans_split() {
    let long: Vec<Word> = (0..30)
        .map(|i| word("abcdefg", Some(i * 100), Some(i * 100 + 100)))
        .collect();
    let c = cues(&video(vec![scene("a", long, vec![])]), &[0]);
    assert!(c.len() > 1);
    assert!(c.iter().all(|c| c.text.len() <= 84));
    let slow: Vec<Word> = (0..4)
        .map(|i| word("w", Some(i * 2500), Some(i * 2500 + 2500)))
        .collect();
    let c = cues(&video(vec![scene("a", slow, vec![])]), &[0]);
    assert!(c.iter().all(|c| c.end_ms - c.start_ms <= 6000), "{c:?}");
    assert!(c.len() > 1);
}

#[test]
fn cues_never_overlap() {
    // The second scene starts before the first one's last word ends.
    let v = video(vec![
        scene("a", vec![word("one", Some(0), Some(3000))], vec![]),
        scene("b", vec![word("two", Some(0), Some(500))], vec![]),
    ]);
    let c = cues(&v, &scene_starts(&[2000, 2000], &[0, 0]));
    assert_eq!(c, vec![cue(0, 2000, "one"), cue(2000, 2500, "two")]);
}

#[test]
fn srt_uses_commas_and_numbers_cues() {
    let c = [cue(0, 2900, "Hello."), cue(3_723_004, 3_725_000, "Bye.")];
    assert_eq!(
        to_srt(&c),
        "1\n00:00:00,000 --> 00:00:02,900\nHello.\n\n2\n01:02:03,004 --> 01:02:05,000\nBye.\n\n"
    );
}

#[test]
fn vtt_has_a_header_and_dots() {
    let c = [cue(0, 2900, "Hello.")];
    assert_eq!(
        to_vtt(&c),
        "WEBVTT\n\n00:00:00.000 --> 00:00:02.900\nHello.\n\n"
    );
}

/// A silent 16-bit mono PCM WAV of `ms` milliseconds.
fn silent_wav(ms: u32) -> Vec<u8> {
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
    b.extend(vec![0u8; data as usize]);
    b
}

#[test]
fn write_makes_an_srt_from_a_project_with_takes() {
    let tmp = tempfile::tempdir().unwrap();
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/project-basic");
    for rel in [
        "video.toml",
        "scenes/intro/narration.xml",
        "takes/intro.words.json",
    ] {
        let to = tmp.path().join(rel);
        std::fs::create_dir_all(to.parent().unwrap()).unwrap();
        std::fs::copy(src.join(rel), to).unwrap();
    }
    std::fs::write(tmp.path().join("takes/intro.wav"), silent_wav(10_000)).unwrap();
    let out = tmp.path().join("out/captions.srt");
    let n = crate::captions::write(tmp.path(), crate::captions::Format::Srt, &out).unwrap();
    assert_eq!(n, 3);
    let srt = std::fs::read_to_string(&out).unwrap();
    assert!(
        srt.starts_with("1\n00:00:00,000 --> 00:00:02,900\nMost rebuilds"),
        "{srt}"
    );
}

#[test]
fn write_without_a_take_wav_says_to_run_voice() {
    let tmp = tempfile::tempdir().unwrap();
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/project-basic");
    for rel in [
        "video.toml",
        "scenes/intro/narration.xml",
        "takes/intro.words.json",
    ] {
        let to = tmp.path().join(rel);
        std::fs::create_dir_all(to.parent().unwrap()).unwrap();
        std::fs::copy(src.join(rel), to).unwrap();
    }
    let out = tmp.path().join("out/captions.srt");
    let err = crate::captions::write(tmp.path(), crate::captions::Format::Srt, &out)
        .unwrap_err()
        .to_string();
    assert!(err.contains("scene \"intro\" has no take audio"), "{err}");
    assert!(err.contains("esker voice"), "{err}");
}
