//! Layout: measure each scene's boxes at sampled times and report overlaps.
//!
//! Callers see `plan`, `run`, `format_text`, `LayoutOutput`, `LayoutFinding` and `LayoutError`.
//! Text hidden entirely behind an opaque element is not a finding: it goes in `covered`, which
//! has the same shape as `findings` but never sets the exit code. A scene with `allow_bleed`
//! moves its overlap and off-canvas findings (`ALLOWED_KINDS`) to `allowed`, which is the same
//! kind of list; legibility findings stay in `findings`.
//! The sample times, the in-page measurement (`layout.js`) and the merging of one finding seen
//! at several times into one are hidden here.
//!
//! Each scene is opened alone on a `Stage`, seeked to every sample time and measured with DOM
//! geometry only. Scenes are seek-only, so the same time always gives the same boxes.

use crate::project::{BeatGrid, Ms, Video};
use crate::stage::{Stage, StageError};
use belay_core::{Categorize, Category};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// Overlaps and clipping smaller than this many square pixels are not reported.
pub const DEFAULT_MIN_AREA: f64 = 100.0;

const PROBE_JS: &str = include_str!("layout.js");

/// A box in canvas pixels, rounded to one decimal.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
pub struct LayoutRect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

/// One problem: where it is, what is involved and how large it is.
#[derive(Debug, Clone, PartialEq, serde::Serialize, schemars::JsonSchema)]
pub struct LayoutFinding {
    pub scene: String,
    /// `text-text`, `text-media`, `stroke-text`, `off-canvas`, `overflowing-text`,
    /// `clipped-text`, `clipped-shape`, `small-text` or `low-contrast`.
    pub kind: String,
    /// Scene-local times at which it was seen, ascending.
    pub times_ms: Vec<Ms>,
    /// CSS paths of the elements involved (`>>>` crosses a shadow root); one per rect.
    pub selectors: Vec<String>,
    /// One box per selector, from the first time the finding was seen.
    pub rects: Vec<LayoutRect>,
    /// Square pixels: the overlap, the part outside the canvas, or the clipped text.
    pub overlap_area: f64,
}

/// The `layout --json` document.
#[derive(Debug, serde::Serialize, schemars::JsonSchema)]
pub struct LayoutOutput {
    pub findings: Vec<LayoutFinding>,
    /// Overlaps where one text is fully hidden behind an opaque element: same fields and kinds as
    /// `findings`, reported for review only.
    pub covered: Vec<LayoutFinding>,
    /// Overlap and off-canvas findings (`text-text`, `text-media`, `stroke-text`, `off-canvas`,
    /// `overflowing-text`) in scenes with `allow_bleed = true`: same fields and kinds as
    /// `findings`, reported for review only.
    pub allowed: Vec<LayoutFinding>,
    /// Scenes measured.
    pub scenes: usize,
    /// Scene-and-time pairs measured.
    pub sampled: usize,
    pub min_area: f64,
}

#[derive(Debug, thiserror::Error)]
pub enum LayoutError {
    #[error(transparent)]
    Stage(#[from] StageError),
    #[error("scene \"{scene}\" at {at_ms} ms: unreadable layout probe result: {message}")]
    Probe {
        scene: String,
        at_ms: Ms,
        message: String,
    },
    #[error("unknown scene \"{scene}\" (known: {})", known.join(", "))]
    UnknownScene { scene: String, known: Vec<String> },
    /// `--min-area` is negative or not a number.
    #[error("--min-area must be a number of square pixels, 0 or more (got {0})")]
    BadMinArea(f64),
    /// The project's takes or scene files cannot be planned from.
    #[error("{0}")]
    Input(String),
}

impl Categorize for LayoutError {
    fn category(&self) -> Category {
        match self {
            LayoutError::Stage(e) => e.category(),
            LayoutError::Probe { .. } => Category::Failure,
            LayoutError::UnknownScene { .. } => Category::NotFound,
            LayoutError::BadMinArea(_) => Category::Usage,
            LayoutError::Input(_) => Category::Invalid,
        }
    }
}

/// What the probe returns per finding at one time.
#[derive(serde::Deserialize)]
struct RawFinding {
    kind: String,
    selectors: Vec<String>,
    rects: Vec<LayoutRect>,
    overlap_area: f64,
}

/// What the probe returns at one time.
#[derive(serde::Deserialize)]
struct RawOutput {
    findings: Vec<RawFinding>,
    covered: Vec<RawFinding>,
}

/// Findings with the first time each was seen.
type Timed = Vec<(Ms, LayoutFinding)>;

/// The kinds `allow_bleed` moves from `findings` to `allowed`.
const ALLOWED_KINDS: [&str; 5] = [
    "text-text",
    "text-media",
    "stroke-text",
    "off-canvas",
    "overflowing-text",
];

struct SceneRun {
    id: String,
    allow_bleed: bool,
    dir: PathBuf,
    times: Vec<Ms>,
}

/// A validated request: which scenes, at which times.
pub struct Plan {
    scenes: Vec<SceneRun>,
    size: (u32, u32),
    min_area: f64,
}

/// The most bar downbeats sampled in one scene, so that a long scene stays quick to measure.
const MAX_DOWNBEATS: usize = 32;

/// Start, every cue, the midpoint and the last frame of a scene lasting `duration_ms`, and with a
/// `[beats]` grid every bar downbeat, sorted and without repeats. Cues past the end are clamped to
/// the last frame. A scene with more than `MAX_DOWNBEATS` downbeats takes every nth one, from the
/// first.
pub fn sample_times(
    cues: &BTreeMap<String, Ms>,
    duration_ms: Ms,
    fps: u32,
    grid: Option<&BeatGrid>,
) -> Vec<Ms> {
    let last = duration_ms.saturating_sub((1000.0 / fps as f64).round() as Ms);
    let mut times: Vec<Ms> = [0, duration_ms / 2, last]
        .into_iter()
        .chain(cues.values().map(|&c| c.min(last)))
        .collect();
    if let Some(grid) = grid {
        // Asked for as `bar:N`, so a downbeat rounds exactly as a cue at it does.
        let downbeats: Vec<Ms> = (1u32..)
            .map_while(|n| grid.position(&format!("bar:{n}"))?.ok())
            .take_while(|&t| t < last)
            .collect();
        let stride = downbeats.len().div_ceil(MAX_DOWNBEATS).max(1);
        times.extend(downbeats.into_iter().step_by(stride));
    }
    times.sort_unstable();
    times.dedup();
    times
}

/// The times `layout` and the contact sheet take each scene at, one list per scene in video order.
/// `scene_ms` is every scene's duration: a scene's downbeats depend on where it starts.
pub fn scene_times(video: &Video, scene_ms: &[Ms]) -> Vec<Vec<Ms>> {
    let starts = crate::mix::scene_starts(scene_ms, &crate::mix::overlaps_ms(video));
    let grids = crate::mix::scene_grids(video, &starts);
    video
        .scenes
        .iter()
        .zip(scene_ms)
        .zip(&grids)
        .map(|((scene, &ms), grid)| sample_times(&scene.cues, ms, video.fps, grid.as_ref()))
        .collect()
}

/// Checks everything that needs no browser.
pub fn plan(
    video: &Video,
    dir: &Path,
    only: Option<&str>,
    min_area: f64,
) -> Result<Plan, LayoutError> {
    if let Some(id) = only
        && !video.scenes.iter().any(|s| s.id == id)
    {
        return Err(LayoutError::UnknownScene {
            scene: id.to_string(),
            known: video.scenes.iter().map(|s| s.id.clone()).collect(),
        });
    }
    if !(min_area >= 0.0 && min_area.is_finite()) {
        return Err(LayoutError::BadMinArea(min_area));
    }
    let durations =
        crate::mix::scene_durations(dir, video).map_err(|e| LayoutError::Input(e.to_string()))?;
    let mut scenes = Vec::new();
    let times = scene_times(video, &durations.ms);
    for (scene, times) in video.scenes.iter().zip(times) {
        if only.is_some_and(|id| id != scene.id) {
            continue;
        }
        let scene_dir = dir.join("scenes").join(&scene.id);
        if !scene_dir.join("index.html").is_file() {
            return Err(LayoutError::Input(format!(
                "{} not found",
                scene_dir.join("index.html").display()
            )));
        }
        scenes.push(SceneRun {
            id: scene.id.clone(),
            allow_bleed: scene.allow_bleed,
            dir: scene_dir,
            times,
        });
    }
    Ok(Plan {
        scenes,
        size: (video.size[0], video.size[1]),
        min_area,
    })
}

/// Measures every planned scene at every sample time.
pub async fn run(
    plan: &Plan,
    browser: &Path,
    progress: &dyn belay_core::Progress,
) -> Result<LayoutOutput, LayoutError> {
    let total: u64 = plan.scenes.iter().map(|s| s.times.len() as u64).sum();
    progress.report(0, Some(total), "samples");
    let opts = serde_json::json!({
        "minArea": plan.min_area,
        "w": plan.size.0,
        "h": plan.size.1,
    });
    let expr = format!("({})({opts})", PROBE_JS.trim());
    let mut seen: Vec<(Ms, LayoutFinding)> = Vec::new();
    let mut hidden: Vec<(Ms, LayoutFinding)> = Vec::new();
    let mut allowed: Vec<(Ms, LayoutFinding)> = Vec::new();
    let mut sampled = 0;
    for scene in &plan.scenes {
        let stage = Stage::launch(browser, &scene.dir, plan.size).await?;
        let mut at_scene = Vec::new();
        let mut covered_at_scene = Vec::new();
        for &t in &scene.times {
            let text = match stage.eval_string_at(t as f64, &expr).await {
                Ok(text) => text,
                Err(e) => {
                    let _ = stage.close().await;
                    return Err(e.into());
                }
            };
            let raw: RawOutput = serde_json::from_str(&text).map_err(|e| LayoutError::Probe {
                scene: scene.id.clone(),
                at_ms: t,
                message: e.to_string(),
            })?;
            at_scene.push((t, raw.findings));
            covered_at_scene.push((t, raw.covered));
            sampled += 1;
            progress.report(sampled as u64, Some(total), &scene.id);
        }
        let _ = stage.close().await;
        let merged = merge(&scene.id, at_scene);
        if scene.allow_bleed {
            let (ok, rest) = split_allowed(merged);
            allowed.extend(ok);
            seen.extend(rest);
        } else {
            seen.extend(merged);
        }
        hidden.extend(merge(&scene.id, covered_at_scene));
    }
    Ok(LayoutOutput {
        findings: seen.into_iter().map(|(_, f)| f).collect(),
        covered: hidden.into_iter().map(|(_, f)| f).collect(),
        allowed: allowed.into_iter().map(|(_, f)| f).collect(),
        scenes: plan.scenes.len(),
        sampled,
        min_area: plan.min_area,
    })
}

/// One scene's probe results, ascending in time, into findings: the same kind and selectors at
/// several times become one finding listing those times, with the first sighting's boxes. The
/// result is ordered by first time, then kind, then selectors.
fn merge(scene: &str, at: Vec<(Ms, Vec<RawFinding>)>) -> Vec<(Ms, LayoutFinding)> {
    let mut out: Vec<(Ms, LayoutFinding)> = Vec::new();
    for (t, raws) in at {
        for r in raws {
            match out
                .iter_mut()
                .find(|(_, f)| f.kind == r.kind && f.selectors == r.selectors)
            {
                Some((_, f)) => f.times_ms.push(t),
                None => out.push((
                    t,
                    LayoutFinding {
                        scene: scene.to_string(),
                        kind: r.kind,
                        times_ms: vec![t],
                        selectors: r.selectors,
                        rects: r.rects,
                        overlap_area: r.overlap_area,
                    },
                )),
            }
        }
    }
    out.sort_by(|(ta, a), (tb, b)| (ta, &a.kind, &a.selectors).cmp(&(tb, &b.kind, &b.selectors)));
    out
}

/// Splits one scene's merged findings into those `allow_bleed` allows (the `ALLOWED_KINDS`) and
/// the rest, each keeping its order.
fn split_allowed(merged: Vec<(Ms, LayoutFinding)>) -> (Timed, Timed) {
    merged
        .into_iter()
        .partition(|(_, f)| ALLOWED_KINDS.contains(&f.kind.as_str()))
}

/// One line per finding, then one per covered entry behind a `covered  ` prefix and one per
/// allowed entry behind an `allowed  ` prefix. With no findings the first line is the `ok` line,
/// which names the number of covered and allowed entries when there are any.
pub fn format_text(out: &LayoutOutput) -> String {
    let mut text = String::new();
    if out.findings.is_empty() {
        text.push_str(&format!(
            "layout: ok - {} scenes, {} samples",
            out.scenes, out.sampled
        ));
        if !out.covered.is_empty() {
            text.push_str(&format!(", {} covered", out.covered.len()));
        }
        if !out.allowed.is_empty() {
            text.push_str(&format!(", {} allowed", out.allowed.len()));
        }
        text.push('\n');
    }
    for (prefix, list) in [
        ("", &out.findings),
        ("covered  ", &out.covered),
        ("allowed  ", &out.allowed),
    ] {
        for f in list {
            let times: Vec<String> = f.times_ms.iter().map(|t| t.to_string()).collect();
            let parts: Vec<String> = f
                .selectors
                .iter()
                .zip(&f.rects)
                .map(|(s, r)| format!("{s} [{},{} {}x{}]", r.x, r.y, r.w, r.h))
                .collect();
            text.push_str(&format!(
                "{prefix}{}@{}ms  {}  {}  area={}\n",
                f.scene,
                times.join(","),
                f.kind,
                parts.join(" vs "),
                f.overlap_area
            ));
        }
    }
    text
}

#[cfg(test)]
#[path = "layout_tests.rs"]
mod tests;
