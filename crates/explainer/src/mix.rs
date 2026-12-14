//! Audio mix: narration, music beds and effect sounds to one loudness-normalised WAV.
//!
//! Callers see `AudioPlan` (what plays when, in absolute milliseconds) and `mix`. The
//! filtergraph, the two-pass loudness measurement and the final check all stay inside
//! ffmpeg and this module. The output is always 48 kHz stereo 16-bit PCM written with
//! bit-exact flags, so the same plan and inputs give the same bytes.
//!
//! Behaviour the plan promises:
//! - Narration clips are delayed to their start and summed.
//! - Each music bed loops to the length of the video, gets its gain and a fade at both
//!   ends, and is ducked while narration plays (sidechain compression keyed by the
//!   narration bus).
//! - Effects are delayed to their cue time.
//! - The sum is normalised to `target_lufs` integrated loudness with a true-peak ceiling of
//!   `TRUE_PEAK_DBTP`.

use crate::project::{Ms, Video, take_audio_path};
use serde::Deserialize;
use std::path::{Path, PathBuf};
use std::process::Command;

/// Default integrated loudness target (LUFS): the common level for web video.
pub const DEFAULT_TARGET_LUFS: f64 = -16.0;
/// True-peak ceiling (dBTP) the normalised mix stays under.
pub const TRUE_PEAK_DBTP: f64 = -1.5;

const SAMPLE_RATE: u32 = 48_000;

#[derive(Debug, Clone, PartialEq)]
pub struct Narration {
    pub path: PathBuf,
    pub start_ms: Ms,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Bed {
    pub path: PathBuf,
    pub gain_db: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Cue {
    pub path: PathBuf,
    pub at_ms: Ms,
}

#[derive(Debug, Clone, PartialEq)]
pub struct AudioPlan {
    pub total_ms: Ms,
    pub narration: Vec<Narration>,
    pub music: Vec<Bed>,
    pub effects: Vec<Cue>,
    pub target_lufs: f64,
}

/// What the mix measured on its own output.
#[derive(Debug, Clone, PartialEq, serde::Serialize, schemars::JsonSchema)]
pub struct MixReport {
    pub integrated_lufs: f64,
    pub true_peak_dbtp: f64,
    /// `linear` when loudnorm scaled the whole mix by one gain, `dynamic` when it had to
    /// fall back to adaptive gain (the mix has a large loudness range).
    pub mode: String,
}

#[derive(Debug, thiserror::Error)]
pub enum MixError {
    /// The plan names a file that is not there, or ffmpeg cannot handle the input.
    #[error("{0}")]
    Input(String),
    /// ffmpeg is missing a filter or failed to run.
    #[error("{0}")]
    Environment(String),
}

impl belay_core::Categorize for MixError {
    fn category(&self) -> belay_core::Category {
        match self {
            MixError::Input(_) => belay_core::Category::Invalid,
            MixError::Environment(_) => belay_core::Category::Unavailable,
        }
    }
}

/// Scene start times: each scene starts when the previous one ends, minus the overlap of the
/// transition into it. `overlap_ms[i]` is that overlap for scene `i` (0 for a cut, and always 0
/// for scene 0). The one place scene starts are computed.
pub fn scene_starts(scene_ms: &[Ms], overlap_ms: &[Ms]) -> Vec<Ms> {
    let mut at = 0;
    let mut out = Vec::with_capacity(scene_ms.len());
    for (i, d) in scene_ms.iter().enumerate() {
        let start = at - overlap_ms.get(i).copied().unwrap_or(0).min(at);
        out.push(start);
        at = start + d;
    }
    out
}

/// The overlap into each scene, in ms, frame-rounded the way `render` rounds it.
pub fn overlaps_ms(video: &Video) -> Vec<Ms> {
    video
        .scenes
        .iter()
        .enumerate()
        .map(|(i, s)| match s.transition {
            // Scene 0 has nothing to overlap, so its transition is a no-op.
            Some(_) if i > 0 => frame_rounded_ms(
                s.transition_ms
                    .unwrap_or(crate::project::DEFAULT_TRANSITION_MS),
                video.fps,
            ),
            _ => 0,
        })
        .collect()
}

/// Length of the whole video: the scenes end to end, less every transition overlap.
fn total_ms(scene_ms: &[Ms], overlap_ms: &[Ms]) -> Ms {
    scene_starts(scene_ms, overlap_ms)
        .last()
        .zip(scene_ms.last())
        .map_or(0, |(s, d)| s + d)
}

/// `duration_ms` rounded to a whole number of frames at `fps`, in ms, so audio and video
/// agree on where each scene begins.
pub fn frame_rounded_ms(duration_ms: Ms, fps: u32) -> Ms {
    let frames = (duration_ms as f64 * fps as f64 / 1000.0).round();
    (frames * 1000.0 / fps as f64).round() as Ms
}

/// How long each scene lasts, and which scenes have no take WAV yet.
pub struct SceneDurations {
    /// Frame-rounded, in scene order.
    pub ms: Vec<Ms>,
    /// Ids of scenes with no `takes/<id>.wav`; their duration comes from the last timed word.
    pub missing_takes: Vec<String>,
}

/// The one place a scene's length is decided: its narration (the take WAV's length, or the end
/// of its last timed word when there is no WAV yet) plus `tail_ms`, rounded to whole frames.
/// Render, audio and captions all call this so they agree on where every scene starts.
pub fn scene_durations(dir: &Path, video: &Video) -> Result<SceneDurations, MixError> {
    let mut ms = Vec::new();
    let mut missing_takes = Vec::new();
    for scene in &video.scenes {
        let wav = take_audio_path(dir, &scene.id);
        let spoken = if wav.is_file() {
            crate::voice::wav_info(&wav).map_err(MixError::Input)?.2
        } else {
            missing_takes.push(scene.id.clone());
            scene
                .words
                .iter()
                .filter_map(|w| w.end_ms)
                .max()
                .unwrap_or(0)
        };
        let tail = scene.tail_ms.unwrap_or(crate::project::DEFAULT_TAIL_MS);
        ms.push(frame_rounded_ms(spoken + tail, video.fps));
    }
    Ok(SceneDurations { ms, missing_takes })
}

impl AudioPlan {
    /// Join a loaded `Video` with each scene's duration (`scene_ms`, in scene order, already
    /// frame-rounded). Music and effect files resolve against the project directory `dir`.
    #[cfg(test)] // render always allows placeholder takes; tests pin the strict behaviour
    pub fn from_video(
        dir: &Path,
        video: &Video,
        scene_ms: &[Ms],
        target_lufs: Option<f64>,
    ) -> Result<AudioPlan, MixError> {
        AudioPlan::build(dir, video, scene_ms, target_lufs, false)
    }

    /// Like `from_video`, but a scene with no take WAV simply has no narration clip (the
    /// placeholder takes `init` writes), instead of failing the plan.
    pub fn from_video_allowing_missing_takes(
        dir: &Path,
        video: &Video,
        scene_ms: &[Ms],
        target_lufs: Option<f64>,
    ) -> Result<AudioPlan, MixError> {
        AudioPlan::build(dir, video, scene_ms, target_lufs, true)
    }

    fn build(
        dir: &Path,
        video: &Video,
        scene_ms: &[Ms],
        target_lufs: Option<f64>,
        skip_missing_takes: bool,
    ) -> Result<AudioPlan, MixError> {
        if scene_ms.len() != video.scenes.len() {
            return Err(MixError::Input(format!(
                "{} scene durations for {} scenes",
                scene_ms.len(),
                video.scenes.len()
            )));
        }
        let overlaps = overlaps_ms(video);
        let starts = scene_starts(scene_ms, &overlaps);
        let mut narration = Vec::new();
        for (scene, start_ms) in video.scenes.iter().zip(&starts) {
            let wav = take_audio_path(dir, &scene.id);
            if skip_missing_takes && !wav.is_file() {
                continue;
            }
            narration.push(Narration {
                path: existing(wav)?,
                start_ms: *start_ms,
            });
        }
        let mut effects = Vec::new();
        for e in &video.effects {
            let idx = video
                .scenes
                .iter()
                .position(|s| s.id == e.scene)
                .ok_or_else(|| {
                    MixError::Input(format!("effect names unknown scene {}", e.scene))
                })?;
            effects.push(Cue {
                path: existing(dir.join(&e.file))?,
                at_ms: starts[idx] + e.at_ms,
            });
        }
        let mut music = Vec::new();
        for m in &video.music {
            music.push(Bed {
                path: existing(dir.join(&m.file))?,
                gain_db: m.gain_db.unwrap_or(0.0),
            });
        }
        Ok(AudioPlan {
            total_ms: total_ms(scene_ms, &overlaps),
            narration,
            music,
            effects,
            target_lufs: target_lufs.unwrap_or(DEFAULT_TARGET_LUFS),
        })
    }
}

pub(crate) fn existing(path: PathBuf) -> Result<PathBuf, MixError> {
    if path.is_file() {
        Ok(path)
    } else {
        Err(MixError::Input(format!(
            "audio file {} does not exist",
            path.display()
        )))
    }
}

fn secs(ms: Ms) -> String {
    format!("{:.3}", ms as f64 / 1000.0)
}

/// The shared front of the graph: everything up to, and not including, loudness
/// normalisation. Inputs are numbered narration, then music, then effects, matching
/// `input_args`. The final pad `[mix]` is exactly `total_ms` long.
fn mix_graph(plan: &AudioPlan) -> String {
    let fmt = format!("aresample={SAMPLE_RATE},aformat=sample_fmts=fltp:channel_layouts=stereo");
    let total = secs(plan.total_ms);
    let mut parts: Vec<String> = Vec::new();
    let mut buses: Vec<&str> = Vec::new();
    let mut i = 0;

    let n_nar = plan.narration.len();
    if n_nar > 0 {
        let mut labels = String::new();
        for n in &plan.narration {
            parts.push(format!("[{i}:a]{fmt},adelay={d}|{d}[n{i}]", d = n.start_ms));
            labels.push_str(&format!("[n{i}]"));
            i += 1;
        }
        parts.push(format!(
            "{labels}amix=inputs={n_nar}:normalize=0:duration=longest,asplit=2[nar][key0];[key0]asetnsamples=n=1024:p=0[key]"
        ));
        buses.push("[nar]");
    }

    if !plan.music.is_empty() {
        let mut labels = String::new();
        let fade_out = if plan.total_ms >= 2000 {
            format!(",afade=t=out:st={}:d=1", secs(plan.total_ms - 1000))
        } else {
            String::new()
        };
        let n_mus = plan.music.len();
        for b in &plan.music {
            parts.push(format!(
                "[{i}:a]{fmt},volume={g}dB,asetpts=N/SR/TB,atrim=end={total},afade=t=in:d=0.5{fade_out}[m{i}]",
                g = b.gain_db
            ));
            labels.push_str(&format!("[m{i}]"));
            i += 1;
        }
        parts.push(format!(
            "{labels}amix=inputs={n_mus}:normalize=0:duration=longest,asetnsamples=n=1024:p=0[beds]"
        ));
        if n_nar > 0 {
            parts.push(
                "[beds][key]sidechaincompress=threshold=0.02:ratio=8:attack=20:release=400:makeup=1[duck]"
                    .into(),
            );
            buses.push("[duck]");
        } else {
            buses.push("[beds]");
        }
    }

    if !plan.effects.is_empty() {
        let mut labels = String::new();
        let n_fx = plan.effects.len();
        for e in &plan.effects {
            parts.push(format!("[{i}:a]{fmt},adelay={d}|{d}[e{i}]", d = e.at_ms));
            labels.push_str(&format!("[e{i}]"));
            i += 1;
        }
        parts.push(format!(
            "{labels}amix=inputs={n_fx}:normalize=0:duration=longest[fx]"
        ));
        buses.push("[fx]");
    }

    let n = buses.len();
    // amix takes its output timestamps from whichever input frame it sees first. Under CPU
    // load that is sometimes a frame with no timestamp, the samples are identical but atrim
    // then counts from garbage and the file loses its first second (seen at 3 of 800 runs).
    // asetpts rebuilds the timestamps from the sample count so the length cannot depend on
    // scheduling.
    // A silent source keeps the graph valid for an empty plan and fixes the length.
    parts.push(format!(
        "{}amix=inputs={n}:normalize=0:duration=longest,asetpts=N/SR/TB,apad=whole_dur={total},atrim=end={total}[mix]",
        buses.join("")
    ));
    // A narration bus that nothing keys still needs a sink when there is no music.
    if n_nar > 0 && plan.music.is_empty() {
        parts.push("[key]anullsink".into());
    }
    parts.join(";")
}

fn input_args(plan: &AudioPlan) -> Vec<String> {
    let mut a = Vec::new();
    for n in &plan.narration {
        a.extend(["-i".into(), n.path.display().to_string()]);
    }
    for m in &plan.music {
        a.extend([
            "-stream_loop".into(),
            "-1".into(),
            "-i".into(),
            m.path.display().to_string(),
        ]);
    }
    for e in &plan.effects {
        a.extend(["-i".into(), e.path.display().to_string()]);
    }
    a
}

fn run(ffmpeg: &Path, args: &[String]) -> Result<String, MixError> {
    let out = Command::new(ffmpeg)
        .args(["-hide_banner", "-nostdin", "-nostats", "-y"])
        .args(args)
        .output()
        .map_err(|e| MixError::Environment(format!("cannot run ffmpeg: {e}")))?;
    let log = String::from_utf8_lossy(&out.stderr).into_owned();
    if out.status.success() {
        return Ok(log);
    }
    let tail: Vec<&str> = log.lines().rev().take(8).collect();
    let tail = tail.into_iter().rev().collect::<Vec<_>>().join("\n");
    if log.contains("No such filter") {
        Err(MixError::Environment(format!(
            "ffmpeg lacks a filter the mix needs (loudnorm, sidechaincompress, ebur128): {tail}"
        )))
    } else {
        Err(MixError::Input(format!("ffmpeg mix failed: {tail}")))
    }
}

#[derive(Deserialize)]
struct LoudnormStats {
    input_i: String,
    input_tp: String,
    input_lra: String,
    input_thresh: String,
    target_offset: String,
    #[serde(default)]
    normalization_type: String,
}

/// The JSON object loudnorm prints at the end of its stderr.
fn loudnorm_json(log: &str) -> Result<LoudnormStats, MixError> {
    let end = log.rfind('}');
    let start = end.and_then(|e| log[..e].rfind('{'));
    match (start, end) {
        (Some(s), Some(e)) => serde_json::from_str(&log[s..=e])
            .map_err(|e| MixError::Environment(format!("cannot read loudnorm output: {e}"))),
        _ => Err(MixError::Environment(
            "loudnorm printed no measurement".into(),
        )),
    }
}

/// Measure integrated loudness and true peak of `wav` with the EBU R128 filter.
pub fn measure(ffmpeg: &Path, wav: &Path) -> Result<(f64, f64), MixError> {
    let log = run(
        ffmpeg,
        &[
            "-i".into(),
            wav.display().to_string(),
            "-af".into(),
            "ebur128=peak=true".into(),
            "-f".into(),
            "null".into(),
            "-".into(),
        ],
    )?;
    let summary = log
        .rfind("Summary:")
        .map(|i| &log[i..])
        .ok_or_else(|| MixError::Environment("ebur128 printed no summary".into()))?;
    let grab = |section: &str, key: &str| -> Option<f64> {
        let rest = &summary[summary.find(section)?..];
        let line = rest.lines().find(|l| l.trim_start().starts_with(key))?;
        line.trim_start()[key.len()..]
            .split_whitespace()
            .next()?
            .parse()
            .ok()
    };
    match (
        grab("Integrated loudness", "I:"),
        grab("True peak", "Peak:"),
    ) {
        (Some(i), Some(p)) => Ok((i, p)),
        _ => Err(MixError::Environment(
            "cannot parse the ebur128 summary".into(),
        )),
    }
}

/// Write the mix of `plan` to `out_wav` and report what it measures.
pub fn mix(plan: &AudioPlan, ffmpeg: &Path, out_wav: &Path) -> Result<MixReport, MixError> {
    // Stage 1: mix down to float PCM. Stage 2 and 3 read that file, so loudness work sees one
    // input with steady frame sizes and gives the same bytes on every run (a live
    // multi-input graph into loudnorm did not).
    let pre = out_wav.with_extension("premix.wav");
    let mut args = input_args(plan);
    args.extend([
        "-filter_complex".into(),
        format!("{};[mix]aresample={SAMPLE_RATE}[out]", mix_graph(plan)),
        "-map".into(),
        "[out]".into(),
        "-map_metadata".into(),
        "-1".into(),
        "-fflags".into(),
        "+bitexact".into(),
        "-flags:a".into(),
        "+bitexact".into(),
        "-c:a".into(),
        "pcm_f32le".into(),
        pre.display().to_string(),
    ]);
    run(ffmpeg, &args)?;
    let result = normalise(plan, ffmpeg, &pre, out_wav);
    let _ = std::fs::remove_file(&pre);
    result
}

fn normalise(
    plan: &AudioPlan,
    ffmpeg: &Path,
    pre: &Path,
    out_wav: &Path,
) -> Result<MixReport, MixError> {
    let target = plan.target_lufs;
    let norm_base = format!("loudnorm=I={target}:TP={TRUE_PEAK_DBTP}:LRA=20");
    let measure_args = [
        "-i".to_string(),
        pre.display().to_string(),
        "-af".into(),
        format!("{norm_base}:print_format=json"),
        "-f".into(),
        "null".into(),
        "-".into(),
    ];
    let stats = loudnorm_json(&run(ffmpeg, &measure_args)?)?;

    // loudnorm upsamples to 192 kHz internally; bring it back before the limiter. Its linear
    // mode can land a few tenths of a LU off the target (it estimates gain from its own
    // measurement), so the result is re-measured with ebur128 and, if it is off, the pass
    // runs once more aimed at the compensating target.
    let render_pass = |aim: f64| -> Result<(LoudnormStats, f64, f64), MixError> {
        let norm = format!(
            "loudnorm=I={aim}:TP={TRUE_PEAK_DBTP}:LRA=20:measured_I={}:measured_TP={}:measured_LRA={}:measured_thresh={}:offset={}:linear=true:print_format=json",
            stats.input_i, stats.input_tp, stats.input_lra, stats.input_thresh, stats.target_offset
        );
        let limit = format!("aresample={SAMPLE_RATE},alimiter=limit=0.84:level=false");
        let args = [
            "-i".to_string(),
            pre.display().to_string(),
            "-af".into(),
            format!("{norm},{limit}"),
            "-map_metadata".into(),
            "-1".into(),
            "-fflags".into(),
            "+bitexact".into(),
            "-flags:a".into(),
            "+bitexact".into(),
            "-c:a".into(),
            "pcm_s16le".into(),
            "-ar".into(),
            SAMPLE_RATE.to_string(),
            "-ac".into(),
            "2".into(),
            out_wav.display().to_string(),
        ];
        let applied = loudnorm_json(&run(ffmpeg, &args)?)?;
        let (i, tp) = measure(ffmpeg, out_wav)?;
        Ok((applied, i, tp))
    };
    let (mut applied, mut integrated_lufs, mut true_peak_dbtp) = render_pass(target)?;
    let err = target - integrated_lufs;
    if err.abs() > 0.2 {
        let aim = (target + err).clamp(-70.0, -5.0);
        (applied, integrated_lufs, true_peak_dbtp) = render_pass(aim)?;
    }
    Ok(MixReport {
        integrated_lufs,
        true_peak_dbtp,
        mode: applied.normalization_type,
    })
}

#[cfg(test)]
pub(crate) fn graph_for_test(plan: &AudioPlan) -> String {
    mix_graph(plan)
}
