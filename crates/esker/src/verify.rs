//! Verify: render a sample of frames twice, in different circumstances, and
//! report every frame whose pixels differ.
//!
//! Callers see `verify`, `Options`, `Report` and `Difference`. Sampling,
//! ordering, the wall-clock gap and hashing are hidden here.
//!
//! The contract a scene must meet is "a frame is a pure function of (scene,
//! index)". `check` enforces it statically, but a read it cannot see (for
//! example `globalThis["Date"]["now"]()`) still breaks it. Verify catches that
//! by dynamic comparison. Per scene it renders the sampled frames
//!
//! - once as a reference: a fresh browser, frames in ascending order, no pause;
//! - once perturbed: a second fresh browser started after a pause, the frames
//!   visited in a shuffled order that is guaranteed to differ from ascending,
//!   with a pause between frames.
//!
//! The pauses make the wall clock move between the two renderings, the second
//! browser has different process-start state, and the shuffled order exposes
//! state carried from one seek to the next. Any of these changes pixels in a
//! scene that is not seek-pure. A scene with a single sampled frame is still
//! covered, because the two renderings run at different wall-clock times.
//!
//! Frames are compared by hash first. Chromium does not rasterize a transform-animated element
//! the same way after different seek histories: the anti-aliased edge of a scaling bar or a
//! rising line moves by a fraction of a pixel, which flips a few hundred edge pixels, some of them
//! by nearly the full range (measured: up to 214 of 255 on a channel, and up to 0.12% of a 720p
//! frame, on the built-in `layers` sample on macOS; on Linux CI a frame of the `pipeline` sample
//! went past 0.1%). Frames whose hashes differ are therefore decoded and compared per pixel, and
//! count as differing only if more than `MAX_CHANGED` of the pixels differ by more than `NOISE`.
//! Impurity a scene can cause (a clock, a random value, state carried between seeks) moves fills
//! and whole lines of text, which changes far more of the frame than that (a bar that drifts with
//! a hidden clock changes 2% to 6%). A change smaller than the budget, such as one small glyph, is
//! not caught.
//!
//! Scenes are verified several at a time, each with its own pair of browsers.
//!
//! Input is a timing file, the same as `render`. The plan has verify take a
//! project directory; that waits on page assembly (nothing builds a scene's
//! index.html from `scenes/<id>/scene.ts` yet).

use crate::render::{RenderError, Timing, shuffle, stage_err};
use crate::stage::Stage;
use belay_core::Progress;
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::Semaphore;
use tokio::task::JoinSet;

/// Frames sampled per scene unless every frame is requested.
const SAMPLES_PER_SCENE: u32 = 8;
/// Real time that passes between frames of the perturbed rendering.
const GAP: Duration = Duration::from_millis(20);
/// Scenes verified at the same time, matching `render`'s default worker count.
const WORKERS: usize = 6;
/// Fixed so a failure reproduces.
const SHUFFLE_SEED: u64 = 0x005E_ED0F_7E57;

pub struct Options {
    pub browser: PathBuf,
    /// Compare every frame instead of a sample.
    pub all: bool,
}

#[derive(Debug, PartialEq)]
pub struct Difference {
    pub scene: usize,
    pub dir: PathBuf,
    pub frame: u32,
    pub ms: f64,
}

#[derive(Debug)]
pub struct Report {
    /// Frames compared, over all scenes.
    pub sampled: usize,
    pub differing: Vec<Difference>,
}

/// Frame indices to compare: `min(frames, 8)` spread evenly, first and last
/// included, ascending and unique; every frame when `all`.
pub(crate) fn sample_indices(frames: u32, all: bool) -> Vec<u32> {
    if all || frames <= SAMPLES_PER_SCENE {
        return (0..frames).collect();
    }
    let last = (frames - 1) as u64;
    let steps = (SAMPLES_PER_SCENE - 1) as u64;
    let mut out: Vec<u32> = (0..SAMPLES_PER_SCENE as u64)
        .map(|k| (k * last / steps) as u32)
        .collect();
    out.dedup();
    out
}

/// A permutation of ascending `indices` that is never ascending itself when
/// there are two or more.
pub(crate) fn perturbed_order(indices: &[u32]) -> Vec<u32> {
    let mut order = indices.to_vec();
    shuffle(&mut order, SHUFFLE_SEED);
    if order.len() > 1 && order == indices {
        order.reverse();
    }
    order
}

/// A channel that differs by no more than this (of 255) is not a changed pixel.
const NOISE: u8 = 16;
/// The share of a frame's pixels that may change before the frame counts as differing. About four
/// times the most rasterization noise measured, and a quarter of the least impurity measured.
const MAX_CHANGED: f64 = 0.005;

/// Whether two PNGs show different pictures: not byte-equal, and more than `MAX_CHANGED` of the
/// pixels have a channel off by more than `NOISE`. Anything that cannot be decoded as 8-bit pixels of equal size and layout
/// counts as different.
pub(crate) fn frames_differ(a: &[u8], b: &[u8]) -> bool {
    if Sha256::digest(a) == Sha256::digest(b) {
        return false;
    }
    fn decode(png: &[u8]) -> Option<(png::OutputInfo, Vec<u8>)> {
        let mut decoder = png::Decoder::new(std::io::Cursor::new(png));
        decoder.set_transformations(png::Transformations::EXPAND);
        let mut reader = decoder.read_info().ok()?;
        let mut buf = vec![0; reader.output_buffer_size()?];
        let info = reader.next_frame(&mut buf).ok()?;
        buf.truncate(info.buffer_size());
        (info.bit_depth == png::BitDepth::Eight).then_some((info, buf))
    }
    let (Some((ia, pa)), Some((ib, pb))) = (decode(a), decode(b)) else {
        return true;
    };
    if ia.width != ib.width || ia.height != ib.height || ia.color_type != ib.color_type {
        return true;
    }
    let channels = ia.color_type.samples();
    let changed = pa
        .chunks_exact(channels)
        .zip(pb.chunks_exact(channels))
        .filter(|(x, y)| x.iter().zip(*y).any(|(p, q)| p.abs_diff(*q) > NOISE))
        .count();
    changed as f64 > MAX_CHANGED * (ia.width as f64 * ia.height as f64)
}

/// PNGs of `order`'s frames, in that order. `gap` pauses between frames.
async fn render_frames(
    browser: &Path,
    timing: &Timing,
    scene: usize,
    order: &[u32],
    gap: Option<Duration>,
) -> Result<Vec<Vec<u8>>, RenderError> {
    let sc = &timing.scenes[scene];
    let stage = Stage::launch(browser, &sc.dir, timing.size)
        .await
        .map_err(|e| stage_err(scene, &sc.dir, None, e))?;
    let mut out = Vec::with_capacity(order.len());
    for (k, &i) in order.iter().enumerate() {
        if let (Some(g), true) = (gap, k > 0) {
            tokio::time::sleep(g).await;
        }
        match stage.frame(i, timing.fps).await {
            Ok(png) => out.push(png),
            Err(e) => {
                let _ = stage.close().await;
                return Err(stage_err(scene, &sc.dir, Some(i), e));
            }
        }
    }
    let _ = stage.close().await;
    Ok(out)
}

/// One scene's verdict: the frames sampled and those that differ.
async fn verify_scene(
    browser: &Path,
    timing: &Timing,
    scene: usize,
    all: bool,
) -> Result<(usize, Vec<Difference>), RenderError> {
    let sc = &timing.scenes[scene];
    let indices = sample_indices(sc.frames, all);
    let reference = render_frames(browser, timing, scene, &indices, None).await?;

    tokio::time::sleep(GAP).await;
    let order = perturbed_order(&indices);
    let perturbed = render_frames(browser, timing, scene, &order, Some(GAP)).await?;

    let mut differing = Vec::new();
    for (pos, &frame) in indices.iter().enumerate() {
        let k = order.iter().position(|&o| o == frame).expect("permutation");
        if frames_differ(&reference[pos], &perturbed[k]) {
            differing.push(Difference {
                scene,
                dir: sc.dir.clone(),
                frame,
                ms: frame as f64 * 1000.0 / timing.fps as f64,
            });
        }
    }
    Ok((indices.len(), differing))
}

/// Compare the reference and the perturbed rendering of every scene's sample.
/// Scenes are verified `WORKERS` at a time; each finished scene reports progress.
pub async fn verify(
    timing: Timing,
    opts: &Options,
    progress: &dyn Progress,
) -> Result<Report, RenderError> {
    let total: u64 = timing
        .scenes
        .iter()
        .map(|sc| sample_indices(sc.frames, opts.all).len() as u64)
        .sum();
    progress.report(0, Some(total), "frames");
    let mut report = Report {
        sampled: 0,
        differing: Vec::new(),
    };
    let timing = Arc::new(timing);
    let limit = Arc::new(Semaphore::new(WORKERS));
    let mut set = JoinSet::new();
    for scene in 0..timing.scenes.len() {
        let (browser, timing, limit, all) = (
            opts.browser.clone(),
            timing.clone(),
            limit.clone(),
            opts.all,
        );
        set.spawn(async move {
            let _permit = limit.acquire_owned().await.expect("semaphore is open");
            verify_scene(&browser, &timing, scene, all).await
        });
    }
    // Dropping `set` on an early return aborts the scenes still running.
    while let Some(joined) = set.join_next().await {
        let (sampled, differing) = joined.expect("verify task panicked")?;
        report.sampled += sampled;
        report.differing.extend(differing);
        progress.report(report.sampled as u64, Some(total), "frames");
    }
    report.differing.sort_by_key(|d| (d.scene, d.frame));
    Ok(report)
}

/// The `verify --json` document.
#[derive(serde::Serialize, schemars::JsonSchema)]
pub struct VerifyOutput {
    pub sampled: usize,
    pub differing: Vec<DifferenceOutput>,
}

#[derive(serde::Serialize, schemars::JsonSchema)]
pub struct DifferenceOutput {
    pub scene: usize,
    pub dir: PathBuf,
    pub frame: u32,
    pub ms: f64,
}
