//! Still: write frames of scenes as PNGs, one file each or tiled into one sheet.
//!
//! Callers see `resolve`, `still`, `Target`, `StillOutput` and `StillError`. The `SCENE@TIME`
//! grammar, cue resolution, the sheet's default sample times, the default output paths and the
//! browser sessions are hidden here.
//!
//! The page is `scenes/<id>/index.html`, the same interim layout `render` and
//! `verify` use until page assembly exists.

use crate::atomic;
use crate::project::{Ms, Video};
use crate::sheet::{self, SheetError, Tile};
use crate::stage::{Stage, StageError};
use belay_core::{Categorize, Category};
use std::path::{Path, PathBuf};

struct Shot {
    scene: String,
    at_ms: Ms,
}

/// Where the captured frames go.
enum Dest {
    /// One file per shot, in the order of the shots.
    Files(Vec<PathBuf>),
    Sheet(PathBuf),
}

/// A validated request: the scenes exist, the times resolved, the pages are there.
pub struct Target {
    dir: PathBuf,
    shots: Vec<Shot>,
    size: (u32, u32),
    dest: Dest,
}

/// The `still --json` document.
#[derive(serde::Serialize, schemars::JsonSchema)]
pub struct StillOutput {
    /// The frames taken, in the order they were asked for.
    pub frames: Vec<StillFrame>,
    /// The tiled image; null without `--sheet`.
    pub sheet: Option<StillSheet>,
    /// Size of each frame (a sheet's tiles are scaled down).
    pub width: u32,
    pub height: u32,
}

#[derive(serde::Serialize, schemars::JsonSchema)]
pub struct StillFrame {
    pub scene: String,
    pub at_ms: Ms,
    /// The frame's own file; absent when the frames went into a sheet.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub out: Option<PathBuf>,
}

#[derive(serde::Serialize, schemars::JsonSchema)]
pub struct StillSheet {
    pub out: PathBuf,
    pub width: u32,
    pub height: u32,
}

#[derive(Debug, thiserror::Error)]
pub enum StillError {
    #[error(transparent)]
    Stage(#[from] StageError),
    #[error(transparent)]
    Sheet(#[from] SheetError),
    #[error("cannot write {}", path.display())]
    Write {
        path: PathBuf,
        source: std::io::Error,
    },
    #[error("unknown scene \"{scene}\" (known: {})", known.join(", "))]
    UnknownScene { scene: String, known: Vec<String> },
    /// The TIME of a `SCENE@TIME` names no cue and is not a time.
    #[error("{0}")]
    BadTime(String),
    /// The arguments do not make a request.
    #[error("{0}")]
    Usage(String),
    /// The project's takes cannot be measured for the sheet's sample times.
    #[error("{0}")]
    Input(String),
    #[error("{} not found", .0.display())]
    MissingScene(PathBuf),
}

impl Categorize for StillError {
    fn category(&self) -> Category {
        match self {
            StillError::Stage(e) => e.category(),
            StillError::Sheet(e) => e.category(),
            StillError::Write { .. } => Category::Storage,
            StillError::UnknownScene { .. } => Category::NotFound,
            StillError::BadTime(_) | StillError::Usage(_) => Category::Usage,
            StillError::Input(_) | StillError::MissingScene(_) => Category::Invalid,
        }
    }
}

#[cfg(test)]
impl Target {
    /// The scene-local time of each shot, in ms.
    pub(crate) fn times_ms(&self) -> Vec<u64> {
        self.shots.iter().map(|s| s.at_ms).collect()
    }
}

fn scene_dir(dir: &Path, scene: &str) -> PathBuf {
    dir.join("scenes").join(scene)
}

/// Checks everything that needs no browser. `shots` are `SCENE@TIME` arguments; a sheet with no
/// shots takes every scene at the times `layout` samples.
pub fn resolve(
    video: &Video,
    dir: &Path,
    shots: &[String],
    sheet: bool,
    out: Option<PathBuf>,
) -> Result<Target, StillError> {
    if !sheet && shots.is_empty() {
        return Err(StillError::Usage(
            "name at least one SCENE@TIME, or use --sheet".into(),
        ));
    }
    if !sheet && shots.len() > 1 && out.is_some() {
        return Err(StillError::Usage(
            "--out names one file: give one SCENE@TIME, or use --sheet".into(),
        ));
    }
    let shots = if shots.is_empty() {
        sampled(video, dir)?
    } else {
        // Beat positions need each scene's start, which needs the scene durations; skip that
        // work for projects with no `[beats]` grid.
        let grids = if video.beats.is_some() {
            let d = crate::mix::scene_durations(dir, video)
                .map_err(|e| StillError::Input(e.to_string()))?;
            let starts = crate::mix::scene_starts(&d.ms, &crate::mix::overlaps_ms(video));
            crate::mix::scene_grids(video, &starts)
        } else {
            Vec::new()
        };
        shots
            .iter()
            .map(|arg| parse(video, &grids, arg))
            .collect::<Result<_, _>>()?
    };
    for shot in &shots {
        let page = scene_dir(dir, &shot.scene).join("index.html");
        if !page.is_file() {
            return Err(StillError::MissingScene(page));
        }
    }
    let dest = if sheet {
        Dest::Sheet(out.unwrap_or_else(|| dir.join("out").join("sheet.png")))
    } else if let Some(out) = out {
        Dest::Files(vec![out])
    } else {
        Dest::Files(
            shots
                .iter()
                .map(|s| {
                    dir.join("out")
                        .join(format!("{}-{}ms.png", s.scene, s.at_ms))
                })
                .collect(),
        )
    };
    Ok(Target {
        dir: dir.to_path_buf(),
        shots,
        size: (video.size[0], video.size[1]),
        dest,
    })
}

/// One `SCENE@TIME` argument. Scene ids cannot contain `@`, so the first one ends the id.
fn parse(
    video: &Video,
    grids: &[Option<crate::project::BeatGrid>],
    arg: &str,
) -> Result<Shot, StillError> {
    let Some((id, at)) = arg.split_once('@') else {
        return Err(StillError::Usage(format!(
            "\"{arg}\" is not SCENE@TIME (for example intro@1.5s)"
        )));
    };
    let Some(idx) = video.scenes.iter().position(|s| s.id == id) else {
        return Err(StillError::UnknownScene {
            scene: id.to_string(),
            known: video.scenes.iter().map(|s| s.id.clone()).collect(),
        });
    };
    let scene = &video.scenes[idx];
    Ok(Shot {
        scene: id.to_string(),
        at_ms: scene
            .resolve_with(at, grids.get(idx).and_then(Option::as_ref))
            .map_err(StillError::BadTime)?,
    })
}

/// Every scene at the times `layout` measures it.
fn sampled(video: &Video, dir: &Path) -> Result<Vec<Shot>, StillError> {
    let durations =
        crate::mix::scene_durations(dir, video).map_err(|e| StillError::Input(e.to_string()))?;
    Ok(video
        .scenes
        .iter()
        .zip(&durations.ms)
        .flat_map(|(scene, &ms)| {
            crate::layout::sample_times(&scene.cues, ms, video.fps)
                .into_iter()
                .map(|at_ms| Shot {
                    scene: scene.id.clone(),
                    at_ms,
                })
        })
        .collect())
}

/// The PNG of every shot, in shot order. Each scene is opened once, however its shots are spread.
async fn capture(target: &Target, browser: &Path) -> Result<Vec<Vec<u8>>, StillError> {
    let mut pngs = vec![Vec::new(); target.shots.len()];
    for (first, shot) in target.shots.iter().enumerate() {
        if target.shots[..first].iter().any(|s| s.scene == shot.scene) {
            continue;
        }
        let stage =
            Stage::launch(browser, &scene_dir(&target.dir, &shot.scene), target.size).await?;
        for (i, other) in target.shots.iter().enumerate().skip(first) {
            if other.scene != shot.scene {
                continue;
            }
            match stage.frame_at(other.at_ms as f64).await {
                Ok(png) => pngs[i] = png,
                Err(e) => {
                    let _ = stage.close().await;
                    return Err(e.into());
                }
            }
        }
        let _ = stage.close().await;
    }
    Ok(pngs)
}

fn write(path: &Path, png: &[u8]) -> Result<(), StillError> {
    let io = || -> std::io::Result<()> {
        if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
            std::fs::create_dir_all(parent)?;
        }
        atomic::write(path, png)
    };
    io().map_err(|source| StillError::Write {
        path: path.to_path_buf(),
        source,
    })
}

pub async fn still(target: &Target, browser: &Path) -> Result<StillOutput, StillError> {
    let pngs = capture(target, browser).await?;
    let mut sheet = None;
    match &target.dest {
        Dest::Files(paths) => {
            for (path, png) in paths.iter().zip(&pngs) {
                write(path, png)?;
            }
        }
        Dest::Sheet(out) => {
            let tiles: Vec<Tile> = target
                .shots
                .iter()
                .zip(&pngs)
                .map(|(s, png)| Tile {
                    scene: &s.scene,
                    at_ms: s.at_ms,
                    png,
                })
                .collect();
            let (png, (width, height)) = sheet::compose(&tiles, target.size, browser).await?;
            write(out, &png)?;
            sheet = Some(StillSheet {
                out: out.clone(),
                width,
                height,
            });
        }
    }
    let frames = target
        .shots
        .iter()
        .enumerate()
        .map(|(i, s)| StillFrame {
            scene: s.scene.clone(),
            at_ms: s.at_ms,
            out: match &target.dest {
                Dest::Files(paths) => Some(paths[i].clone()),
                Dest::Sheet(_) => None,
            },
        })
        .collect();
    Ok(StillOutput {
        frames,
        sheet,
        width: target.size.0,
        height: target.size.1,
    })
}
