//! Render: a project (or a timing file) to an MP4 (or a PNG sequence) with a pool of browsers.
//!
//! Callers see `Timing::resolve` and `render`. Workers, chunking, frame ordering
//! and ffmpeg are hidden here. A frame is a pure function of (scene, index)
//! because scenes are seek-only, so any partition of the frames over any number
//! of workers produces the same pixels; the writer restores index order before
//! the frames reach ffmpeg or disk.
//!
//! `Timing::from_project` derives a `Timing` from `video.toml`, the takes and the transitions.
//! The timing file below is the low-level format underneath it, for hand-built timelines:
//!
//! ```toml
//! schema = 1
//! size = [1920, 1080]
//! fps = 30
//! [[scene]]
//! dir = "intro"          # relative to the timing file; holds index.html
//! duration_ms = 2000
//! ```
//!
//! An optional `[audio]` table adds sound (paths relative to the timing file, times absolute):
//!
//! ```toml
//! [audio]
//! target_lufs = -18            # default
//! [[audio.narration]]
//! file = "intro.wav"
//! at_ms = 0
//! [[audio.music]]
//! file = "bed.wav"
//! gain_db = -12
//! [[audio.effect]]
//! file = "tick.wav"
//! at_ms = 1500
//! ```
//!
//! Scenes play back to back and each seeks from t = 0. A scene's frame count
//! is `round(duration_ms * fps / 1000)`.
//!
//! A scene may name the transition into it (not allowed on the first scene):
//!
//! ```toml
//! [[scene]]
//! dir = "next"
//! duration_ms = 4000
//! transition = "wipe"          # or "crossfade", "flash", "whip", "zoom"
//! transition_ms = 700          # default; rounded to whole frames
//! ```
//!
//! The overlap is `round(transition_ms * fps / 1000)` frames. It is the last frames of the
//! previous scene and the first of this one, played together, so the video is that many frames
//! shorter per transition. See `transition.rs` for the composite.

use crate::atomic::{self, Staged};
use crate::cache::{CacheStats, FrameCache};
use crate::mix::{self, AudioPlan, Bed, Cue, MixError, MixReport, Narration};
use crate::profile::{Lap, PhaseTimes, Profile, SceneLabel};
use crate::project::{DEFAULT_TRANSITION_MS, Video};
use crate::stage::{Stage, StageError};
use crate::transition::{self, Kind};
use belay_core::Progress;
use belay_core::{Categorize, Category};
use serde::Deserialize;
use std::collections::{BTreeMap, VecDeque};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::{Arc, Mutex};
use std::time::Instant;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::sync::mpsc;
use tokio::task::JoinSet;

/// Frames handed to a worker at a time (the unit of scheduling).
pub const DEFAULT_CHUNK_FRAMES: u32 = 32;

const MAX_DIMENSION: u32 = 8192;
const MAX_FPS: u32 = 240;

/// The `render --json` document.
#[derive(serde::Serialize, schemars::JsonSchema)]
pub struct RenderOutput {
    pub frames: usize,
    pub workers: usize,
    pub seconds: f64,
    pub fps_effective: f64,
    pub out: std::path::PathBuf,
    /// What the audio mix measured; absent when the timing file has no `[audio]`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub audio: Option<MixReport>,
    /// The per-phase timing table; present only with `--profile`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub profile: Option<String>,
    /// Frames reused from and rendered into the frame cache; absent with `--no-cache` or when the
    /// cache could not be used.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cache: Option<CacheStats>,
}

/// A render failure: `Invalid` for timing or scene input, `Unavailable` for a missing or
/// unrunnable ffmpeg, `Storage` for outputs that cannot be written, and `Failure` for anything
/// that goes wrong while rendering.
#[derive(Debug, thiserror::Error)]
#[error("{message}")]
pub struct RenderError {
    pub category: Category,
    pub message: String,
}

impl Categorize for RenderError {
    fn category(&self) -> Category {
        self.category
    }
}

fn err(category: Category, message: impl Into<String>) -> RenderError {
    RenderError {
        category,
        message: message.into(),
    }
}

fn input_err(message: impl Into<String>) -> RenderError {
    err(Category::Invalid, message)
}

fn storage_err(message: impl Into<String>) -> RenderError {
    err(Category::Storage, message)
}

fn failure_err(message: impl Into<String>) -> RenderError {
    err(Category::Failure, message)
}

#[derive(Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RawTiming {
    schema: u32,
    size: [u32; 2],
    fps: u32,
    #[serde(default)]
    scene: Vec<RawScene>,
    audio: Option<RawAudio>,
}

#[derive(Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RawAudio {
    target_lufs: Option<f64>,
    /// Even out loudness drift inside each narration clip (default true).
    speech_leveller: Option<bool>,
    #[serde(default)]
    narration: Vec<RawClip>,
    #[serde(default)]
    music: Vec<RawBed>,
    #[serde(default)]
    effect: Vec<RawClip>,
}

#[derive(Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RawClip {
    file: PathBuf,
    at_ms: u64,
}

#[derive(Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RawBed {
    /// Audio file, relative to the timing file. It loops to the video length, fades in over
    /// 0.5 s and out over the last 1 s, and ducks under narration.
    file: PathBuf,
    /// Level in dB relative to the narration level (default 0).
    gain_db: Option<f64>,
    /// Milliseconds into the finished video at which the bed starts (default 0). A bed with
    /// no `to_ms` then runs to the end of the video.
    at_ms: Option<u64>,
    /// Where in the file the played part starts, in milliseconds (default 0). Must be inside
    /// the file; checked for WAV files only.
    from_ms: Option<u64>,
    /// Where in the file the played part ends, in milliseconds. With it the part plays once
    /// and the bed ends; it must be after from_ms. Without it the bed loops to the end of the
    /// video (from from_ms when that is set).
    to_ms: Option<u64>,
    /// Fade-in length in milliseconds (default 500).
    fade_in_ms: Option<u64>,
    /// Fade-out length in milliseconds (default 1000, only when the bed is heard for 2 s or
    /// more). A bed cut off by the end of the video fades out there. fade_in_ms plus
    /// fade_out_ms must fit in what is heard in the video.
    fade_out_ms: Option<u64>,
}

#[derive(Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RawScene {
    dir: PathBuf,
    duration_ms: u64,
    /// How this scene comes in. "crossfade" (a calm blend), "wipe" (a hard edge sweeps left to right), "flash" (dip to white, for an emphatic beat), "whip" (a fast sideways slide with motion blur, for quick pacing), or "zoom" (push into the old scene and land in the new one). Leave it out for a hard cut (there is no
    /// "cut" value). Not allowed on the first scene.
    transition: Option<String>,
    /// Length of the transition in milliseconds, rounded to whole frames (default 700). Needs
    /// `transition`.
    transition_ms: Option<u64>,
}

#[derive(Debug, PartialEq)]
pub struct SceneTiming {
    pub dir: PathBuf,
    pub frames: u32,
    /// The transition into this scene; `None` for a cut.
    pub transition: Option<Kind>,
    /// Frames shared with the end of the previous scene; 0 for a cut.
    pub overlap_frames: u32,
}

#[derive(Debug, PartialEq)]
pub struct Timing {
    pub size: (u32, u32),
    pub fps: u32,
    pub scenes: Vec<SceneTiming>,
    pub audio: Option<AudioPlan>,
    /// Scenes of a project with no take WAV yet; they play without narration. The CLI warns.
    pub missing_takes: Vec<String>,
}

/// One scene as both timing sources describe it, before frame counts are derived.
struct SceneSpec {
    dir: PathBuf,
    duration_ms: u64,
    transition: Option<String>,
    transition_ms: Option<u64>,
}

/// Frame counts, transition overlaps and the checks on them: the one place a list of scenes
/// becomes `SceneTiming`s, whichever source it came from.
fn build_scenes(fps: u32, specs: &[SceneSpec]) -> Result<Vec<SceneTiming>, String> {
    let mut scenes = Vec::new();
    for (n, s) in specs.iter().enumerate() {
        let frames = (s.duration_ms as f64 * fps as f64 / 1000.0).round();
        if frames < 1.0 || frames > u32::MAX as f64 {
            return Err(format!(
                "scene {n}: duration_ms {} gives {frames} frames at {fps} fps",
                s.duration_ms
            ));
        }
        if !s.dir.join("index.html").is_file() {
            return Err(format!("scene {n}: {} has no index.html", s.dir.display()));
        }
        let (transition, overlap_frames) = match &s.transition {
            None => {
                if s.transition_ms.is_some() {
                    return Err(format!("scene {n}: transition_ms without a transition"));
                }
                (None, 0)
            }
            Some(name) => {
                let kind = Kind::parse(name)
                    .ok_or_else(|| format!("scene {n}: {}", Kind::unknown_message(name)))?;
                if n == 0 {
                    return Err("scene 0: the first scene has nothing to transition from".into());
                }
                let ms = s.transition_ms.unwrap_or(DEFAULT_TRANSITION_MS);
                let overlap = (ms as f64 * fps as f64 / 1000.0).round();
                if overlap < 1.0 {
                    return Err(format!(
                        "scene {n}: transition_ms {ms} gives {overlap} frames at {fps} fps"
                    ));
                }
                (Some(kind), overlap as u32)
            }
        };
        scenes.push(SceneTiming {
            dir: s.dir.clone(),
            frames: frames as u32,
            transition,
            overlap_frames,
        });
    }
    // A scene holds its own incoming overlap and its outgoing one, which must not collide.
    for n in 0..scenes.len() {
        let next = scenes.get(n + 1).map_or(0, |s| s.overlap_frames);
        let need = scenes[n].overlap_frames + next;
        if need > scenes[n].frames {
            return Err(format!(
                "scene {n}: transitions in and out take {need} frames but the scene has {} (raise tail_ms, or duration on a silent scene, or shorten transition_ms)",
                scenes[n].frames
            ));
        }
    }
    Ok(scenes)
}

impl Timing {
    pub fn load(path: &Path) -> Result<Timing, RenderError> {
        let text = std::fs::read_to_string(path)
            .map_err(|e| input_err(format!("cannot read {}: {e}", path.display())))?;
        let base = path.parent().unwrap_or(Path::new("."));
        Timing::parse(&text, base).map_err(|e| input_err(format!("{}: {e}", path.display())))
    }

    /// Parse and validate; scene directories resolve against `base` and must
    /// contain an `index.html`.
    pub fn parse(text: &str, base: &Path) -> Result<Timing, String> {
        let raw: RawTiming = toml::from_str(text).map_err(|e| e.to_string())?;
        if raw.schema != 1 {
            return Err(format!("unsupported schema {} (expected 1)", raw.schema));
        }
        let [w, h] = raw.size;
        if !(1..=MAX_DIMENSION).contains(&w) || !(1..=MAX_DIMENSION).contains(&h) {
            return Err(format!(
                "size must be 1..={MAX_DIMENSION} per side, got {w}x{h}"
            ));
        }
        if !(1..=MAX_FPS).contains(&raw.fps) {
            return Err(format!("fps must be 1..={MAX_FPS}, got {}", raw.fps));
        }
        if raw.scene.is_empty() {
            return Err("at least one [[scene]] is required".into());
        }
        let specs: Vec<SceneSpec> = raw
            .scene
            .iter()
            .map(|s| SceneSpec {
                dir: base.join(&s.dir),
                duration_ms: s.duration_ms,
                transition: s.transition.clone(),
                transition_ms: s.transition_ms,
            })
            .collect();
        let scenes = build_scenes(raw.fps, &specs)?;
        let audio = match raw.audio {
            None => None,
            Some(a) => {
                let frames = total_frames(&scenes) as u64;
                let total_ms = (frames as f64 * 1000.0 / raw.fps as f64).round() as u64;
                let at = |p: &PathBuf| mix::existing(base.join(p)).map_err(|e| e.to_string());
                let mut plan = AudioPlan {
                    total_ms,
                    narration: Vec::new(),
                    music: Vec::new(),
                    effects: Vec::new(),
                    target_lufs: a.target_lufs.unwrap_or(mix::DEFAULT_TARGET_LUFS),
                    level_speech: a.speech_leveller.unwrap_or(true),
                };
                for c in &a.narration {
                    plan.narration.push(Narration {
                        path: at(&c.file)?,
                        start_ms: c.at_ms,
                    });
                }
                for m in &a.music {
                    let bed = Bed {
                        path: at(&m.file)?,
                        gain_db: m.gain_db.unwrap_or(0.0),
                        start_ms: m.at_ms.unwrap_or(0),
                        from_ms: m.from_ms.unwrap_or(0),
                        to_ms: m.to_ms,
                        fade_in_ms: m.fade_in_ms,
                        fade_out_ms: m.fade_out_ms,
                    };
                    bed.validate(total_ms).map_err(|e| e.to_string())?;
                    plan.music.push(bed);
                }
                for e in &a.effect {
                    plan.effects.push(Cue {
                        path: at(&e.file)?,
                        at_ms: e.at_ms,
                    });
                }
                Some(plan)
            }
        };
        Ok(Timing {
            size: (w, h),
            fps: raw.fps,
            scenes,
            audio,
            missing_takes: Vec::new(),
        })
    }

    /// Derive the timing of a project (`video.toml`, `scenes/<id>/index.html`, `takes/`): scene
    /// lengths come from `mix::scene_durations`, narration starts where its scene starts (less the
    /// overlap of every transition before it), and effects sit at their cue times. The result is
    /// the same `Timing` a hand-written timing file produces, so everything after this is shared.
    pub fn from_project(dir: &Path) -> Result<Timing, RenderError> {
        let video = Video::load(dir).map_err(|e| input_err(e.to_string()))?;
        if video.scenes.is_empty() {
            return Err(input_err(format!(
                "{}: at least one [[scene]] is required",
                dir.join("video.toml").display()
            )));
        }
        let durations = mix::scene_durations(dir, &video).map_err(|e| input_err(e.to_string()))?;
        let specs: Vec<SceneSpec> = video
            .scenes
            .iter()
            .zip(&durations.ms)
            .map(|(s, &ms)| SceneSpec {
                dir: dir.join("scenes").join(&s.id),
                duration_ms: ms,
                transition: s.transition.clone(),
                transition_ms: s.transition_ms,
            })
            .collect();
        let toml = dir.join("video.toml");
        let scenes = build_scenes(video.fps, &specs)
            .map_err(|e| input_err(format!("{}: {e}", toml.display())))?;
        let audio = mix::AudioPlan::from_video_allowing_missing_takes(
            dir,
            &video,
            &durations.ms,
            video.loudness_lufs,
        )
        .map_err(|e| input_err(e.to_string()))?;
        Ok(Timing {
            size: (video.size[0], video.size[1]),
            fps: video.fps,
            scenes,
            // A plan with no clips has nothing to mix; the MP4 is silent (and the warning says why).
            audio: (!audio.narration.is_empty()
                || !audio.music.is_empty()
                || !audio.effects.is_empty())
            .then_some(audio),
            missing_takes: durations.missing_takes,
        })
    }

    /// Load what `esker render` and `verify` are pointed at: a project directory, a
    /// `video.toml`, or a hand-written timing file (any other `.toml`).
    pub fn resolve(path: &Path) -> Result<Timing, RenderError> {
        if path.is_dir() {
            Timing::from_project(path)
        } else if path.file_name().is_some_and(|n| n == "video.toml") {
            Timing::from_project(
                path.parent()
                    .filter(|p| !p.as_os_str().is_empty())
                    .unwrap_or(Path::new(".")),
            )
        } else {
            Timing::load(path)
        }
    }

    /// A warning when the file has no `[audio]` table yet some scene has a take
    /// (`<project>/takes/<id>.wav`, with scene dirs laid out as
    /// `<project>/scenes/<id>`), which would make the MP4 silent by accident.
    pub fn silent_audio_warning(&self) -> Option<String> {
        if self.audio.is_some() {
            return None;
        }
        let ids: Vec<String> = self
            .scenes
            .iter()
            .filter_map(|s| {
                let id = s.dir.file_name()?.to_str()?;
                let project = s.dir.parent()?.parent()?;
                crate::project::take_audio_path(project, id)
                    .is_file()
                    .then(|| id.to_string())
            })
            .collect();
        if ids.is_empty() {
            return None;
        }
        Some(format!(
            "timing file has no [audio] table but takes exist for scene(s) {}: the MP4 will be silent; add [[audio.narration]] (see `esker docs timing-file`)",
            ids.join(", ")
        ))
    }

    pub fn total_frames(&self) -> usize {
        total_frames(&self.scenes)
    }

    /// (scene index, frame index within the scene) for every output frame, in order. A frame
    /// inside a transition is listed under the incoming scene.
    #[cfg(test)]
    pub fn plan_frames(&self) -> Vec<(usize, u32)> {
        let mut out = Vec::new();
        for s in 0..self.scenes.len() {
            out.extend((0..scene_output_frames(&self.scenes, s)).map(|i| (s, i)));
        }
        out
    }
}

/// Frames of scene `s` that appear in the output: all of them except the tail that the next
/// scene's transition overlaps (those are shown inside that transition's composite).
fn scene_output_frames(scenes: &[SceneTiming], s: usize) -> u32 {
    scenes[s].frames - scenes.get(s + 1).map_or(0, |n| n.overlap_frames)
}

fn total_frames(scenes: &[SceneTiming]) -> usize {
    (0..scenes.len())
        .map(|s| scene_output_frames(scenes, s) as usize)
        .sum()
}

/// A run of consecutive output frames inside one scene. Frames with `local` below the scene's
/// `overlap_frames` are transition composites (the outgoing scene is the previous one); chunks
/// never straddle that boundary, so a chunk is wholly transition or wholly plain.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Chunk {
    /// Global index of the first frame.
    pub start: usize,
    pub scene: usize,
    /// Index of the first frame within its scene.
    pub local: u32,
    pub len: u32,
}

/// Split the timeline into chunks of at most `size` frames that never cross a scene or the
/// edge of a transition.
pub fn chunks(timing: &Timing, size: u32) -> Vec<Chunk> {
    let size = size.max(1);
    let mut out = Vec::new();
    let mut start = 0usize;
    for (scene, sc) in timing.scenes.iter().enumerate() {
        let shown = scene_output_frames(&timing.scenes, scene);
        let mut local = 0;
        while local < shown {
            let limit = if local < sc.overlap_frames {
                sc.overlap_frames
            } else {
                shown
            };
            let len = size.min(limit - local);
            out.push(Chunk {
                start: start + local as usize,
                scene,
                local,
                len,
            });
            local += len;
        }
        start += shown as usize;
    }
    out
}

/// Deterministic Fisher-Yates (splitmix64) so a seed names one hand-out order.
/// Only the order chunks are handed to workers changes; the output must not.
pub(crate) fn shuffle<T>(items: &mut [T], seed: u64) {
    let mut state = seed;
    let mut next = move || {
        state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = state;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    };
    for i in (1..items.len()).rev() {
        items.swap(i, (next() % (i as u64 + 1)) as usize);
    }
}

/// Holds frames that arrived early and releases them in index order.
pub(crate) struct Reorder {
    pub(crate) next: usize,
    pending: BTreeMap<usize, Vec<u8>>,
}

impl Reorder {
    pub(crate) fn new() -> Self {
        Reorder {
            next: 0,
            pending: BTreeMap::new(),
        }
    }

    /// Accept frame `i`; returns the frames now writable, in order.
    pub(crate) fn push(&mut self, i: usize, data: Vec<u8>) -> Vec<(usize, Vec<u8>)> {
        self.pending.insert(i, data);
        let mut ready = Vec::new();
        while let Some(d) = self.pending.remove(&self.next) {
            ready.push((self.next, d));
            self.next += 1;
        }
        ready
    }
}

#[derive(Debug, Clone)]
pub enum Output {
    Mp4(PathBuf),
    /// `000000.png`, `000001.png`, ... in this directory.
    Frames(PathBuf),
}

impl Output {
    pub fn path(&self) -> &Path {
        match self {
            Output::Mp4(p) | Output::Frames(p) => p,
        }
    }
}

pub struct Options {
    pub browser: PathBuf,
    pub ffmpeg: PathBuf,
    pub workers: usize,
    pub output: Output,
    pub shuffle_seed: Option<u64>,
    pub chunk_frames: u32,
    /// An SRT file burned into the MP4 with ffmpeg's `subtitles` filter.
    pub captions: Option<PathBuf>,
    /// Collect per-phase timing into `Summary::profile`. Off by default; frames are unchanged.
    pub profile: bool,
    /// The frame cache directory; `None` renders every frame fresh and writes nothing.
    pub cache: Option<PathBuf>,
}

#[derive(Debug)]
pub struct Summary {
    pub frames: usize,
    pub workers: usize,
    pub seconds: f64,
    pub audio: Option<MixReport>,
    /// The per-phase table, when `Options::profile` was set.
    pub profile: Option<String>,
    /// Cache hits and misses; `None` when the cache was off.
    pub cache: Option<CacheStats>,
}

type Frame = (usize, Vec<u8>);

pub(crate) fn stage_err(
    scene: usize,
    dir: &Path,
    frame: Option<u32>,
    e: StageError,
) -> RenderError {
    let category = e.category();
    let at = match frame {
        Some(f) => format!("scene {scene} ({}) frame {f}", dir.display()),
        None => format!("scene {scene} ({})", dir.display()),
    };
    err(category, format!("{at}: {e}"))
}

/// Pulls chunks until the queue is empty. Keeps one Stage open, for the scene
/// of the last chunk, so consecutive chunks of a scene share a browser.
async fn worker(
    browser: PathBuf,
    timing: Arc<Timing>,
    queue: Arc<Mutex<VecDeque<Chunk>>>,
    tx: mpsc::Sender<Frame>,
    profile: Option<Arc<Profile>>,
    cache: Option<Arc<FrameCache>>,
) -> Result<(), RenderError> {
    let on = profile.is_some();
    let mut current: Option<(usize, Stage)> = None;
    loop {
        let Some(chunk) = queue.lock().expect("queue lock").pop_front() else {
            break;
        };
        let scene = &timing.scenes[chunk.scene];
        let mut times = PhaseTimes::default();
        // Browsers start on the first frame the cache cannot answer, so a chunk of hits never
        // launches one.
        let mut outgoing: Option<(Kind, usize, Stage)> = None;
        for k in 0..chunk.len {
            let local = chunk.local + k;
            let index = chunk.start + k as usize;
            if let Some(png) = cache
                .as_ref()
                .and_then(|c| c.get(&timing, chunk.scene, local))
            {
                let mut lap = Lap::start(on);
                if tx.send((index, png)).await.is_err() {
                    return Ok(());
                }
                times.send_wait += lap.lap();
                continue;
            }
            if current.as_ref().map(|c| c.0) != Some(chunk.scene) {
                if let Some((_, old)) = current.take() {
                    let _ = old.close().await;
                }
                let mut lap = Lap::start(on);
                let stage = Stage::launch(&browser, &scene.dir, timing.size)
                    .await
                    .map_err(|e| stage_err(chunk.scene, &scene.dir, None, e))?;
                times.load += lap.lap();
                current = Some((chunk.scene, stage));
            }
            let stage = &current.as_ref().expect("stage launched").1;
            // A transition frame also needs the outgoing scene, which is not the one kept open.
            if let (Some(kind), true, None) =
                (scene.transition, local < scene.overlap_frames, &outgoing)
            {
                let prev = chunk.scene - 1;
                let dir = &timing.scenes[prev].dir;
                let mut lap = Lap::start(on);
                let stage = Stage::launch(&browser, dir, timing.size)
                    .await
                    .map_err(|e| stage_err(prev, dir, None, e))?;
                times.load += lap.lap();
                outgoing = Some((kind, prev, stage));
            }
            let mut png = stage
                .frame_timed(local, timing.fps, profile.is_some().then_some(&mut times))
                .await
                .map_err(|e| stage_err(chunk.scene, &scene.dir, Some(local), e))?;
            if let (Some((kind, prev, other)), true) = (&outgoing, local < scene.overlap_frames) {
                let prev_scene = &timing.scenes[*prev];
                let at = prev_scene.frames - scene.overlap_frames + local;
                let under = other
                    .frame_timed(at, timing.fps, profile.is_some().then_some(&mut times))
                    .await
                    .map_err(|e| stage_err(*prev, &prev_scene.dir, Some(at), e))?;
                let mut lap = Lap::start(on);
                png = transition::composite(*kind, &under, &png, local, scene.overlap_frames)
                    .map_err(|e| {
                        failure_err(format!(
                            "scene {} frame {local}: transition composite failed: {e}",
                            chunk.scene
                        ))
                    })?;
                times.composite += lap.lap();
            }
            if let Some(c) = &cache {
                c.put(&timing, chunk.scene, local, &png);
            }
            let mut lap = Lap::start(on);
            if tx.send((index, png)).await.is_err() {
                // The writer is gone; it reports why.
                return Ok(());
            }
            times.send_wait += lap.lap();
            times.frames += 1;
        }
        if let Some(p) = &profile {
            p.add(chunk.scene, &times);
        }
        if let Some((_, _, other)) = outgoing {
            let _ = other.close().await;
        }
    }
    if let Some((_, stage)) = current {
        let _ = stage.close().await;
    }
    Ok(())
}

/// Resolves when every worker finished, or at the first failure (dropping the
/// set aborts the remaining workers and their browsers).
async fn supervise(mut workers: JoinSet<Result<(), RenderError>>) -> Result<(), RenderError> {
    while let Some(joined) = workers.join_next().await {
        match joined {
            Ok(Ok(())) => {}
            Ok(Err(e)) => return Err(e),
            Err(e) => return Err(failure_err(format!("worker task failed: {e}"))),
        }
    }
    Ok(())
}

/// A path as an ffmpeg filter option value: `\`, `:` and `'` are escaped.
pub fn filter_path(p: &Path) -> String {
    let mut s = String::new();
    for c in p.to_string_lossy().chars() {
        if matches!(c, '\\' | ':' | '\'') {
            s.push('\\');
        }
        s.push(c);
    }
    s
}

enum Sink {
    Ffmpeg {
        child: Box<tokio::process::Child>,
        stdin: Option<tokio::process::ChildStdin>,
        stderr: tokio::task::JoinHandle<String>,
        /// What ffmpeg writes. Declared after `child`, so ffmpeg is killed before an
        /// unfinished file is removed.
        staged: Staged,
        /// Where the picture-only encode goes when the audio is added afterwards.
        video_only: Option<PathBuf>,
    },
    Dir(PathBuf),
}

impl Sink {
    async fn open(
        timing: &Timing,
        opts: &Options,
        video_only: Option<&Path>,
    ) -> Result<Sink, RenderError> {
        match &opts.output {
            Output::Frames(dir) => {
                tokio::fs::create_dir_all(dir)
                    .await
                    .map_err(|e| storage_err(format!("cannot create {}: {e}", dir.display())))?;
                Ok(Sink::Dir(dir.clone()))
            }
            Output::Mp4(out) => {
                // Create the output directory now, before any frame renders, as
                // --frames and `still` do.
                if let Some(parent) = out.parent().filter(|p| !p.as_os_str().is_empty()) {
                    tokio::fs::create_dir_all(parent).await.map_err(|e| {
                        storage_err(format!("cannot create {}: {e}", parent.display()))
                    })?;
                }
                let staged = Staged::new(out)
                    .map_err(|e| storage_err(format!("cannot write {}: {e}", out.display())))?;
                let mut cmd = tokio::process::Command::new(&opts.ffmpeg);
                cmd.args(["-v", "error", "-y", "-f", "image2pipe", "-framerate"])
                    .arg(timing.fps.to_string())
                    .args(["-c:v", "png", "-i", "-"]);
                if let Some(srt) = &opts.captions {
                    cmd.arg("-vf")
                        .arg(format!("subtitles={}", filter_path(srt)));
                }
                cmd.args(["-c:v", "libx264"])
                    .args(["-pix_fmt", "yuv420p", "-preset", "veryfast", "-crf", "18"])
                    .args(["-fflags", "+bitexact", "-flags:v", "+bitexact"]);
                // With audio, this pass writes the picture alone and `Sink::finish` adds the
                // mix once it exists, so the encode need not wait for it.
                let target = video_only.unwrap_or(staged.path());
                if video_only.is_some() {
                    cmd.arg("-an");
                } else {
                    cmd.args(["-movflags", "+faststart"]);
                }
                let mut child = cmd
                    .arg(target)
                    .stdin(Stdio::piped())
                    .stdout(Stdio::null())
                    .stderr(Stdio::piped())
                    .kill_on_drop(true)
                    .spawn()
                    .map_err(|e| err(Category::Unavailable, format!("cannot run ffmpeg: {e}")))?;
                let stdin = child.stdin.take();
                let mut err_pipe = child.stderr.take().expect("stderr piped");
                let stderr = tokio::spawn(async move {
                    let mut s = String::new();
                    let _ = err_pipe.read_to_string(&mut s).await;
                    s
                });
                Ok(Sink::Ffmpeg {
                    child: Box::new(child),
                    stdin,
                    stderr,
                    staged,
                    video_only: video_only.map(Path::to_path_buf),
                })
            }
        }
    }

    async fn write(&mut self, i: usize, png: &[u8]) -> Result<(), RenderError> {
        match self {
            Sink::Dir(dir) => {
                let path = dir.join(format!("{i:06}.png"));
                let (dest, data) = (path.clone(), png.to_vec());
                tokio::task::spawn_blocking(move || atomic::write(&dest, &data))
                    .await
                    .map_err(std::io::Error::other)
                    .flatten()
                    .map_err(|e| storage_err(format!("cannot write {}: {e}", path.display())))
            }
            Sink::Ffmpeg { stdin, .. } => {
                let ok = match stdin {
                    Some(s) => s.write_all(png).await.is_ok(),
                    None => false,
                };
                if ok {
                    Ok(())
                } else {
                    Err(self.ffmpeg_failure(format!("frame {i}")).await)
                }
            }
        }
    }

    async fn ffmpeg_failure(&mut self, context: String) -> RenderError {
        let Sink::Ffmpeg {
            child,
            stdin,
            stderr,
            ..
        } = self
        else {
            unreachable!("only ffmpeg sinks fail this way");
        };
        drop(stdin.take());
        let status = child.wait().await;
        let log = (&mut *stderr).await.unwrap_or_default();
        failure_err(format!(
            "ffmpeg failed at {context} ({}): {}",
            status.map_or_else(|e| e.to_string(), |s| s.to_string()),
            log.trim()
        ))
    }

    /// Publishes the MP4 once ffmpeg has succeeded; on any other path the sink is dropped and
    /// an earlier file at the destination stays as it was.
    async fn finish(
        mut self,
        output: &Output,
        ffmpeg: &Path,
        wav: Option<&Path>,
    ) -> Result<(), RenderError> {
        if let Sink::Ffmpeg { child, stdin, .. } = &mut self {
            drop(stdin.take());
            let status = child.wait().await;
            if !status.as_ref().is_ok_and(|s| s.success()) {
                return Err(self.ffmpeg_failure("finishing the file".into()).await);
            }
        }
        if let (
            Sink::Ffmpeg {
                staged,
                video_only: Some(video),
                ..
            },
            Some(wav),
        ) = (&self, wav)
        {
            // The picture is copied as encoded; the mix is exactly as long as the video, so
            // -shortest only guards rounding.
            let out = tokio::process::Command::new(ffmpeg)
                .args(["-v", "error", "-y", "-i"])
                .arg(video)
                .arg("-i")
                .arg(wav)
                .args(["-map", "0:v", "-map", "1:a", "-c:v", "copy", "-c:a", "aac"])
                .args([
                    "-b:a",
                    "192k",
                    "-flags:a",
                    "+bitexact",
                    "-fflags",
                    "+bitexact",
                ])
                .args(["-shortest", "-movflags", "+faststart"])
                .arg(staged.path())
                .stdin(Stdio::null())
                .output()
                .await
                .map_err(|e| err(Category::Unavailable, format!("cannot run ffmpeg: {e}")))?;
            if !out.status.success() {
                return Err(failure_err(format!(
                    "ffmpeg failed adding the audio ({}): {}",
                    out.status,
                    String::from_utf8_lossy(&out.stderr).trim()
                )));
            }
        }
        if let Sink::Ffmpeg { staged, .. } = self {
            staged.commit().map_err(|e| {
                storage_err(format!("cannot write {}: {e}", output.path().display()))
            })?;
        }
        Ok(())
    }
}

/// The audio mix running on a blocking thread, and the wav it writes.
struct PendingMix {
    wav: PathBuf,
    task: tokio::task::JoinHandle<Result<MixReport, RenderError>>,
}

async fn write_frames(
    mut rx: mpsc::Receiver<Frame>,
    total: usize,
    mut sink: Sink,
    mut mix: Option<PendingMix>,
    opts: &Options,
    progress: &dyn Progress,
    profile: Option<(&Profile, &[usize])>,
) -> Result<Option<MixReport>, RenderError> {
    let mut reorder = Reorder::new();
    let mut report = None;
    progress.report(0, Some(total as u64), "frames");
    loop {
        let (i, png) = tokio::select! {
            biased;
            r = async { (&mut mix.as_mut().expect("guarded").task).await }, if report.is_none() && mix.is_some() => {
                report = Some(r.map_err(|e| failure_err(format!("audio mix task failed: {e}")))??);
                continue;
            }
            f = rx.recv() => match f {
                Some(f) => f,
                None => break,
            },
        };
        for (j, data) in reorder.push(i, png) {
            let mut lap = Lap::start(profile.is_some());
            sink.write(j, &data).await?;
            if let Some((p, scene_of)) = profile {
                p.add(
                    scene_of[j],
                    &PhaseTimes {
                        write: lap.lap(),
                        ..PhaseTimes::default()
                    },
                );
            }
            progress.report(j as u64 + 1, Some(total as u64), "frames");
        }
    }
    if reorder.next != total {
        return Err(failure_err(format!(
            "only {} of {total} frames were produced",
            reorder.next
        )));
    }
    if let (Some(m), None) = (&mut mix, &report) {
        let r = (&mut m.task).await;
        report = Some(r.map_err(|e| failure_err(format!("audio mix task failed: {e}")))??);
    }
    let mut lap = Lap::start(profile.is_some());
    let wav = mix.as_ref().map(|m| m.wav.as_path());
    let done = sink.finish(&opts.output, &opts.ffmpeg, wav).await;
    if let Some((p, _)) = profile {
        p.add_finish(lap.lap());
    }
    done?;
    Ok(report)
}

/// The MP4 sink encodes libx264 with yuv420p, which halves chroma and so needs even
/// dimensions. Reject odd ones up front instead of after the browsers have rendered.
pub(crate) fn check_output_size(timing: &Timing, output: &Output) -> Result<(), RenderError> {
    let (w, h) = timing.size;
    if matches!(output, Output::Mp4(_)) && (w % 2 != 0 || h % 2 != 0) {
        return Err(input_err(format!(
            "size [{w}, {h}] is not valid for mp4 output: width and height must both be even (yuv420p); use even values or --frames"
        )));
    }
    Ok(())
}

/// Render every frame of `timing` into `opts.output`.
pub async fn render(
    timing: Timing,
    opts: &Options,
    progress: &dyn Progress,
) -> Result<Summary, RenderError> {
    check_output_size(&timing, &opts.output)?;
    let started = Instant::now();
    let total = timing.total_frames();
    let mut order = chunks(&timing, opts.chunk_frames);
    if let Some(seed) = opts.shuffle_seed {
        shuffle(&mut order, seed);
    }
    let workers = opts.workers.clamp(1, order.len().max(1));
    let queue = Arc::new(Mutex::new(VecDeque::from(order)));
    // Without a browser version the key cannot name the renderer, so the cache stays off; the
    // summary then reports no cache stats.
    let cache = opts.cache.as_ref().and_then(|root| {
        let version = crate::doctor::browser_version(&opts.browser).ok()?;
        Some(Arc::new(FrameCache::new(root.clone(), &timing, &version)))
    });
    let timing = Arc::new(timing);
    let profile = opts
        .profile
        .then(|| Arc::new(Profile::new(timing.scenes.len())));
    // The scene each output frame is shown under, so the writer's time lands on a scene.
    let scene_of: Vec<usize> = (0..timing.scenes.len())
        .flat_map(|s| std::iter::repeat_n(s, scene_output_frames(&timing.scenes, s) as usize))
        .collect();

    // The mix runs while the browsers render and the video encodes; the writer adds it to the
    // file at the end. Its failure ends the render and its workers as a worker failure does,
    // and nothing is published before then.
    let mix_dir = match (&timing.audio, &opts.output) {
        (Some(_), Output::Mp4(_)) => Some(
            tempfile::tempdir()
                .map_err(|e| storage_err(format!("cannot create a temp dir: {e}")))?,
        ),
        _ => None,
    };
    let mix = mix_dir.as_ref().map(|dir| {
        let wav = dir.path().join("mix.wav");
        let (timing, profile, ffmpeg, wav_out) = (
            timing.clone(),
            profile.clone(),
            opts.ffmpeg.clone(),
            wav.clone(),
        );
        let task = tokio::task::spawn_blocking(move || {
            let mut lap = Lap::start(profile.is_some());
            let plan = timing.audio.as_ref().expect("checked above");
            let report = mix::mix(plan, &ffmpeg, &wav_out).map_err(|e| match e {
                MixError::Input(m) => input_err(m),
                MixError::Environment(m) => err(Category::Unavailable, m),
            })?;
            if let Some(p) = &profile {
                p.add_audio(lap.lap());
            }
            Ok(report)
        });
        PendingMix { wav, task }
    });
    let video_only = mix_dir.as_ref().map(|dir| dir.path().join("video.mp4"));
    let sink = Sink::open(&timing, opts, video_only.as_deref()).await?;
    let (tx, rx) = mpsc::channel(workers * 4);
    let mut set = JoinSet::new();
    for _ in 0..workers {
        set.spawn(worker(
            opts.browser.clone(),
            timing.clone(),
            queue.clone(),
            tx.clone(),
            profile.clone(),
            cache.clone(),
        ));
    }
    drop(tx);

    let writer = write_frames(
        rx,
        total,
        sink,
        mix,
        opts,
        progress,
        profile.as_deref().map(|p| (p, scene_of.as_slice())),
    );
    let supervisor = supervise(set);
    tokio::pin!(writer, supervisor);
    // A worker failure ends the render at once (dropping the writer kills
    // ffmpeg); otherwise wait for both halves.
    let audio = tokio::select! {
        biased;
        r = &mut supervisor => {
            r?;
            writer.await?
        }
        r = &mut writer => {
            let audio = r?;
            supervisor.await?;
            audio
        }
    };
    let wall = started.elapsed();
    let labels: Vec<SceneLabel> = timing
        .scenes
        .iter()
        .map(|s| SceneLabel {
            name: s
                .dir
                .file_name()
                .map_or_else(String::new, |n| n.to_string_lossy().into_owned()),
            transition: s.overlap_frames > 0,
        })
        .collect();
    let cache_stats = cache.as_ref().map(|c| {
        c.finish();
        c.stats()
    });
    let mut table = profile.as_deref().map(|p| p.report(&labels, workers, wall));
    if let (Some(t), Some(c)) = (&mut table, cache_stats) {
        t.push_str(&format!(
            "cache: {} of {} frames reused\n",
            c.hits,
            c.hits + c.misses
        ));
    }
    Ok(Summary {
        frames: total,
        workers,
        seconds: wall.as_secs_f64(),
        audio,
        profile: table,
        cache: cache_stats,
    })
}
