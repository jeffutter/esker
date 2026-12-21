//! Tests for `mix`. The pure parts (scene starts, plan arithmetic, the filtergraph) need
//! nothing. The audio tests generate their inputs with ffmpeg `lavfi` (nothing binary is
//! committed) and are skipped with a message when ffmpeg is missing; the render test also
//! needs ESKER_BROWSER.

use crate::doctor;
use crate::mix::{
    AudioPlan, Bed, Cue, DEFAULT_TARGET_LUFS, Narration, TRUE_PEAK_DBTP, frame_rounded_ms, measure,
    mix, scene_durations, scene_starts,
};
use crate::project::{Length, Scene, Video};
use crate::render::{Options, Output, Timing, render};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;

fn scene(id: &str) -> Scene {
    Scene {
        id: id.into(),
        transition: None,
        transition_ms: None,
        tail_ms: None,
        duration: None,
        allow_bleed: false,
        silent: false,
        words: vec![],
        breaks: vec![],
        cues: BTreeMap::new(),
    }
}

fn touch(path: &Path) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, b"").unwrap();
}

fn video(effects: Vec<crate::project::Effect>) -> Video {
    Video {
        title: "t".into(),
        size: [320, 180],
        fps: 30,
        browser: None,
        voice: None,
        style: None,
        loudness_lufs: None,
        speech_leveller: true,
        beats: None,
        scenes: vec![scene("a"), scene("b")],
        music: vec![crate::project::Music {
            file: "audio/bed.wav".into(),
            gain_db: Some(-12.0),
            ..Default::default()
        }],
        effects,
    }
}

#[test]
fn scene_starts_are_cumulative() {
    assert_eq!(
        scene_starts(&[2000, 1500, 500], &[0, 0, 0]),
        [0, 2000, 3500]
    );
    assert!(scene_starts(&[], &[]).is_empty());
}

#[test]
fn scene_starts_subtract_the_transition_overlap() {
    // Scene 1 starts 700 ms before scene 0 ends; scene 2 is a cut.
    assert_eq!(
        scene_starts(&[2000, 1500, 500], &[0, 700, 0]),
        [0, 1300, 2800]
    );
}

#[test]
fn durations_round_to_whole_frames() {
    // 50 ms at 30 fps is 1.5 frames, rounded up to 2 frames = 67 ms.
    assert_eq!(frame_rounded_ms(50, 30), 67);
    assert_eq!(frame_rounded_ms(2000, 30), 2000);
}

#[test]
fn from_video_places_narration_and_effects_on_the_timeline() {
    let tmp = tempfile::tempdir().unwrap();
    for f in [
        "takes/a.wav",
        "takes/b.wav",
        "audio/bed.wav",
        "audio/tick.wav",
    ] {
        touch(&tmp.path().join(f));
    }
    let v = video(vec![crate::project::Effect {
        file: "audio/tick.wav".into(),
        scene: "b".into(),
        at_ms: 250,
        beat_at: None,
    }]);
    let plan = AudioPlan::from_video(tmp.path(), &v, &[2000, 3000], None).unwrap();
    assert_eq!(plan.total_ms, 5000);
    assert_eq!(
        plan.narration
            .iter()
            .map(|n| n.start_ms)
            .collect::<Vec<_>>(),
        [0, 2000]
    );
    assert_eq!(plan.effects[0].at_ms, 2250);
    assert_eq!(plan.music[0].gain_db, -12.0);
    assert_eq!(plan.target_lufs, DEFAULT_TARGET_LUFS);
    let plan = AudioPlan::from_video(tmp.path(), &v, &[2000, 3000], Some(-14.0)).unwrap();
    assert_eq!(plan.target_lufs, -14.0);
}

#[test]
fn from_video_names_a_missing_file() {
    let tmp = tempfile::tempdir().unwrap();
    touch(&tmp.path().join("takes/a.wav"));
    let err = AudioPlan::from_video(tmp.path(), &video(vec![]), &[1000, 1000], None).unwrap_err();
    assert!(err.to_string().contains("b.wav"), "{err}");
}

#[test]
fn from_video_rejects_a_wrong_number_of_durations() {
    let tmp = tempfile::tempdir().unwrap();
    assert!(AudioPlan::from_video(tmp.path(), &video(vec![]), &[1000], None).is_err());
}

fn small_plan() -> AudioPlan {
    AudioPlan {
        total_ms: 8000,
        narration: vec![Narration {
            path: "n.wav".into(),
            start_ms: 1000,
        }],
        music: vec![Bed::new("m.wav".into(), -6.0)],
        effects: vec![Cue {
            path: "e.wav".into(),
            at_ms: 6500,
        }],
        target_lufs: -16.0,
        level_speech: true,
    }
}

#[test]
fn filtergraph_snapshot() {
    let graph = crate::mix::graph_for_test(&small_plan());
    let expected = [
        "[0:a]aresample=48000,aformat=sample_fmts=fltp:channel_layouts=stereo,adelay=1000|1000[n0]",
        "[n0]amix=inputs=1:normalize=0:duration=longest,asplit=2[nar][key0];[key0]apad=whole_dur=8.000,asetnsamples=n=1024:p=0[key]",
        "[1:a]aresample=48000,aformat=sample_fmts=fltp:channel_layouts=stereo,volume=-6dB,asetpts=N/SR/TB,atrim=end=8.000,afade=t=in:st=0:d=0.500,afade=t=out:st=7.000:d=1.000[m1]",
        "[m1]amix=inputs=1:normalize=0:duration=longest,asetnsamples=n=1024:p=0[beds]",
        "[beds][key]sidechaincompress=threshold=0.02:ratio=8:attack=20:release=400:makeup=1[duck]",
        "[2:a]aresample=48000,aformat=sample_fmts=fltp:channel_layouts=stereo,adelay=6500|6500[e2]",
        "[e2]amix=inputs=1:normalize=0:duration=longest[fx]",
        "[nar][duck][fx]amix=inputs=3:normalize=0:duration=longest,asetpts=N/SR/TB,apad=whole_dur=8.000,atrim=end=8.000[mix]",
    ]
    .join(";");
    assert_eq!(graph, expected);
}

// ---- ffmpeg tests ----

fn ffmpeg() -> Option<PathBuf> {
    let f = doctor::find_on_path("ffmpeg", &crate::runtime_tests::process_env());
    if f.is_none() {
        eprintln!("ffmpeg missing: skipping mix test");
    }
    f
}

/// Generate a fixture wav with a lavfi source.
fn synth(ffmpeg: &Path, out: &Path, source: &str) {
    let ok = Command::new(ffmpeg)
        .args(["-v", "error", "-y", "-f", "lavfi", "-i", source])
        .args(["-ar", "48000", "-ac", "2", "-c:a", "pcm_s16le"])
        .arg(out)
        .status()
        .unwrap()
        .success();
    assert!(ok, "cannot generate {source}");
}

/// 2 s pink-noise bursts stand in for speech; a 220 Hz sine is the bed; a 100 ms 1 kHz tone
/// is the effect. The bed and the effect sit in different bands so a filter can pick each out.
fn gen_inputs(ffmpeg: &Path, dir: &Path) {
    synth(
        ffmpeg,
        &dir.join("nar1.wav"),
        "anoisesrc=d=2:c=pink:r=48000:a=0.3:seed=1",
    );
    synth(
        ffmpeg,
        &dir.join("nar2.wav"),
        "anoisesrc=d=2:c=pink:r=48000:a=0.3:seed=2",
    );
    synth(ffmpeg, &dir.join("bed.wav"), "sine=f=220:d=6:r=48000");
    synth(ffmpeg, &dir.join("tick.wav"), "sine=f=1000:d=0.1:r=48000");
}

/// Narration at 1-3 s and 5-7 s, effect at 7.5 s, 9 s total.
fn plan(dir: &Path, music_gain_db: f64) -> AudioPlan {
    AudioPlan {
        total_ms: 9000,
        narration: vec![
            Narration {
                path: dir.join("nar1.wav"),
                start_ms: 1000,
            },
            Narration {
                path: dir.join("nar2.wav"),
                start_ms: 5000,
            },
        ],
        music: vec![Bed::new(dir.join("bed.wav"), music_gain_db)],
        effects: vec![Cue {
            path: dir.join("tick.wav"),
            at_ms: 7500,
        }],
        target_lufs: -16.0,
        level_speech: true,
    }
}

/// The wav through `filter`, as mono f32 samples at 48 kHz.
fn decode(ffmpeg: &Path, wav: &Path, filter: &str) -> Vec<f32> {
    let out = Command::new(ffmpeg)
        .args(["-v", "error", "-i"])
        .arg(wav)
        .args([
            "-af", filter, "-ac", "1", "-ar", "48000", "-f", "f32le", "-",
        ])
        .output()
        .unwrap();
    assert!(out.status.success());
    out.stdout
        .as_chunks::<4>()
        .0
        .iter()
        .map(|b| f32::from_le_bytes(*b))
        .collect()
}

fn rms_db(samples: &[f32], from_s: f64, to_s: f64) -> f64 {
    let a = (from_s * 48000.0) as usize;
    let b = ((to_s * 48000.0) as usize).min(samples.len());
    let sum: f64 = samples[a..b].iter().map(|s| (*s as f64).powi(2)).sum();
    10.0 * (sum / (b - a) as f64).log10()
}

/// Seconds of the first sample above -40 dBFS.
fn onset_s(samples: &[f32]) -> f64 {
    let i = samples.iter().position(|s| s.abs() > 0.01).unwrap();
    i as f64 / 48000.0
}

#[test]
fn loudness_lands_on_target_whatever_the_input_level() {
    let Some(ff) = ffmpeg() else { return };
    let tmp = tempfile::tempdir().unwrap();
    gen_inputs(&ff, tmp.path());
    for gain in [-6.0, -30.0] {
        let out = tmp.path().join(format!("mix{gain}.wav"));
        let report = mix(&plan(tmp.path(), gain), &ff, &out).unwrap();
        let (i, tp) = measure(&ff, &out).unwrap();
        assert_eq!((i, tp), (report.integrated_lufs, report.true_peak_dbtp));
        assert!(
            (i + 16.0).abs() <= 0.5,
            "music at {gain} dB: integrated {i} LUFS, target -16 ({}, peak {tp})",
            report.gain_db
        );
        assert!(tp <= TRUE_PEAK_DBTP + 0.2, "true peak {tp} dBTP");
    }
}

#[test]
fn another_target_is_honoured() {
    let Some(ff) = ffmpeg() else { return };
    let tmp = tempfile::tempdir().unwrap();
    gen_inputs(&ff, tmp.path());
    let mut p = plan(tmp.path(), -6.0);
    p.target_lufs = -23.0;
    let out = tmp.path().join("mix.wav");
    let r = mix(&p, &ff, &out).unwrap();
    assert!((r.integrated_lufs + 23.0).abs() <= 0.5, "{r:?}");
}

#[test]
fn ducking_and_cues_line_up() {
    let Some(ff) = ffmpeg() else { return };
    let tmp = tempfile::tempdir().unwrap();
    gen_inputs(&ff, tmp.path());
    let out = tmp.path().join("mix.wav");
    mix(&plan(tmp.path(), -6.0), &ff, &out).unwrap();
    let frame = 1.0 / 30.0;

    // Above 800 Hz only the pink-noise narration and the 1 kHz effect remain.
    let high = decode(&ff, &out, "highpass=f=800,highpass=f=800,highpass=f=800");
    // (c) narration starts at its scene offset (1.0 s): the first loud sample, before the effect.
    let nar = onset_s(&high[..(4.0 * 48000.0) as usize]);
    assert!((nar - 1.0).abs() <= frame, "narration onset {nar}");
    // (a) the effect: first loud sample after narration 2 ends (7.0 s, plus filter ringing) is the cue (7.5 s).
    let tail = &high[(7.2 * 48000.0) as usize..];
    let fx = 7.2 + onset_s(tail);
    assert!((fx - 7.5).abs() <= frame, "effect onset {fx}");

    // (b) the 220 Hz bed alone, through a narrow band-pass.
    let bed = decode(&ff, &out, "bandpass=f=220:width_type=h:w=20");
    let outside = rms_db(&bed, 0.6, 0.8);
    let inside = rms_db(&bed, 2.0, 2.2);
    // The compressor's envelope has to fall under the threshold before the bed starts back.
    let releasing = rms_db(&bed, 3.2, 3.4);
    let recovered = rms_db(&bed, 4.6, 4.8);
    assert!(
        outside - inside >= 6.0,
        "ducked only {:.1} dB (outside {outside:.1}, inside {inside:.1})",
        outside - inside
    );
    assert!(
        releasing > inside + 1.0,
        "no release: {releasing:.1} vs {inside:.1}"
    );
    assert!(
        outside - recovered <= 2.0,
        "bed not recovered: {recovered:.1} vs {outside:.1}"
    );
}

#[test]
fn the_mix_is_deterministic() {
    let Some(ff) = ffmpeg() else { return };
    let tmp = tempfile::tempdir().unwrap();
    gen_inputs(&ff, tmp.path());
    // The scheduling that once made runs differ is timing dependent, so repeat.
    let hash = |name: &str| {
        let out = tmp.path().join(name);
        mix(&plan(tmp.path(), -6.0), &ff, &out).unwrap();
        format!("{:x}", Sha256::digest(std::fs::read(out).unwrap()))
    };
    let first = hash("a0.wav");
    for n in 1..8 {
        assert_eq!(first, hash(&format!("a{n}.wav")), "run {n} differs");
    }
}

#[test]
fn a_plan_without_music_or_effects_still_mixes() {
    let Some(ff) = ffmpeg() else { return };
    let tmp = tempfile::tempdir().unwrap();
    gen_inputs(&ff, tmp.path());
    let mut p = plan(tmp.path(), -6.0);
    p.music.clear();
    p.effects.clear();
    let out = tmp.path().join("mix.wav");
    let r = mix(&p, &ff, &out).unwrap();
    assert!((r.integrated_lufs + 16.0).abs() <= 1.0, "{r:?}");
}

// ---- render ----

/// The two render-basic scenes, which the audio-basic timing file plays, copied into `dir`.
fn copy_scenes(dir: &Path) {
    let fx = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/render-basic");
    for d in ["scene-a", "scene-b"] {
        let to = dir.join(d);
        std::fs::create_dir(&to).unwrap();
        for f in std::fs::read_dir(fx.join(d)).unwrap() {
            let f = f.unwrap().path();
            std::fs::copy(&f, to.join(f.file_name().unwrap())).unwrap();
        }
    }
}

#[test]
fn a_timing_file_without_a_target_mixes_to_minus_18() {
    let Some(ff) = ffmpeg() else { return };
    let tmp = tempfile::tempdir().unwrap();
    gen_inputs(&ff, tmp.path());
    copy_scenes(tmp.path());
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/audio-basic");
    let toml = std::fs::read_to_string(fixture.join("timing.toml")).unwrap();
    assert!(!toml.contains("target_lufs"), "the fixture sets a target");
    std::fs::write(tmp.path().join("timing.toml"), toml).unwrap();

    let timing = Timing::load(&tmp.path().join("timing.toml")).unwrap();
    let out = tmp.path().join("mix.wav");
    let r = mix(&timing.audio.expect("an [audio] table"), &ff, &out).unwrap();
    assert!((r.integrated_lufs + 18.0).abs() <= 0.5, "{r:?}");
}

fn stream_codecs(ffmpeg: &Path, mp4: &Path) -> String {
    let ffprobe = ffmpeg.with_file_name("ffprobe");
    let out = Command::new(ffprobe)
        .args(["-v", "error", "-show_entries", "stream=codec_name,duration"])
        .args(["-of", "csv=p=0"])
        .arg(mp4)
        .output()
        .unwrap();
    String::from_utf8(out.stdout).unwrap()
}

fn video_hash(ffmpeg: &Path, mp4: &Path) -> String {
    let out = Command::new(ffmpeg)
        .args(["-v", "error", "-i"])
        .arg(mp4)
        .args(["-map", "0:v", "-f", "hash", "-hash", "sha256", "-"])
        .output()
        .unwrap();
    String::from_utf8(out.stdout).unwrap()
}

#[tokio::test]
async fn render_adds_an_aac_track_and_leaves_the_video_alone() {
    let (Some(ff), Some(browser)) = (ffmpeg(), crate::runtime_tests::browser_path()) else {
        eprintln!("ESKER_BROWSER missing: skipping audio render test");
        return;
    };
    let tmp = tempfile::tempdir().unwrap();
    let fx = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
    copy_scenes(tmp.path());
    gen_inputs(&ff, tmp.path());
    let with_audio = std::fs::read_to_string(fx.join("audio-basic/timing.toml")).unwrap();
    let silent = with_audio.split("[audio]").next().unwrap();
    std::fs::write(tmp.path().join("audio.toml"), &with_audio).unwrap();
    std::fs::write(tmp.path().join("silent.toml"), silent).unwrap();

    let go = |toml: &str, out: &str| {
        let opts = Options {
            browser: browser.clone(),
            ffmpeg: ff.clone(),
            workers: 2,
            output: Output::Mp4(tmp.path().join(out)),
            shuffle_seed: None,
            chunk_frames: 8,
            captions: None,
            profile: false,
            cache: None,
        };
        let timing = Timing::load(&tmp.path().join(toml)).unwrap();
        async move {
            render(timing, &opts, &belay_core::NoProgress)
                .await
                .unwrap()
        }
    };
    let loud = go("audio.toml", "audio.mp4").await;
    let quiet = go("silent.toml", "silent.mp4").await;
    assert!(quiet.audio.is_none());
    let report = loud.audio.expect("audio was mixed");
    assert!((report.integrated_lufs + 18.0).abs() <= 1.0, "{report:?}");

    let probe = stream_codecs(&ff, &tmp.path().join("audio.mp4"));
    let mut lines: Vec<&str> = probe.lines().collect();
    lines.sort();
    assert_eq!(lines.len(), 2, "{probe}");
    assert!(lines[0].starts_with("aac,"), "{probe}");
    assert!(lines[1].starts_with("h264,"), "{probe}");
    let dur = |l: &str| l.split(',').nth(1).unwrap().parse::<f64>().unwrap();
    assert!(
        (dur(lines[0]) - dur(lines[1])).abs() <= 0.1 + 1e-6,
        "{probe}"
    );

    assert_eq!(
        video_hash(&ff, &tmp.path().join("audio.mp4")),
        video_hash(&ff, &tmp.path().join("silent.mp4")),
        "audio changed the video stream"
    );
    // AAC shifts loudness a little; the re-measure on the mp4 keeps within 1 LU.
    let (i, _) = measure(&ff, &tmp.path().join("audio.mp4")).unwrap();
    assert!((i + 18.0).abs() <= 1.0, "mp4 integrated {i}");
}

// ---- placed beds ----

fn placed(path: PathBuf, f: impl FnOnce(&mut Bed)) -> Bed {
    let mut b = Bed::new(path, 0.0);
    f(&mut b);
    b
}

fn music_plan(total_ms: u64, narration: Vec<Narration>, music: Vec<Bed>) -> AudioPlan {
    AudioPlan {
        total_ms,
        narration,
        music,
        effects: vec![],
        target_lufs: -16.0,
        level_speech: true,
    }
}

#[test]
fn a_bed_with_only_a_file_and_gain_fades_out_from_two_seconds_up() {
    let graph = |total_ms| {
        let bed = Bed::new("m.wav".into(), -6.0);
        crate::mix::graph_for_test(&music_plan(total_ms, vec![], vec![bed]))
    };
    let short = graph(1999);
    assert!(
        short.contains("atrim=end=1.999,afade=t=in:st=0:d=0.500[m0]"),
        "{short}"
    );
    let long = graph(2000);
    assert!(
        long.contains("atrim=end=2.000,afade=t=in:st=0:d=0.500,afade=t=out:st=1.000:d=1.000[m0]"),
        "{long}"
    );
}

#[test]
fn a_placed_and_trimmed_bed_has_its_own_graph() {
    let bed = placed("m.wav".into(), |b| {
        b.start_ms = 3000;
        b.from_ms = 2000;
        b.to_ms = Some(6000);
        b.fade_in_ms = Some(250);
        b.fade_out_ms = Some(1500);
    });
    let graph = crate::mix::graph_for_test(&music_plan(9000, vec![], vec![bed]));
    assert!(
        graph.contains(
            "[0:a]aresample=48000,aformat=sample_fmts=fltp:channel_layouts=stereo,volume=0dB,atrim=start=2.000:end=6.000,asetpts=N/SR/TB,afade=t=in:st=0:d=0.250,afade=t=out:st=2.500:d=1.500,adelay=3000|3000[m0]"
        ),
        "{graph}"
    );
    // Loops only the part from from_ms when the bed has no to_ms.
    let open = placed("m.wav".into(), |b| b.from_ms = 1000);
    let graph = crate::mix::graph_for_test(&music_plan(9000, vec![], vec![open]));
    assert!(graph.contains("atrim=start=1.000,asetpts=N/SR/TB,aloop=loop=-1:size=2147483647"));
}

/// Silence for 2 s, then a 440 Hz tone for 2 s.
const SILENCE_THEN_TONE: &str = "aevalsrc='if(lt(t,2),0,0.5*sin(2*PI*440*t))':d=4:s=48000";

#[test]
fn beds_are_audible_only_in_their_window_and_start_at_the_source_offset() {
    let Some(ff) = ffmpeg() else { return };
    let tmp = tempfile::tempdir().unwrap();
    synth(&ff, &tmp.path().join("a.wav"), SILENCE_THEN_TONE);
    synth(&ff, &tmp.path().join("b.wav"), "sine=f=1760:d=4:r=48000");
    // A plays source 2.0-4.0 s (the tone) at 3 s. B plays 1.0-3.0 s of its file at 6 s: one
    // song after the other, with a gap.
    let p = music_plan(
        9000,
        vec![],
        vec![
            placed(tmp.path().join("a.wav"), |b| {
                b.start_ms = 3000;
                b.from_ms = 2000;
                b.to_ms = Some(4000);
                b.fade_in_ms = Some(0);
                b.fade_out_ms = Some(0);
            }),
            placed(tmp.path().join("b.wav"), |b| {
                b.start_ms = 6000;
                b.from_ms = 1000;
                b.to_ms = Some(3000);
                b.fade_in_ms = Some(0);
                b.fade_out_ms = Some(0);
            }),
        ],
    );
    let out = tmp.path().join("mix.wav");
    mix(&p, &ff, &out).unwrap();
    let frame = 1.0 / 30.0;

    let a = decode(&ff, &out, "bandpass=f=440:width_type=h:w=40");
    let a_on = onset_s(&a);
    assert!((a_on - 3.0).abs() <= frame, "A starts at {a_on}, not 3.0");
    let inside = rms_db(&a, 3.2, 4.8);
    assert!(rms_db(&a, 0.2, 2.8) < inside - 40.0, "A before its window");
    assert!(rms_db(&a, 5.2, 8.8) < inside - 40.0, "A after its window");

    let b = decode(&ff, &out, "bandpass=f=1760:width_type=h:w=100");
    let b_on = onset_s(&b);
    assert!((b_on - 6.0).abs() <= frame, "B starts at {b_on}, not 6.0");
    let inside = rms_db(&b, 6.2, 7.8);
    // A's 440 Hz leaks a little through the band-pass while it plays (3-5 s), so skip that span.
    assert!(rms_db(&b, 0.2, 2.8) < inside - 40.0, "B before its window");
    assert!(rms_db(&b, 5.2, 5.8) < inside - 40.0, "B before its window");
    assert!(rms_db(&b, 8.2, 8.8) < inside - 40.0, "B after its window");
}

#[test]
fn overlapping_beds_crossfade() {
    let Some(ff) = ffmpeg() else { return };
    let tmp = tempfile::tempdir().unwrap();
    synth(&ff, &tmp.path().join("a.wav"), "sine=f=440:d=6:r=48000");
    synth(&ff, &tmp.path().join("b.wav"), "sine=f=1760:d=6:r=48000");
    let p = music_plan(
        8000,
        vec![],
        vec![
            placed(tmp.path().join("a.wav"), |b| {
                b.to_ms = Some(4000);
                b.fade_out_ms = Some(2000);
            }),
            placed(tmp.path().join("b.wav"), |b| {
                b.start_ms = 2000;
                b.to_ms = Some(4000);
                b.fade_in_ms = Some(2000);
            }),
        ],
    );
    let out = tmp.path().join("mix.wav");
    mix(&p, &ff, &out).unwrap();
    let a = decode(&ff, &out, "bandpass=f=440:width_type=h:w=40");
    let b = decode(&ff, &out, "bandpass=f=1760:width_type=h:w=100");
    let a_full = rms_db(&a, 1.0, 1.4);
    let a_mid = rms_db(&a, 2.9, 3.1);
    assert!(
        (a_full - a_mid - 6.0).abs() < 2.0,
        "A halfway through its fade: {a_full} -> {a_mid}"
    );
    let b_full = rms_db(&b, 5.0, 5.4);
    let b_mid = rms_db(&b, 2.9, 3.1);
    assert!(
        (b_full - b_mid - 6.0).abs() < 2.0,
        "B halfway through its fade: {b_mid} vs {b_full}"
    );
}

#[test]
fn placed_beds_still_duck_under_narration() {
    let Some(ff) = ffmpeg() else { return };
    let tmp = tempfile::tempdir().unwrap();
    gen_inputs(&ff, tmp.path());
    let bed = || {
        placed(tmp.path().join("bed.wav"), |b| {
            b.start_ms = 500;
            b.from_ms = 500;
            b.to_ms = Some(5500);
        })
    };
    let nar = vec![Narration {
        path: tmp.path().join("nar1.wav"),
        start_ms: 2000,
    }];
    let depth = |narration: Vec<Narration>| {
        let out = tmp.path().join("mix.wav");
        mix(&music_plan(7000, narration, vec![bed()]), &ff, &out).unwrap();
        let bed = decode(&ff, &out, "bandpass=f=220:width_type=h:w=20");
        rms_db(&bed, 1.2, 1.8) - rms_db(&bed, 3.0, 3.6)
    };
    let ducked = depth(nar);
    let free = depth(vec![]);
    assert!(ducked > 6.0, "ducked only {ducked:.1} dB");
    assert!(free.abs() < 1.0, "unducked bed moved {free:.1} dB");
}

#[test]
fn a_part_cut_off_by_the_video_end_fades_out_there() {
    let Some(ff) = ffmpeg() else { return };
    let tmp = tempfile::tempdir().unwrap();
    synth(&ff, &tmp.path().join("a.wav"), "sine=f=440:d=4:r=48000");
    let out = tmp.path().join("mix.wav");
    // (video length, bed start): the 3000 ms part runs past the end in both.
    for (total, start) in [(2000, 0), (3000, 1000)] {
        for fade_out in [None, Some(1000)] {
            let bed = placed(tmp.path().join("a.wav"), |b| {
                b.start_ms = start;
                b.to_ms = Some(3000);
                b.fade_out_ms = fade_out;
            });
            bed.validate(total).unwrap();
            mix(&music_plan(total, vec![], vec![bed]), &ff, &out).unwrap();
            let a = decode(&ff, &out, "anull");
            let end = total as f64 / 1000.0;
            let full = rms_db(&a, end - 1.4, end - 1.1);
            let last = rms_db(&a, end - 0.1, end);
            assert!(
                full - last > 15.0,
                "start {start}, fade_out {fade_out:?}: {full} -> {last}"
            );
        }
    }
}

#[test]
fn impossible_bed_values_are_refused_and_name_the_bed() {
    let Some(ff) = ffmpeg() else { return };
    let tmp = tempfile::tempdir().unwrap();
    synth(&ff, &tmp.path().join("song.wav"), "sine=f=440:d=4:r=48000");
    let bed = |f: &dyn Fn(&mut Bed)| {
        let mut b = Bed::new(tmp.path().join("song.wav"), 0.0);
        f(&mut b);
        b.validate(10_000).unwrap_err().to_string()
    };
    let cases: [(&str, String); 6] = [
        (
            "must be after from_ms",
            bed(&|b| {
                b.from_ms = 2000;
                b.to_ms = Some(2000);
            }),
        ),
        ("past the end of the file", bed(&|b| b.from_ms = 4500)),
        ("past the end of the file", bed(&|b| b.to_ms = Some(9000))),
        (
            "longer than the 2000 ms it plays",
            bed(&|b| {
                b.to_ms = Some(2000);
                b.fade_in_ms = Some(1500);
                b.fade_out_ms = Some(1000);
            }),
        ),
        ("after the video ends", bed(&|b| b.start_ms = 10_000)),
        // The fades fit the 3000 ms part, but the video ends 1000 ms into it.
        (
            "longer than the 1000 ms it plays",
            bed(&|b| {
                b.start_ms = 9000;
                b.to_ms = Some(3000);
                b.fade_in_ms = Some(600);
                b.fade_out_ms = Some(600);
            }),
        ),
    ];
    for (want, got) in cases {
        assert!(got.contains(want), "{got}");
        assert!(got.contains("song.wav"), "does not name the bed: {got}");
    }
    // A long open-ended fade is checked against the time left in the video.
    let late = bed(&|b| {
        b.start_ms = 9000;
        b.fade_out_ms = Some(1500);
    });
    assert!(late.contains("longer than the 1000 ms it plays"), "{late}");
}

#[test]
fn an_open_ended_bed_from_an_offset_loops_only_that_part() {
    let Some(ff) = ffmpeg() else { return };
    let tmp = tempfile::tempdir().unwrap();
    synth(&ff, &tmp.path().join("a.wav"), SILENCE_THEN_TONE);
    let p = music_plan(
        9000,
        vec![],
        vec![placed(tmp.path().join("a.wav"), |b| b.from_ms = 2000)],
    );
    let out = tmp.path().join("mix.wav");
    mix(&p, &ff, &out).unwrap();
    let a = decode(&ff, &out, "bandpass=f=440:width_type=h:w=40");
    // The 2 s tone repeats past its end; the silent first half of the file never comes back.
    let first = rms_db(&a, 1.0, 1.8);
    for (from, to) in [(2.2, 3.8), (4.2, 5.8), (6.2, 7.8)] {
        assert!(
            (rms_db(&a, from, to) - first).abs() < 2.0,
            "{from}-{to}: {} vs {first}",
            rms_db(&a, from, to)
        );
    }
}

// ---- music after the last take ----

/// Mixes `v` with `nar1.wav` (2 s) as the take of scene `a`, the only narrated one, and
/// checks what holds for any such video: the mix is exactly as long as the video, the bed is
/// ducked under the take, and afterwards it comes back and plays into its closing fade.
fn assert_bed_outlasts_the_narration(ff: &Path, mut v: Video) {
    // Loud enough that the narration noise in the bed's band does not hide the ducking.
    v.music[0].gain_db = Some(-6.0);
    let v = &v;
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    gen_inputs(ff, dir);
    for (from, to) in [("nar1.wav", "takes/a.wav"), ("bed.wav", "audio/bed.wav")] {
        std::fs::create_dir_all(dir.join(to).parent().unwrap()).unwrap();
        std::fs::copy(dir.join(from), dir.join(to)).unwrap();
    }
    let durations = scene_durations(dir, v).unwrap();
    let plan = AudioPlan::from_video(dir, v, &durations.ms, None).unwrap();
    let out = dir.join("mix.wav");
    mix(&plan, ff, &out).unwrap();

    let bed = decode(ff, &out, "bandpass=f=220:width_type=h:w=20");
    let total_s = plan.total_ms as f64 / 1000.0;
    let want = plan.total_ms as usize * 48;
    assert!(
        bed.len().abs_diff(want) <= 1,
        "{} samples, want {want}",
        bed.len()
    );
    // The take runs 0-2 s. From 3.5 s the 400 ms release is well over.
    let ducked = rms_db(&bed, 1.0, 1.8);
    let after = rms_db(&bed, 3.5, 3.9);
    let late = rms_db(&bed, total_s - 1.4, total_s - 1.1);
    assert!(after > ducked + 6.0, "after {after:.1}, ducked {ducked:.1}");
    assert!(
        (after - late).abs() <= 2.0,
        "after {after:.1}, late {late:.1}"
    );
    let fading = rms_db(&bed, total_s - 0.9, total_s - 0.7);
    let end = rms_db(&bed, total_s - 0.2, total_s);
    assert!(fading > late - 6.0, "fading {fading:.1}, late {late:.1}");
    assert!(end < fading - 6.0, "end {end:.1}, fading {fading:.1}");
}

#[test]
fn music_plays_on_through_a_silent_scene_after_the_narration() {
    let Some(ff) = ffmpeg() else { return };
    let mut v = video(vec![]);
    v.scenes[1].silent = true;
    v.scenes[1].duration = Some(Length::Ms(10_000));
    assert_bed_outlasts_the_narration(&ff, v);
}

#[test]
fn music_plays_on_through_a_long_tail_after_the_last_take() {
    let Some(ff) = ffmpeg() else { return };
    let mut v = video(vec![]);
    v.scenes.truncate(1);
    v.scenes[0].tail_ms = Some(4000);
    assert_bed_outlasts_the_narration(&ff, v);
}
