//! Still: write one frame of one scene as a PNG.
//!
//! Callers see `resolve`, `still`, `Target`, `StillOutput` and `StillError`. Cue
//! resolution, the default output path and the browser session are hidden here.
//!
//! The page is `scenes/<id>/index.html`, the same interim layout `render` and
//! `verify` use until page assembly exists.

use crate::atomic;
use crate::project::Video;
use crate::stage::{Stage, StageError};
use belay_core::{Categorize, Category};
use std::path::{Path, PathBuf};

/// A validated request: the scene exists, the time resolved, the page is there.
pub struct Target {
    scene_dir: PathBuf,
    at_ms: u64,
    size: (u32, u32),
    out: PathBuf,
}

/// The `still --json` document.
#[derive(serde::Serialize, schemars::JsonSchema)]
pub struct StillOutput {
    pub scene: String,
    pub at_ms: u64,
    pub out: PathBuf,
    pub width: u32,
    pub height: u32,
}

#[derive(Debug, thiserror::Error)]
pub enum StillError {
    #[error(transparent)]
    Stage(#[from] StageError),
    #[error("cannot write {}", path.display())]
    Write {
        path: PathBuf,
        source: std::io::Error,
    },
    #[error("unknown scene \"{scene}\" (known: {})", known.join(", "))]
    UnknownScene { scene: String, known: Vec<String> },
    /// `--at` names no cue and is not a time.
    #[error("{0}")]
    BadTime(String),
    #[error("{} not found", .0.display())]
    MissingScene(PathBuf),
}

impl Categorize for StillError {
    fn category(&self) -> Category {
        match self {
            StillError::Stage(e) => e.category(),
            StillError::Write { .. } => Category::Storage,
            StillError::UnknownScene { .. } => Category::NotFound,
            StillError::BadTime(_) => Category::Usage,
            StillError::MissingScene(_) => Category::Invalid,
        }
    }
}

/// Checks everything that needs no browser.
pub fn resolve(
    video: &Video,
    dir: &Path,
    scene_id: &str,
    at: &str,
    out: Option<PathBuf>,
) -> Result<Target, StillError> {
    let Some(scene) = video.scenes.iter().find(|s| s.id == scene_id) else {
        return Err(StillError::UnknownScene {
            scene: scene_id.to_string(),
            known: video.scenes.iter().map(|s| s.id.clone()).collect(),
        });
    };
    let at_ms = scene.resolve(at).map_err(StillError::BadTime)?;
    let scene_dir = dir.join("scenes").join(scene_id);
    if !scene_dir.join("index.html").is_file() {
        return Err(StillError::MissingScene(scene_dir.join("index.html")));
    }
    let out = out.unwrap_or_else(|| dir.join("out").join(format!("{scene_id}-{at_ms}ms.png")));
    Ok(Target {
        scene_dir,
        at_ms,
        size: (video.size[0], video.size[1]),
        out,
    })
}

pub async fn still(target: &Target, browser: &Path) -> Result<StillOutput, StillError> {
    let stage = Stage::launch(browser, &target.scene_dir, target.size).await?;
    let png = stage.frame_at(target.at_ms as f64).await;
    let _ = stage.close().await;
    let png = png?;
    let write = |path: &Path| -> std::io::Result<()> {
        if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
            std::fs::create_dir_all(parent)?;
        }
        atomic::write(path, &png)
    };
    write(&target.out).map_err(|source| StillError::Write {
        path: target.out.clone(),
        source,
    })?;
    Ok(StillOutput {
        scene: target
            .scene_dir
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default(),
        at_ms: target.at_ms,
        out: target.out.clone(),
        width: target.size.0,
        height: target.size.1,
    })
}
