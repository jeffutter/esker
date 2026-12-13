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
//! Input is a timing file, the same as `render`. The plan has verify take a
//! project directory; that waits on page assembly (nothing builds a scene's
//! index.html from `scenes/<id>/scene.ts` yet).

use crate::render::{RenderError, Timing, shuffle, stage_err};
use crate::stage::Stage;
use belay_core::Progress;
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use std::time::Duration;

/// Frames sampled per scene unless every frame is requested.
const SAMPLES_PER_SCENE: u32 = 8;
/// Real time that passes between frames of the perturbed rendering.
const GAP: Duration = Duration::from_millis(150);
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

fn hash(png: &[u8]) -> [u8; 32] {
    Sha256::digest(png).into()
}

/// Hashes of `order`'s frames, in that order. `gap` pauses between frames.
async fn render_hashes(
    browser: &Path,
    timing: &Timing,
    scene: usize,
    order: &[u32],
    gap: Option<Duration>,
) -> Result<Vec<[u8; 32]>, RenderError> {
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
            Ok(png) => out.push(hash(&png)),
            Err(e) => {
                let _ = stage.close().await;
                return Err(stage_err(scene, &sc.dir, Some(i), e));
            }
        }
    }
    let _ = stage.close().await;
    Ok(out)
}

/// Compare the reference and the perturbed rendering of every scene's sample.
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
    for (scene, sc) in timing.scenes.iter().enumerate() {
        let indices = sample_indices(sc.frames, opts.all);
        let reference = render_hashes(&opts.browser, &timing, scene, &indices, None).await?;

        tokio::time::sleep(GAP).await;
        let order = perturbed_order(&indices);
        let perturbed = render_hashes(&opts.browser, &timing, scene, &order, Some(GAP)).await?;

        report.sampled += indices.len();
        progress.report(report.sampled as u64, Some(total), "frames");
        for (pos, &frame) in indices.iter().enumerate() {
            let k = order.iter().position(|&o| o == frame).expect("permutation");
            if reference[pos] != perturbed[k] {
                report.differing.push(Difference {
                    scene,
                    dir: sc.dir.clone(),
                    frame,
                    ms: frame as f64 * 1000.0 / timing.fps as f64,
                });
            }
        }
    }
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
