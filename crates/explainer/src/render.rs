//! Render: a timing file to an MP4 (or a PNG sequence) with a pool of browsers.
//!
//! Callers see `Timing::load` and `render`. Workers, chunking, frame ordering
//! and ffmpeg are hidden here. A frame is a pure function of (scene, index)
//! because scenes are seek-only, so any partition of the frames over any number
//! of workers produces the same pixels; the writer restores index order before
//! the frames reach ffmpeg or disk.
//!
//! Timing file (TOML, hand-written until the cue format lands):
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
//! Scenes play back to back and each seeks from t = 0. A scene's frame count
//! is `round(duration_ms * fps / 1000)`.

use crate::Exit;
use crate::stage::{Stage, StageError};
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
}

#[derive(Debug)]
pub struct RenderError {
    pub exit: Exit,
    pub message: String,
}

impl std::fmt::Display for RenderError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}

fn input_err(message: impl Into<String>) -> RenderError {
    RenderError {
        exit: Exit::Findings,
        message: message.into(),
    }
}

fn env_err(message: impl Into<String>) -> RenderError {
    RenderError {
        exit: Exit::Environment,
        message: message.into(),
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawTiming {
    schema: u32,
    size: [u32; 2],
    fps: u32,
    #[serde(default)]
    scene: Vec<RawScene>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawScene {
    dir: PathBuf,
    duration_ms: u64,
}

#[derive(Debug, PartialEq)]
pub struct SceneTiming {
    pub dir: PathBuf,
    pub frames: u32,
}

#[derive(Debug, PartialEq)]
pub struct Timing {
    pub size: (u32, u32),
    pub fps: u32,
    pub scenes: Vec<SceneTiming>,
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
        let mut scenes = Vec::new();
        for (n, s) in raw.scene.iter().enumerate() {
            let frames = (s.duration_ms as f64 * raw.fps as f64 / 1000.0).round();
            if frames < 1.0 || frames > u32::MAX as f64 {
                return Err(format!(
                    "scene {n}: duration_ms {} gives {frames} frames at {} fps",
                    s.duration_ms, raw.fps
                ));
            }
            let dir = base.join(&s.dir);
            if !dir.join("index.html").is_file() {
                return Err(format!("scene {n}: {} has no index.html", dir.display()));
            }
            scenes.push(SceneTiming {
                dir,
                frames: frames as u32,
            });
        }
        Ok(Timing {
            size: (w, h),
            fps: raw.fps,
            scenes,
        })
    }

    pub fn total_frames(&self) -> usize {
        self.scenes.iter().map(|s| s.frames as usize).sum()
    }

    /// (scene index, frame index within the scene) for every frame, in output order.
    #[cfg(test)]
    pub fn plan_frames(&self) -> Vec<(usize, u32)> {
        self.scenes
            .iter()
            .enumerate()
            .flat_map(|(s, sc)| (0..sc.frames).map(move |i| (s, i)))
            .collect()
    }
}

/// A run of consecutive frames inside one scene.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Chunk {
    /// Global index of the first frame.
    pub start: usize,
    pub scene: usize,
    /// Index of the first frame within its scene.
    pub local: u32,
    pub len: u32,
}

/// Split the timeline into chunks of at most `size` frames that never cross a scene.
pub fn chunks(timing: &Timing, size: u32) -> Vec<Chunk> {
    let size = size.max(1);
    let mut out = Vec::new();
    let mut start = 0usize;
    for (scene, sc) in timing.scenes.iter().enumerate() {
        let mut local = 0;
        while local < sc.frames {
            let len = size.min(sc.frames - local);
            out.push(Chunk {
                start: start + local as usize,
                scene,
                local,
                len,
            });
            local += len;
        }
        start += sc.frames as usize;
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
}

#[derive(Debug)]
pub struct Summary {
    pub frames: usize,
    pub workers: usize,
    pub seconds: f64,
}

type Frame = (usize, Vec<u8>);

pub(crate) fn stage_err(
    scene: usize,
    dir: &Path,
    frame: Option<u32>,
    e: StageError,
) -> RenderError {
    let exit = match e {
        StageError::Scene(_) | StageError::NotReady(_) => Exit::Findings,
        _ => Exit::Environment,
    };
    let at = match frame {
        Some(f) => format!("scene {scene} ({}) frame {f}", dir.display()),
        None => format!("scene {scene} ({})", dir.display()),
    };
    RenderError {
        exit,
        message: format!("{at}: {e}"),
    }
}

/// Pulls chunks until the queue is empty. Keeps one Stage open, for the scene
/// of the last chunk, so consecutive chunks of a scene share a browser.
async fn worker(
    browser: PathBuf,
    timing: Arc<Timing>,
    queue: Arc<Mutex<VecDeque<Chunk>>>,
    tx: mpsc::Sender<Frame>,
) -> Result<(), RenderError> {
    let mut current: Option<(usize, Stage)> = None;
    loop {
        let Some(chunk) = queue.lock().expect("queue lock").pop_front() else {
            break;
        };
        let scene = &timing.scenes[chunk.scene];
        if current.as_ref().map(|c| c.0) != Some(chunk.scene) {
            if let Some((_, old)) = current.take() {
                let _ = old.close().await;
            }
            let stage = Stage::launch(&browser, &scene.dir, timing.size)
                .await
                .map_err(|e| stage_err(chunk.scene, &scene.dir, None, e))?;
            current = Some((chunk.scene, stage));
        }
        let stage = &current.as_ref().expect("stage launched").1;
        for k in 0..chunk.len {
            let local = chunk.local + k;
            let png = stage
                .frame(local, timing.fps)
                .await
                .map_err(|e| stage_err(chunk.scene, &scene.dir, Some(local), e))?;
            if tx.send((chunk.start + k as usize, png)).await.is_err() {
                // The writer is gone; it reports why.
                return Ok(());
            }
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
            Err(e) => return Err(env_err(format!("worker task failed: {e}"))),
        }
    }
    Ok(())
}

enum Sink {
    Ffmpeg {
        child: tokio::process::Child,
        stdin: Option<tokio::process::ChildStdin>,
        stderr: tokio::task::JoinHandle<String>,
    },
    Dir(PathBuf),
}

impl Sink {
    async fn open(timing: &Timing, opts: &Options) -> Result<Sink, RenderError> {
        match &opts.output {
            Output::Frames(dir) => {
                tokio::fs::create_dir_all(dir)
                    .await
                    .map_err(|e| env_err(format!("cannot create {}: {e}", dir.display())))?;
                Ok(Sink::Dir(dir.clone()))
            }
            Output::Mp4(out) => {
                let mut child = tokio::process::Command::new(&opts.ffmpeg)
                    .args(["-v", "error", "-y", "-f", "image2pipe", "-framerate"])
                    .arg(timing.fps.to_string())
                    .args(["-c:v", "png", "-i", "-", "-c:v", "libx264"])
                    .args(["-pix_fmt", "yuv420p", "-preset", "veryfast", "-crf", "18"])
                    .args(["-fflags", "+bitexact", "-flags:v", "+bitexact"])
                    .args(["-movflags", "+faststart"])
                    .arg(out)
                    .stdin(Stdio::piped())
                    .stdout(Stdio::null())
                    .stderr(Stdio::piped())
                    .kill_on_drop(true)
                    .spawn()
                    .map_err(|e| env_err(format!("cannot run ffmpeg: {e}")))?;
                let stdin = child.stdin.take();
                let mut err_pipe = child.stderr.take().expect("stderr piped");
                let stderr = tokio::spawn(async move {
                    let mut s = String::new();
                    let _ = err_pipe.read_to_string(&mut s).await;
                    s
                });
                Ok(Sink::Ffmpeg {
                    child,
                    stdin,
                    stderr,
                })
            }
        }
    }

    async fn write(&mut self, i: usize, png: &[u8]) -> Result<(), RenderError> {
        match self {
            Sink::Dir(dir) => {
                let path = dir.join(format!("{i:06}.png"));
                tokio::fs::write(&path, png)
                    .await
                    .map_err(|e| env_err(format!("cannot write {}: {e}", path.display())))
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
        } = self
        else {
            unreachable!("only ffmpeg sinks fail this way");
        };
        drop(stdin.take());
        let status = child.wait().await;
        let log = (&mut *stderr).await.unwrap_or_default();
        env_err(format!(
            "ffmpeg failed at {context} ({}): {}",
            status.map_or_else(|e| e.to_string(), |s| s.to_string()),
            log.trim()
        ))
    }

    async fn finish(mut self) -> Result<(), RenderError> {
        if let Sink::Ffmpeg { child, stdin, .. } = &mut self {
            drop(stdin.take());
            let status = child.wait().await;
            if !status.as_ref().is_ok_and(|s| s.success()) {
                return Err(self.ffmpeg_failure("finishing the file".into()).await);
            }
        }
        Ok(())
    }
}

async fn write_frames(
    mut rx: mpsc::Receiver<Frame>,
    total: usize,
    mut sink: Sink,
) -> Result<(), RenderError> {
    let mut reorder = Reorder::new();
    while let Some((i, png)) = rx.recv().await {
        for (j, data) in reorder.push(i, png) {
            sink.write(j, &data).await?;
        }
    }
    if reorder.next != total {
        return Err(env_err(format!(
            "only {} of {total} frames were produced",
            reorder.next
        )));
    }
    sink.finish().await
}

/// Render every frame of `timing` into `opts.output`.
pub async fn render(timing: Timing, opts: &Options) -> Result<Summary, RenderError> {
    let started = Instant::now();
    let total = timing.total_frames();
    let mut order = chunks(&timing, opts.chunk_frames);
    if let Some(seed) = opts.shuffle_seed {
        shuffle(&mut order, seed);
    }
    let workers = opts.workers.clamp(1, order.len().max(1));
    let queue = Arc::new(Mutex::new(VecDeque::from(order)));
    let timing = Arc::new(timing);

    let sink = Sink::open(&timing, opts).await?;
    let (tx, rx) = mpsc::channel(workers * 4);
    let mut set = JoinSet::new();
    for _ in 0..workers {
        set.spawn(worker(
            opts.browser.clone(),
            timing.clone(),
            queue.clone(),
            tx.clone(),
        ));
    }
    drop(tx);

    let writer = write_frames(rx, total, sink);
    let supervisor = supervise(set);
    tokio::pin!(writer, supervisor);
    // A worker failure ends the render at once (dropping the writer kills
    // ffmpeg); otherwise wait for both halves.
    tokio::select! {
        biased;
        r = &mut supervisor => {
            r?;
            writer.await?;
        }
        r = &mut writer => {
            r?;
            supervisor.await?;
        }
    }
    Ok(Summary {
        frames: total,
        workers,
        seconds: started.elapsed().as_secs_f64(),
    })
}
