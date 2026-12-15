//! Speech loudness of narration takes.
//!
//! `level` writes a copy of one take that plays at the common speech loudness, and measures it.
//! `report` does that for every take of a project and says where the level jumps between
//! scenes. The take files are only read, and a copy has as many samples as its take decodes to
//! at 48 kHz, so word times hold.
//!
//! ffmpeg does the levelling (`dynaudnorm`) and the loudness measurement (`ebur128`). Drift and
//! jumps are about what a listener hears change, so they compare the RMS level of the first and
//! last seconds of speech, which is computed here.

use crate::mix::{
    BITEXACT, MixError, SAMPLE_RATE, SILENCE_LUFS, input_format, loudness_summary, run,
};
use crate::project::{Video, take_audio_path};
use std::path::Path;

/// Integrated loudness every take is brought to (LUFS). Music and effect gains are relative to
/// this.
const TAKE_LUFS: f64 = -20.0;
/// A scene-start jump above this (dB, either way) is worth a warning.
pub const JUMP_WARN_DB: f64 = 3.0;
/// Extra correction (dB) beyond the excess over `JUMP_WARN_DB`, so a corrected jump is clearly
/// under the threshold and not on it.
const JUMP_MARGIN_DB: f64 = 0.25;
/// The most gain (dB, either way) one take is given to close a jump. A bigger jump keeps its
/// remainder and is warned about.
const MAX_JUMP_GAIN_DB: f64 = 3.0;
/// ebur128 needs 400 ms of audio, so a shorter take is repeated to at least this many seconds
/// to measure it.
const MEASURE_SECONDS: u64 = 3;
/// Evens out drift over a window of about 2 s (9 frames of 200 ms).
const LEVELLER: &str = "dynaudnorm=f=200:g=9:p=0.9:m=20:b=1";

/// Interleaved stereo samples in one 50 ms level frame.
const FRAME_SAMPLES: usize = SAMPLE_RATE as usize / 20 * 2;
/// Level frames quieter than this (dBFS) are pauses, not speech.
const SPEECH_FLOOR_DB: f64 = -45.0;
/// Speech frames at each end of a take that drift and jumps compare: 4 s.
const END_FRAMES: usize = 80;

/// What `level` measured on one take.
#[derive(Debug, Clone, PartialEq)]
pub struct TakeLevel {
    /// Integrated loudness of the take as it is on disk.
    pub source_lufs: f64,
    /// Last speech level minus first, on disk. `None` when there is too little speech.
    pub source_drift_db: Option<f64>,
    /// The same on the levelled copy.
    pub drift_db: Option<f64>,
    /// Speech level (dBFS) of the first seconds of the levelled copy.
    pub first_db: Option<f64>,
    /// Speech level (dBFS) of the last seconds of the levelled copy.
    pub last_db: Option<f64>,
}

/// One take's line in the `check` report.
#[derive(Debug, Clone, PartialEq, serde::Serialize, schemars::JsonSchema)]
pub struct TakeReport {
    pub scene: String,
    /// Integrated loudness of the take file; -70 when it is silent or too short to measure.
    pub integrated_lufs: f64,
    /// How much louder (positive) or quieter the take file ends than it starts: the speech level
    /// of its last 4 s minus that of its first 4 s, in dB. For information only; no threshold.
    pub source_drift_db: Option<f64>,
    /// The same as it plays in the mix, also for information only.
    pub drift_db: Option<f64>,
    /// Level change in the mix from the end of the previous scene's speech to the start of this
    /// one's. Null for the first scene and next to a scene with no take.
    pub jump_db: Option<f64>,
}

/// What the mix does at the start of one take to close its level jump.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct JumpFix {
    /// Gain (dB) applied to the whole take; 0 when the jump is within `JUMP_WARN_DB`.
    pub gain_db: f64,
    /// Level change from the previous take's end to this take's start once `gain_db` is
    /// applied. `None` for the first take, after a gap, or when either end has too little speech.
    pub jump_db: Option<f64>,
}

/// The gain each take gets so that the level change into it is within `JUMP_WARN_DB`, for takes
/// in scene order. A `None` is a scene with no take: it breaks the chain, so the take after it
/// has no jump. A jump over the threshold is closed by its excess plus `JUMP_MARGIN_DB`, towards
/// the previous take's end, but by at most `MAX_JUMP_GAIN_DB`; a bigger jump keeps the rest.
/// Each boundary uses the previous take's end after its own gain, so the fixes add up along the
/// scenes. `report` and the mix both call this, so `check` shows what plays.
pub fn jump_fixes(levels: &[Option<&TakeLevel>]) -> Vec<JumpFix> {
    let mut previous_end: Option<f64> = None;
    let mut fixes = Vec::with_capacity(levels.len());
    for level in levels {
        let Some(l) = level else {
            previous_end = None;
            fixes.push(JumpFix {
                gain_db: 0.0,
                jump_db: None,
            });
            continue;
        };
        let raw = l
            .first_db
            .zip(previous_end)
            .map(|(first, last)| first - last);
        let gain_db = match raw {
            Some(jump) if jump.abs() > JUMP_WARN_DB => {
                -jump.signum() * (jump.abs() - JUMP_WARN_DB + JUMP_MARGIN_DB).min(MAX_JUMP_GAIN_DB)
            }
            _ => 0.0,
        };
        fixes.push(JumpFix {
            gain_db,
            jump_db: raw.map(|j| j + gain_db),
        });
        previous_end = l.last_db.map(|last| last + gain_db);
    }
    fixes
}

/// Write `out` as `take` at the common speech loudness (48 kHz stereo float WAV, so a peak over
/// full scale survives until the mix limits it), evening out its drift first when `leveller`.
/// A take under 400 ms is brought to the same loudness but not evened out, and a take too quiet
/// to measure keeps its level. Scratch files go beside `out`.
pub fn level(
    ffmpeg: &Path,
    take: &Path,
    leveller: bool,
    out: &Path,
) -> Result<TakeLevel, MixError> {
    let raw = out.with_extension("f32");
    let source = decode(ffmpeg, take, &input_format(), &raw)?;
    // dynaudnorm peak-normalises a take too short to even out, and the result still could not be
    // measured to bring it back down.
    let shaped = if leveller && source.lufs > SILENCE_LUFS {
        // dynaudnorm caps the gain it will add, so a very quiet take would keep much of its
        // drift. Bring it to the common loudness first.
        let filters = format!(
            "{},volume={}dB,{LEVELLER}",
            input_format(),
            gain_to_common(source.lufs)
        );
        decode(ffmpeg, take, &filters, &raw)?
    } else {
        source.clone()
    };
    let gain_db = gain_to_common(if shaped.lufs > SILENCE_LUFS {
        shaped.lufs
    } else {
        repeated_loudness(ffmpeg, &raw)?
    });

    // `raw` holds the last decode, which is the one `shaped` measured.
    let mut args = raw_input(&raw);
    args.extend(["-af".into(), format!("volume={gain_db}dB")]);
    args.extend(BITEXACT.map(String::from));
    args.extend(["-c:a".into(), "pcm_f32le".into(), out.display().to_string()]);
    run(ffmpeg, &args)?;
    let _ = std::fs::remove_file(&raw);

    let ends = end_levels(&shaped.frames_db, gain_db);
    Ok(TakeLevel {
        source_lufs: source.lufs,
        source_drift_db: end_levels(&source.frames_db, 0.0).map(|(first, last)| last - first),
        drift_db: ends.map(|(first, last)| last - first),
        first_db: ends.map(|e| e.0),
        last_db: ends.map(|e| e.1),
    })
}

/// The gain that brings audio measuring `lufs` to `TAKE_LUFS`; 0 when there is nothing to
/// measure.
fn gain_to_common(lufs: f64) -> f64 {
    if lufs > SILENCE_LUFS {
        TAKE_LUFS - lufs
    } else {
        0.0
    }
}

/// ffmpeg arguments that read `raw`, a file `decode` wrote.
fn raw_input(raw: &Path) -> Vec<String> {
    let rate = SAMPLE_RATE.to_string();
    let mut args: Vec<String> = ["-f", "f32le", "-ar", &rate, "-ac", "2", "-i"]
        .map(String::from)
        .to_vec();
    args.push(raw.display().to_string());
    args
}

/// Integrated loudness of `raw` played over and over, for audio too short to measure once.
/// Silence still reads -70.
fn repeated_loudness(ffmpeg: &Path, raw: &Path) -> Result<f64, MixError> {
    let bytes = std::fs::metadata(raw)
        .map_err(|e| MixError::Environment(format!("cannot read {}: {e}", raw.display())))?
        .len();
    if bytes == 0 {
        return Ok(SILENCE_LUFS);
    }
    let wanted = MEASURE_SECONDS * u64::from(SAMPLE_RATE) * 2 * 4;
    let mut args = vec!["-stream_loop".into(), wanted.div_ceil(bytes).to_string()];
    args.extend(raw_input(raw));
    args.extend(["-af", "ebur128=peak=true", "-f", "null", "-"].map(String::from));
    Ok(loudness_summary(&run(ffmpeg, &args)?)?.0)
}

/// Write `out` as `src` with `gain_db` applied (48 kHz stereo float WAV, like `level` writes).
pub fn apply_gain(ffmpeg: &Path, src: &Path, gain_db: f64, out: &Path) -> Result<(), MixError> {
    let mut args = vec!["-i".to_string(), src.display().to_string()];
    args.extend(["-af".into(), format!("volume={gain_db}dB")]);
    args.extend(BITEXACT.map(String::from));
    args.extend(["-c:a".into(), "pcm_f32le".into(), out.display().to_string()]);
    run(ffmpeg, &args).map(|_| ())
}

/// Level every take of `video` under project directory `dir`, with the project's leveller
/// setting, and report each one. Nothing is written to the project.
pub fn report(ffmpeg: &Path, dir: &Path, video: &Video) -> Result<Vec<TakeReport>, MixError> {
    let tmp = tempfile::tempdir()
        .map_err(|e| MixError::Environment(format!("cannot create a temp dir: {e}")))?;
    let out = tmp.path().join("take.wav");
    let mut scenes = Vec::new();
    let mut levels = Vec::new();
    for scene in &video.scenes {
        let take = take_audio_path(dir, &scene.id);
        if take.is_file() {
            scenes.push(&scene.id);
            levels.push(Some(level(ffmpeg, &take, video.speech_leveller, &out)?));
        } else {
            levels.push(None);
        }
    }
    let fixes = jump_fixes(&levels.iter().map(Option::as_ref).collect::<Vec<_>>());
    let reports = scenes
        .into_iter()
        .zip(
            levels
                .iter()
                .zip(&fixes)
                .filter_map(|(l, f)| Some((l.as_ref()?, f))),
        )
        .map(|(scene, (l, fix))| TakeReport {
            scene: scene.clone(),
            integrated_lufs: l.source_lufs,
            source_drift_db: l.source_drift_db,
            drift_db: l.drift_db,
            jump_db: fix.jump_db,
        })
        .collect();
    Ok(reports)
}

#[derive(Clone)]
struct Decoded {
    lufs: f64,
    /// RMS of each 50 ms frame, dBFS.
    frames_db: Vec<f64>,
}

/// Run `take` through `filters` into the raw stereo f32 file `raw` and measure the result.
fn decode(ffmpeg: &Path, take: &Path, filters: &str, raw: &Path) -> Result<Decoded, MixError> {
    let log = run(
        ffmpeg,
        &[
            "-i".into(),
            take.display().to_string(),
            "-af".into(),
            format!("{filters},ebur128=peak=true"),
            "-f".into(),
            "f32le".into(),
            raw.display().to_string(),
        ],
    )?;
    let (lufs, _) = loudness_summary(&log)?;
    let bytes = std::fs::read(raw)
        .map_err(|e| MixError::Environment(format!("cannot read {}: {e}", raw.display())))?;
    let frames_db = bytes
        .as_chunks::<4>()
        .0
        .chunks(FRAME_SAMPLES)
        .map(|frame| {
            let power: f64 = frame
                .iter()
                .map(|b| f64::from(f32::from_le_bytes(*b)).powi(2))
                .sum();
            10.0 * (power / frame.len() as f64).log10()
        })
        .collect();
    Ok(Decoded { lufs, frames_db })
}

/// Mean level of the first and of the last 4 s of speech once `gain_db` is applied (the two
/// halves when there is less than 8 s). `None` with fewer than 2 speech frames.
fn end_levels(frames_db: &[f64], gain_db: f64) -> Option<(f64, f64)> {
    let speech: Vec<f64> = frames_db
        .iter()
        .map(|db| db + gain_db)
        .filter(|db| *db > SPEECH_FLOOR_DB)
        .collect();
    let n = END_FRAMES.min(speech.len() / 2);
    if n == 0 {
        return None;
    }
    let mean = |part: &[f64]| part.iter().sum::<f64>() / part.len() as f64;
    Some((mean(&speech[..n]), mean(&speech[speech.len() - n..])))
}
