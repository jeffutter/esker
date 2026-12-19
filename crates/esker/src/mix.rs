//! Audio mix: narration, music beds and effect sounds to one loudness-normalised WAV.
//!
//! Callers see `AudioPlan` (what plays when, in absolute milliseconds) and `mix`. The
//! filtergraph, the per-take levelling (`speech`), the loudness measurement and the final
//! check all stay behind `mix`. The output is always 48 kHz stereo 16-bit PCM written with
//! bit-exact flags, so the same plan and inputs give the same bytes.
//!
//! Behaviour the plan promises:
//! - Each narration clip is brought to one speech loudness on a temporary copy (with
//!   `level_speech`, its in-take drift is evened out first), then delayed to its start and
//!   summed. Sample counts do not change, and the take files are only read.
//! - Each music bed loops to the length of the video, gets its gain and a fade at both
//!   ends, and is ducked while narration plays (sidechain compression keyed by the
//!   narration bus).
//! - Effects are delayed to their cue time.
//! - The sum is normalised to `target_lufs` integrated loudness by one gain for the whole
//!   mix, and a peak limiter holds the true-peak ceiling of `TRUE_PEAK_DBTP`.

use crate::project::{Length, Ms, Video, take_audio_path};
use crate::speech;
use std::path::{Path, PathBuf};
use std::process::Command;

/// Default integrated loudness target (LUFS) of the finished mix, unless the project sets one.
pub const DEFAULT_TARGET_LUFS: f64 = -18.0;
/// True-peak ceiling (dBTP) the normalised mix stays under.
pub const TRUE_PEAK_DBTP: f64 = -1.5;
/// The integrated loudness ebur128 reports when it has nothing to measure: silence, or less
/// than 400 ms of audio.
pub(crate) const SILENCE_LUFS: f64 = -70.0;

pub(crate) const SAMPLE_RATE: u32 = 48_000;

/// Output options that keep a written file the same bytes on every run.
pub(crate) const BITEXACT: [&str; 6] = [
    "-map_metadata",
    "-1",
    "-fflags",
    "+bitexact",
    "-flags:a",
    "+bitexact",
];

/// The filters every input goes through first. `speech` measures takes behind the same chain,
/// so a mono take reads as loud there as it plays in the mix.
pub(crate) fn input_format() -> String {
    format!("aresample={SAMPLE_RATE},aformat=sample_fmts=fltp:channel_layouts=stereo")
}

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
    /// Whether the speech leveller evens out each narration clip. The common-loudness gain
    /// applies either way.
    pub level_speech: bool,
}

/// What the mix measured on its own output.
#[derive(Debug, Clone, PartialEq, serde::Serialize, schemars::JsonSchema)]
pub struct MixReport {
    pub integrated_lufs: f64,
    pub true_peak_dbtp: f64,
    /// The one gain applied to the whole mix to reach the target.
    pub gain_db: f64,
    /// How far the loudest peak would have passed the true-peak ceiling after `gain_db`; the
    /// limiter took that much off. 0 when nothing was limited.
    pub peak_limited_db: f64,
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

/// Each scene's view of the `[beats]` grid, given the scene `starts`; all `None` without
/// `[beats]`. Beat positions inside a scene resolve against this, so it sits beside
/// `scene_starts`, the one place starts are decided.
pub fn scene_grids(video: &Video, starts: &[Ms]) -> Vec<Option<crate::project::BeatGrid>> {
    starts
        .iter()
        .map(|&s| video.beats.as_ref().map(|b| b.grid_for(s, video.fps)))
        .collect()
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
    /// Whole frames, in scene order. Includes the transition into the next scene, which
    /// overlaps the end of this one.
    pub ms: Vec<Ms>,
    /// Ids of scenes with no `takes/<id>.wav`; their duration comes from the last timed word.
    pub missing_takes: Vec<String>,
}

/// The one place a scene's length is decided: its narration (the take WAV's length, or the end
/// of its last timed word when there is no WAV yet) plus `tail_ms`, rounded up to whole frames,
/// plus the overlap of the transition into the next scene. The next scene therefore starts, and
/// speaks, at least `tail_ms` after this take ends, whether it cuts in or transitions.
///
/// A scene with a beat or bar `duration` ends on the `[beats]` grid instead: its end is the beat
/// that is that many beats after the first beat at or after where it starts (within half a
/// frame), so a scene after one that ended off the grid absorbs the gap, and the first scene
/// also covers `offset_ms`. The end is rounded to a frame as an exact grid time, and the body is
/// the difference of two rounded boundaries, so rounding never adds up across many scenes.
/// Render, audio and captions all call this so they agree on where every scene starts.
pub fn scene_durations(dir: &Path, video: &Video) -> Result<SceneDurations, MixError> {
    let fps = Ms::from(video.fps);
    let frame_ms = 1000.0 / f64::from(video.fps);
    let mut ms = Vec::new();
    let mut missing_takes = Vec::new();
    // Where the current scene starts: the sum of the earlier bodies (transitions overlap the
    // tail of a body, so they never move a start).
    let mut cursor_ms: Ms = 0;
    let outgoing = overlaps_ms(video).into_iter().skip(1).chain([0]);
    for (scene, outgoing_ms) in video.scenes.iter().zip(outgoing) {
        // Frames the scene has available when its end is fixed by the grid.
        let grid_frames = match scene.duration {
            Some(Length::Beats(n)) => {
                let b = video.beats.as_ref().ok_or_else(|| {
                    MixError::Input(format!(
                        "scene \"{}\": a beat duration needs a [beats] table",
                        scene.id
                    ))
                })?;
                let beat = 60_000.0 / b.bpm;
                let offset = b.offset_ms as f64;
                let k = ((cursor_ms as f64 - offset - frame_ms / 2.0 - 1.0) / beat)
                    .ceil()
                    .max(0.0);
                let end_ms = offset + (k + n) * beat;
                let end_frame = (end_ms * f64::from(video.fps) / 1000.0).round() as Ms;
                let start_frame = (cursor_ms * fps + 500) / 1000;
                if end_frame <= start_frame {
                    return Err(MixError::Input(format!(
                        "scene \"{}\": {n} beats at {} bpm is shorter than one frame at {} fps",
                        scene.id, b.bpm, video.fps
                    )));
                }
                Some(end_frame)
            }
            _ => None,
        };
        let body_ms = if scene.silent {
            // Validated at load: a silent scene always has a duration. No take is read or missed.
            match (scene.duration, grid_frames) {
                (_, Some(end)) => frames_to_ms(end, video.fps) - cursor_ms,
                (Some(Length::Ms(d)), None) => frame_rounded_ms(d, video.fps),
                _ => 0,
            }
        } else {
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
            // Up, not to nearest: rounding down would cut the quiet short of `tail_ms`.
            let needed = ((spoken + tail) * fps).div_ceil(1000);
            match (scene.duration, grid_frames) {
                (Some(Length::Ms(duration)), _) => {
                    let fit = (duration * fps + 500) / 1000;
                    if needed > fit {
                        return Err(MixError::Input(format!(
                            "scene \"{}\": duration {duration} ms is shorter than its narration {spoken} ms plus tail {tail} ms ({} ms); raise duration or shorten the narration",
                            scene.id,
                            spoken + tail
                        )));
                    }
                    frames_to_ms(fit, video.fps)
                }
                (_, Some(end)) => {
                    let grid_ms = frames_to_ms(end, video.fps) - cursor_ms;
                    if needed > end - (cursor_ms * fps + 500) / 1000 {
                        return Err(MixError::Input(format!(
                            "scene \"{}\": its beat duration lasts {grid_ms} ms on the grid, shorter than its narration {spoken} ms plus tail {tail} ms ({} ms); lengthen duration or shorten the narration",
                            scene.id,
                            spoken + tail
                        )));
                    }
                    grid_ms
                }
                (_, None) => frames_to_ms(needed, video.fps),
            }
        };
        cursor_ms += body_ms;
        ms.push(body_ms + outgoing_ms);
    }
    Ok(SceneDurations { ms, missing_takes })
}

/// Time of a frame boundary, in whole ms.
fn frames_to_ms(frames: Ms, fps: u32) -> Ms {
    (frames as f64 * 1000.0 / f64::from(fps)).round() as Ms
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
            if scene.silent {
                continue;
            }
            let wav = take_audio_path(dir, &scene.id);
            if skip_missing_takes && !wav.is_file() {
                continue;
            }
            narration.push(Narration {
                path: existing(wav)?,
                start_ms: *start_ms,
            });
        }
        let grids = scene_grids(video, &starts);
        let mut effects = Vec::new();
        for e in &video.effects {
            let idx = video
                .scenes
                .iter()
                .position(|s| s.id == e.scene)
                .ok_or_else(|| {
                    MixError::Input(format!("effect names unknown scene {}", e.scene))
                })?;
            let local_ms = match &e.beat_at {
                Some(at) => video.scenes[idx]
                    .resolve_with(at, grids[idx].as_ref())
                    .map_err(MixError::Input)?,
                None => e.at_ms,
            };
            effects.push(Cue {
                path: existing(dir.join(&e.file))?,
                at_ms: starts[idx] + local_ms,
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
            level_speech: video.speech_leveller,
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
    let fmt = input_format();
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

pub(crate) fn run(ffmpeg: &Path, args: &[String]) -> Result<String, MixError> {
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
            "ffmpeg lacks a filter the mix needs (dynaudnorm, alimiter, sidechaincompress, ebur128): {tail}"
        )))
    } else {
        Err(MixError::Input(format!("ffmpeg mix failed: {tail}")))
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
    loudness_summary(&log)
}

/// Integrated loudness (LUFS) and true peak (dBTP) from the summary `ebur128=peak=true` prints.
pub(crate) fn loudness_summary(log: &str) -> Result<(f64, f64), MixError> {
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
    // Level each take into a temp copy and mix those.
    let takes = tempfile::tempdir()
        .map_err(|e| MixError::Environment(format!("cannot create a temp dir: {e}")))?;
    let mut levelled = plan.clone();
    let mut measured = Vec::new();
    for (i, n) in levelled.narration.iter_mut().enumerate() {
        let out = takes.path().join(format!("take{i}.wav"));
        measured.push(speech::level(ffmpeg, &n.path, plan.level_speech, &out)?);
        n.path = out;
    }
    // Close level jumps between neighbouring takes, as `check` reports them.
    let fixes = speech::jump_fixes(&measured.iter().map(Some).collect::<Vec<_>>());
    for (i, (n, fix)) in levelled.narration.iter_mut().zip(&fixes).enumerate() {
        if fix.gain_db != 0.0 {
            let out = takes.path().join(format!("take{i}-fixed.wav"));
            speech::apply_gain(ffmpeg, &n.path, fix.gain_db, &out)?;
            n.path = out;
        }
    }

    // Mix down to float PCM first. Loudness work then reads one input with steady frame sizes
    // and gives the same bytes on every run.
    let pre = takes.path().join("premix.wav");
    let mut args = input_args(&levelled);
    args.extend([
        "-filter_complex".into(),
        format!("{};[mix]aresample={SAMPLE_RATE}[out]", mix_graph(&levelled)),
        "-map".into(),
        "[out]".into(),
    ]);
    args.extend(BITEXACT.map(String::from));
    args.extend(["-c:a".into(), "pcm_f32le".into(), pre.display().to_string()]);
    run(ffmpeg, &args)?;
    normalise(plan.target_lufs, ffmpeg, &pre, out_wav)
}

/// Scale the premix to `target` by one static gain, with a limiter for the peaks that gain
/// pushes over the ceiling. loudnorm is not used: it silently switches to adaptive gain on
/// steady or peaky input, which moves levels within the video.
fn normalise(
    target: f64,
    ffmpeg: &Path,
    pre: &Path,
    out_wav: &Path,
) -> Result<MixReport, MixError> {
    let (premix_lufs, premix_peak) = measure(ffmpeg, pre)?;
    // ebur128 reads -70 for silence: there is nothing to scale.
    let audible = premix_lufs > SILENCE_LUFS;
    let render_pass = |gain: f64| -> Result<(f64, f64), MixError> {
        // Limiting at 192 kHz catches the peaks between samples. `latency=1` makes the limiter
        // give back the delay of its lookahead.
        let filters = format!(
            "volume={gain}dB,aresample=192000,alimiter=limit=0.84:level=false:latency=1,aresample={SAMPLE_RATE}"
        );
        let mut args = vec![
            "-i".to_string(),
            pre.display().to_string(),
            "-af".into(),
            filters,
        ];
        args.extend(BITEXACT.map(String::from));
        args.extend([
            "-c:a".into(),
            "pcm_s16le".into(),
            "-ar".into(),
            SAMPLE_RATE.to_string(),
            "-ac".into(),
            "2".into(),
            out_wav.display().to_string(),
        ]);
        run(ffmpeg, &args)?;
        measure(ffmpeg, out_wav)
    };
    let mut gain_db = if audible { target - premix_lufs } else { 0.0 };
    let (mut integrated_lufs, mut true_peak_dbtp) = render_pass(gain_db)?;
    // Limiting takes some loudness away, so aim once more if it took enough to matter.
    let err = target - integrated_lufs;
    if audible && err.abs() > 0.2 {
        gain_db += err;
        (integrated_lufs, true_peak_dbtp) = render_pass(gain_db)?;
    }
    Ok(MixReport {
        integrated_lufs,
        true_peak_dbtp,
        gain_db,
        peak_limited_db: (premix_peak + gain_db - TRUE_PEAK_DBTP).max(0.0),
    })
}

#[cfg(test)]
pub(crate) fn graph_for_test(plan: &AudioPlan) -> String {
    mix_graph(plan)
}
