#![allow(
    clippy::disallowed_methods,
    clippy::disallowed_macros,
    reason = "tests gate on ESKER_BROWSER/ffmpeg from the environment and report skips on stderr; there is no adapter in test code"
)]
//! A music-led project end to end: tempo, silent scenes in bars, a beat-timed animation, two music
//! beds, one flash transition and one bleeding scene. A generated click track (no licensed audio in
//! the repo) lets the test find the hard cuts in the rendered audio. Skipped with a message when
//! ESKER_BROWSER or ffmpeg is missing.
mod common;

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const FPS: f64 = 24.0;
/// At 120 bpm in 4/4 a beat is 0.5 s and a bar 2 s. A transition never moves a start: scenes start
/// at 0, 4, 8 and 12 s, so the hard cuts (into `bleed` and `outro`; the flash into `drop` is not
/// one) are at 8 s and 12 s.
const HARD_CUTS_S: [f64; 2] = [8.0, 12.0];

fn fixture() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/music-led")
}

fn copy_dir(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let target = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy_dir(&entry.path(), &target);
        } else {
            std::fs::copy(entry.path(), target).unwrap();
        }
    }
}

fn ffmpeg_works() -> bool {
    Command::new("ffmpeg")
        .arg("-version")
        .output()
        .is_ok_and(|o| o.status.success())
}

/// 14 s of 30 ms 1 kHz bursts, one at every multiple of 0.5 s (every beat at 120 bpm).
fn click_track(out: &Path) {
    let ok = Command::new("ffmpeg")
        .args(["-v", "error", "-y", "-f", "lavfi", "-i"])
        .arg("sine=f=1000:r=48000:d=14,volume=volume=lt(mod(t\\,0.5)\\,0.03):eval=frame")
        .args(["-ar", "48000", "-ac", "2", "-c:a", "pcm_s16le"])
        .arg(out)
        .status()
        .unwrap()
        .success();
    assert!(ok, "cannot generate the click track");
}

fn run(dir: &Path, cache: &Path, args: &[&str]) -> Output {
    common::esker()
        .env("ESKER_CACHE", cache)
        .args(args)
        .arg(dir)
        .output()
        .unwrap()
}

fn assert_ok(o: &Output, what: &str) {
    assert_eq!(
        o.status.code(),
        Some(0),
        "{what}: {}{}",
        String::from_utf8_lossy(&o.stdout),
        String::from_utf8_lossy(&o.stderr)
    );
}

/// Mono f32 samples at 48 kHz of the MP4's audio.
fn decode(mp4: &Path) -> Vec<f32> {
    let out = Command::new("ffmpeg")
        .args(["-v", "error", "-i"])
        .arg(mp4)
        .args(["-vn", "-ac", "1", "-ar", "48000", "-f", "f32le", "-"])
        .output()
        .unwrap();
    assert!(out.status.success(), "cannot decode {}", mp4.display());
    out.stdout
        .as_chunks::<4>()
        .0
        .iter()
        .map(|b| f32::from_le_bytes(*b))
        .collect()
}

/// Seconds of each click: the first sample over a third of the loudest one, after at least 0.2 s
/// without one. The mix applies a loudness gain, so the threshold is relative.
fn click_onsets(samples: &[f32]) -> Vec<f64> {
    let peak = samples.iter().fold(0.0f32, |m, s| m.max(s.abs()));
    let mut onsets: Vec<f64> = Vec::new();
    for (i, s) in samples.iter().enumerate() {
        if s.abs() > peak / 3.0 {
            let t = i as f64 / 48000.0;
            if onsets.last().is_none_or(|last| t - last > 0.2) {
                onsets.push(t);
            }
        }
    }
    onsets
}

#[test]
fn music_led_project_passes_the_gates_and_cuts_on_the_clicks() {
    if !std::env::var_os("ESKER_BROWSER").is_some_and(|v| !v.is_empty()) {
        eprintln!("ESKER_BROWSER missing: skipping music-led test");
        return;
    }
    if !ffmpeg_works() {
        eprintln!("ffmpeg missing: skipping music-led test");
        return;
    }
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("project");
    let cache = tmp.path().join("cache");
    copy_dir(&fixture(), &dir);
    click_track(&dir.join("click.wav"));

    for gate in ["check", "layout", "verify"] {
        assert_ok(&run(&dir, &cache, &[gate]), gate);
    }

    let mp4 = dir.join("out/video.mp4");
    let render = run(&dir, &cache, &["render"]);
    assert_ok(&render, "render");
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&render.stdout),
        String::from_utf8_lossy(&render.stderr)
    );
    assert!(
        !text.to_lowercase().contains("warning"),
        "render warned: {text}"
    );

    let onsets = click_onsets(&decode(&mp4));
    assert!(onsets.len() >= 20, "found {} clicks", onsets.len());
    for cut in HARD_CUTS_S {
        let nearest = onsets
            .iter()
            .map(|t| (t - cut).abs())
            .fold(f64::MAX, f64::min);
        assert!(
            nearest <= 1.0 / FPS,
            "no click within one frame of the cut at {cut} s (nearest {nearest} s): {onsets:?}"
        );
    }
}
