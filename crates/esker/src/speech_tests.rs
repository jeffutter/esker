//! Tests for `speech` and for how `mix` uses it. Takes are generated with ffmpeg `lavfi` and
//! the tests are skipped with a message when ffmpeg is missing.

use crate::doctor;
use crate::mix::{AudioPlan, Bed, Narration, TRUE_PEAK_DBTP, measure, mix};
use crate::project::Video;
use crate::speech::{JUMP_WARN_DB, TakeLevel, jump_fixes, level};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use std::process::Command;

fn ffmpeg() -> Option<PathBuf> {
    let f = doctor::find_on_path("ffmpeg", &crate::runtime_tests::process_env());
    if f.is_none() {
        eprintln!("ffmpeg missing: skipping speech test");
    }
    f
}

/// A mono 16-bit 44.1 kHz take, the shape a TTS provider writes, from a lavfi source.
fn synth(ffmpeg: &Path, out: &Path, source: &str) {
    let ok = Command::new(ffmpeg)
        .args(["-v", "error", "-y", "-f", "lavfi", "-i", source])
        .args(["-ar", "44100", "-ac", "1", "-c:a", "pcm_s16le"])
        .arg(out)
        .status()
        .unwrap()
        .success();
    assert!(ok, "cannot generate {source}");
}

/// 10 s of noise that fades by 1 dB a second, with a 1 s pause in the middle.
const FADING: &str = "anoisesrc=d=10:c=pink:r=44100:a=0.3:seed=3,\
    volume='if(between(t,4.5,5.5),0,pow(10,-t/20))':eval=frame";

/// The wav as it enters the mix: interleaved 48 kHz stereo f32.
fn decode(ffmpeg: &Path, wav: &Path) -> Vec<f32> {
    let out = Command::new(ffmpeg)
        .args(["-v", "error", "-i"])
        .arg(wav)
        .args(["-af", &crate::mix::input_format(), "-f", "f32le", "-"])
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
    let a = (from_s * 96000.0) as usize;
    let b = (to_s * 96000.0) as usize;
    let sum: f64 = samples[a..b].iter().map(|s| (*s as f64).powi(2)).sum();
    10.0 * (sum / (b - a) as f64).log10()
}

fn narration_plan(takes: &[(&Path, u64)], total_ms: u64) -> AudioPlan {
    AudioPlan {
        total_ms,
        narration: takes
            .iter()
            .map(|(path, start_ms)| Narration {
                path: path.to_path_buf(),
                start_ms: *start_ms,
            })
            .collect(),
        music: vec![],
        effects: vec![],
        target_lufs: -16.0,
        level_speech: true,
    }
}

fn hash(path: &Path) -> String {
    format!("{:x}", Sha256::digest(std::fs::read(path).unwrap()))
}

#[test]
fn takes_of_different_loudness_land_on_one_level_and_stay_untouched() {
    let Some(ff) = ffmpeg() else { return };
    let tmp = tempfile::tempdir().unwrap();
    let (loud, quiet) = (tmp.path().join("a.wav"), tmp.path().join("b.wav"));
    synth(&ff, &loud, "anoisesrc=d=4:c=pink:r=44100:a=0.4:seed=1");
    synth(&ff, &quiet, "anoisesrc=d=4:c=pink:r=44100:a=0.05:seed=2");
    let words = tmp.path().join("a.words.json");
    std::fs::write(&words, "[]").unwrap();
    let before = [hash(&loud), hash(&quiet), hash(&words)];
    let apart = rms_db(&decode(&ff, &loud), 0.5, 3.5) - rms_db(&decode(&ff, &quiet), 0.5, 3.5);
    assert!(apart > 16.0, "the takes are only {apart:.1} dB apart");

    for leveller in [true, false] {
        let mut plan = narration_plan(&[(&loud, 0), (&quiet, 4000)], 8000);
        plan.level_speech = leveller;
        let out = tmp.path().join("mix.wav");
        mix(&plan, &ff, &out).unwrap();
        let mixed = decode(&ff, &out);
        let diff = rms_db(&mixed, 0.5, 3.5) - rms_db(&mixed, 4.5, 7.5);
        assert!(diff.abs() <= 1.0, "leveller {leveller}: {diff:.1} dB apart");

        for take in [&loud, &quiet] {
            let copy = tmp.path().join("copy.wav");
            level(&ff, take, leveller, &copy).unwrap();
            assert_eq!(decode(&ff, &copy).len(), decode(&ff, take).len());
        }
    }
    assert_eq!([hash(&loud), hash(&quiet), hash(&words)], before);
}

/// A project of one scene, loaded from disk so `speech_leveller` is read as a user writes it.
fn project(dir: &Path, extra: &str) -> Video {
    std::fs::create_dir_all(dir.join("scenes/a")).unwrap();
    std::fs::create_dir_all(dir.join("takes")).unwrap();
    std::fs::write(
        dir.join("video.toml"),
        format!(
            "schema = 1\ntitle = \"t\"\nsize = [320, 180]\nfps = 30\n{extra}[[scene]]\nid = \"a\"\n"
        ),
    )
    .unwrap();
    std::fs::write(dir.join("scenes/a/narration.xml"), "<speak>hi</speak>").unwrap();
    std::fs::write(dir.join("scenes/a/index.html"), "<p>a</p>").unwrap();
    std::fs::write(
        dir.join("takes/a.words.json"),
        r#"{"text_hash":"t","voice_hash":"v","words":[{"word":"hi","start_ms":0,"end_ms":500}]}"#,
    )
    .unwrap();
    Video::load(dir).unwrap()
}

#[test]
fn the_leveller_is_on_by_default_and_video_toml_turns_it_off() {
    let Some(ff) = ffmpeg() else { return };
    let drift = |extra: &str| {
        let tmp = tempfile::tempdir().unwrap();
        let video = project(tmp.path(), extra);
        let take = tmp.path().join("takes/a.wav");
        synth(&ff, &take, FADING);
        let plan = AudioPlan::from_video(tmp.path(), &video, &[10_000], None).unwrap();
        let out = tmp.path().join("mix.wav");
        mix(&plan, &ff, &out).unwrap();
        let mixed = decode(&ff, &out);
        let report = crate::speech::report(&ff, tmp.path(), &video).unwrap();
        (
            rms_db(&mixed, 7.0, 9.0) - rms_db(&mixed, 1.0, 3.0),
            report[0].source_drift_db.unwrap(),
            report[0].drift_db.unwrap(),
        )
    };
    let (in_mix, source, reported) = drift("");
    assert!(source < -4.0, "the take fades only {source:.1} dB");
    assert!(in_mix.abs() < 2.0, "mix still drifts {in_mix:.1} dB");
    assert!(reported.abs() < 2.0, "reported {reported:.1} dB");

    let (in_mix, source, reported) = drift("speech_leveller = false\n");
    assert!(
        (in_mix + 6.0).abs() < 1.0,
        "mix drifts {in_mix:.1} dB, the take 6"
    );
    assert!(
        (reported - source).abs() < 0.5,
        "{reported:.1} vs {source:.1}"
    );
}

#[test]
fn a_very_quiet_take_is_evened_out_as_much_as_a_loud_one() {
    let Some(ff) = ffmpeg() else { return };
    let tmp = tempfile::tempdir().unwrap();
    let drift = |volume: &str| {
        let take = tmp.path().join("take.wav");
        synth(&ff, &take, &format!("{FADING},volume={volume}"));
        let copy = tmp.path().join("copy.wav");
        level(&ff, &take, true, &copy).unwrap().drift_db.unwrap()
    };
    let (loud, quiet) = (drift("0dB"), drift("-20dB"));
    assert!((loud - quiet).abs() < 0.5, "{loud:.1} vs {quiet:.1}");
}

#[test]
fn a_take_under_400_ms_lands_on_the_same_level_as_a_long_one() {
    let Some(ff) = ffmpeg() else { return };
    let tmp = tempfile::tempdir().unwrap();
    let (short, long) = (tmp.path().join("short.wav"), tmp.path().join("long.wav"));
    let silent = tmp.path().join("silent.wav");
    synth(&ff, &short, "sine=f=440:r=44100:d=0.3,volume=-12dB");
    synth(&ff, &long, "sine=f=440:r=44100:d=3,volume=-12dB");
    synth(&ff, &silent, "anullsrc=r=44100:d=0.3");
    let copy = tmp.path().join("copy.wav");
    for leveller in [true, false] {
        let levelled = |take: &Path| {
            level(&ff, take, leveller, &copy).unwrap();
            let samples = decode(&ff, &copy);
            assert_eq!(samples.len(), decode(&ff, take).len());
            samples
        };
        let level_db = |take: &Path, secs: f64| rms_db(&levelled(take), 0.0, secs);
        let diff = level_db(&short, 0.3) - level_db(&long, 3.0);
        assert!(diff.abs() <= 1.5, "leveller {leveller}: {diff:.1} dB apart");
        assert!(levelled(&silent).iter().all(|s| *s == 0.0));
    }
}

/// ebur128 reads -70 for both, which is what `check` reports.
#[test]
fn silent_and_very_short_takes_mix_and_report_minus_70() {
    let Some(ff) = ffmpeg() else { return };
    let tmp = tempfile::tempdir().unwrap();
    for (name, source) in [
        ("silent", "anullsrc=r=44100:d=2"),
        ("short", "sine=f=440:r=44100:d=0.2"),
        ("empty", "anullsrc=r=44100:d=0"),
    ] {
        let take = tmp.path().join(format!("{name}.wav"));
        synth(&ff, &take, source);
        for leveller in [true, false] {
            let copy = tmp.path().join("copy.wav");
            let l = level(&ff, &take, leveller, &copy).unwrap();
            assert_eq!(l.source_lufs, -70.0, "{name}");
            assert_eq!(decode(&ff, &copy).len(), decode(&ff, &take).len(), "{name}");
        }
        let mut plan = narration_plan(&[(&take, 0)], 2000);
        mix(&plan, &ff, &tmp.path().join("m.wav")).unwrap();
        // With a bed the take also keys the ducking.
        plan.music = vec![Bed::new(tmp.path().join("silent.wav"), 0.0)];
        mix(&plan, &ff, &tmp.path().join("m.wav")).unwrap();
    }
}

#[test]
fn the_final_gain_is_linear_and_peaks_are_limited() {
    let Some(ff) = ffmpeg() else { return };
    let tmp = tempfile::tempdir().unwrap();
    let steady = tmp.path().join("steady.wav");
    let peaky = tmp.path().join("peaky.wav");
    synth(&ff, &steady, "sine=f=300:r=44100:d=4");
    // A quiet tone with a 10 ms full-scale burst every second.
    synth(
        &ff,
        &peaky,
        "aevalsrc='if(lt(mod(t,1),0.01),0.95,0.1)*sin(2*PI*1000*t)':s=44100:d=4",
    );
    let run = |take: &Path| {
        let mut plan = narration_plan(&[(take, 0)], 4000);
        plan.level_speech = false;
        let out = tmp.path().join("mix.wav");
        let r = mix(&plan, &ff, &out).unwrap();
        let (i, tp) = measure(&ff, &out).unwrap();
        assert!((i + 16.0).abs() <= 0.5, "{r:?}");
        assert!(tp <= TRUE_PEAK_DBTP + 0.2, "{r:?}");
        r
    };
    let r = run(&steady);
    assert!((r.gain_db - 4.0).abs() < 0.5, "{r:?}");
    assert_eq!(r.peak_limited_db, 0.0, "{r:?}");
    let r = run(&peaky);
    assert!(r.peak_limited_db > 0.0, "{r:?}");
}

#[test]
fn the_limiter_does_not_delay_the_audio() {
    let Some(ff) = ffmpeg() else { return };
    let tmp = tempfile::tempdir().unwrap();
    let click = tmp.path().join("click.wav");
    // One click 1 s into an otherwise silent 2 s clip, placed as an effect so no levelling
    // touches it.
    let ok = Command::new(&ff)
        .args(["-v", "error", "-y", "-f", "lavfi", "-i"])
        .arg("aevalsrc='if(eq(n,48000),0.5,0)':s=48000:d=2")
        .args(["-ac", "2", "-c:a", "pcm_s16le"])
        .arg(&click)
        .status()
        .unwrap()
        .success();
    assert!(ok);
    let mut plan = narration_plan(&[], 2000);
    plan.effects = vec![crate::mix::Cue {
        path: click,
        at_ms: 0,
    }];
    let out = tmp.path().join("mix.wav");
    mix(&plan, &ff, &out).unwrap();
    let mixed = decode(&ff, &out);
    let peak = mixed
        .iter()
        .enumerate()
        .max_by(|a, b| a.1.abs().total_cmp(&b.1.abs()))
        .unwrap()
        .0
        / 2;
    assert!(peak.abs_diff(48_000) <= 1, "click moved to sample {peak}");
}

fn ends(first_db: Option<f64>, last_db: Option<f64>) -> TakeLevel {
    TakeLevel {
        source_lufs: -20.0,
        source_drift_db: None,
        drift_db: None,
        first_db,
        last_db,
    }
}

#[test]
fn jump_fixes_close_the_excess_with_a_margin_and_cap_the_gain() {
    let take = |first, last| Some(ends(Some(first), Some(last)));
    let levels = [
        take(-20.0, -20.0),
        // 4 dB louder than the end before: 1 dB over plus the margin comes off.
        take(-16.0, -16.0),
        // 2.9 dB under the corrected end (-16.0 - 1.25 = -17.25): within the threshold.
        take(-20.15, -20.0),
        // 9 dB over the end before: the gain stops at the cap and 6 dB stay.
        take(-11.0, -11.0),
        // No take in between: nothing to compare to.
        None,
        take(-5.0, -5.0),
        // Too little speech to measure the start.
        Some(ends(None, None)),
    ];
    let fixes = jump_fixes(&levels.iter().map(Option::as_ref).collect::<Vec<_>>());
    let gains: Vec<f64> = fixes.iter().map(|f| f.gain_db).collect();
    let jumps: Vec<Option<f64>> = fixes.iter().map(|f| f.jump_db).collect();
    assert_eq!(gains, [0.0, -1.25, 0.0, -3.0, 0.0, 0.0, 0.0]);
    let expected = [None, Some(2.75), Some(-2.9), Some(6.0), None, None, None];
    for (got, want) in jumps.iter().zip(expected) {
        match (got, want) {
            (Some(g), Some(w)) => assert!((g - w).abs() < 1e-9, "{jumps:?}"),
            (g, w) => assert_eq!(*g, w, "{jumps:?}"),
        }
    }
}

/// A take that fades 1 dB a second, then one that holds steady: the second starts louder than
/// the first ends, by more than the threshold and less than twice it.
#[test]
fn a_jump_the_mix_can_close_is_closed_in_the_report_and_in_the_audio() {
    let Some(ff) = ffmpeg() else { return };
    let tmp = tempfile::tempdir().unwrap();
    let (fading, steady) = (tmp.path().join("a.wav"), tmp.path().join("b.wav"));
    synth(
        &ff,
        &fading,
        "anoisesrc=d=10:c=pink:r=44100:a=0.3:seed=3,volume='pow(10,-t/20)':eval=frame",
    );
    synth(&ff, &steady, "anoisesrc=d=10:c=pink:r=44100:a=0.3:seed=4");

    let scratch = tmp.path().join("level.wav");
    let a = level(&ff, &fading, false, &scratch).unwrap();
    let b = level(&ff, &steady, false, &scratch).unwrap();
    let raw = b.first_db.unwrap() - a.last_db.unwrap();
    assert!(
        raw > JUMP_WARN_DB && raw < 2.0 * JUMP_WARN_DB,
        "the test takes jump {raw:.1} dB"
    );

    let fixes = jump_fixes(&[Some(&a), Some(&b)]);
    let reported = fixes[1].jump_db.unwrap();
    assert!(reported.abs() <= JUMP_WARN_DB, "reported {reported:.2}");
    assert!((reported - raw).abs() > 0.2, "nothing was corrected");

    let mut plan = narration_plan(&[(&fading, 0), (&steady, 10_000)], 20_000);
    plan.level_speech = false;
    let out = tmp.path().join("mix.wav");
    mix(&plan, &ff, &out).unwrap();
    let mixed = decode(&ff, &out);
    // The same 4 s windows `end_levels` compares.
    let heard = rms_db(&mixed, 10.5, 13.5) - rms_db(&mixed, 6.0, 9.5);
    let uncorrected = raw;
    assert!(
        (heard - reported).abs() < (heard - uncorrected).abs(),
        "mix {heard:.2} dB, report {reported:.2} dB, without the fix {uncorrected:.2} dB"
    );
}
