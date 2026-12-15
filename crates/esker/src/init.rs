//! `esker init <dir>`: writes a minimal project that passes `check` and renders today.
//!
//! The project is the three-scene sample, or with `--blank` one empty scene `main` to author
//! into. The two differ only in `video.toml` and the scene sources (`Starter`).
//!
//! Two things are interim and exist only because the tool is not finished:
//! - `takes/<id>.words.json`: `Video::load` needs a take for every scene, and init has no
//!   voice provider. Each is a placeholder with evenly spaced words (`PLACEHOLDER_HASH` in both
//!   hashes). There is no `takes/<id>.wav` beside it, so `voice` classes the scene "missing"
//!   and replaces the placeholder on the first real run. `render` lasts each such scene as long
//!   as its placeholder words plus the tail and warns that it has no narration.
//! - `scenes/<id>/index.html`: `render` loads a page per scene, not a project. Whoever builds
//!   page assembly deletes it from here.
//!
//! The project names the built-in `paper` style in `video.toml` and carries a copy of it in
//! `styles/paper/` (tokens, STYLE.md, fonts, the style's sample scenes), so the project is
//! self-contained and the style is editable. Every scene, the style's and the project's, uses its
//! tokens, not raw colours.
//!
//! The files go in through `belay_cli::write_tree`, which checks every path and everything
//! on disk before the first write, never follows a symlink below the directory, and replaces
//! each file atomically. `init` accepts an existing directory and refuses only to overwrite:
//! if any file it would write already exists, it writes nothing. `write_tree` alone
//! would replace such a file, so `run` checks for that first. A disk failure midway can leave
//! some files written, because `write_tree` is atomic per file, not per tree.

use std::path::{Path, PathBuf};

use crate::project::{Script, Take, TakeWord};
use crate::style::built_in_tree;
use belay_cli::{TreeError, TreeFile, write_tree};
use belay_core::{Categorize, Category};

/// What differs between the projects `init` can write.
struct Starter {
    video_toml: &'static str,
    /// Each scene's id, `scene.ts` and `narration.xml`.
    scenes: &'static [(&'static str, &'static str, &'static str)],
}

const SAMPLE: Starter = Starter {
    video_toml: include_str!("init/video.toml"),
    scenes: &[
        (
            "intro",
            include_str!("init/intro/scene.ts"),
            include_str!("init/intro/narration.xml"),
        ),
        (
            "kit",
            include_str!("init/kit/scene.ts"),
            include_str!("init/kit/narration.xml"),
        ),
        (
            "outro",
            include_str!("init/outro/scene.ts"),
            include_str!("init/outro/narration.xml"),
        ),
    ],
};

const BLANK: Starter = Starter {
    video_toml: include_str!("init/blank/video.toml"),
    scenes: &[(
        "main",
        include_str!("init/blank/scene.ts"),
        include_str!("init/blank/narration.xml"),
    )],
};

const INDEX_HTML: &str = include_str!("init/index.html");

/// The built-in style the project uses; each `video.toml` names the same one.
const STYLE: &str = "paper";

const PLACEHOLDER_HASH: &str = "init-placeholder";
/// Length given to each placeholder word.
const WORD_MS: u64 = 300;

#[derive(serde::Serialize, schemars::JsonSchema)]
pub struct InitOutput {
    pub dir: PathBuf,
    /// Written files, relative to `dir`.
    pub files: Vec<PathBuf>,
}

/// An init failure: `Invalid` for a target that is not a directory, `Refused` for a file that
/// would be overwritten or a path `write_tree` refuses, `Storage` for a failed write, `Failure`
/// for a broken built-in template.
#[derive(Debug, thiserror::Error)]
#[error("{message}")]
pub struct InitError {
    pub category: Category,
    pub message: String,
}

impl Categorize for InitError {
    fn category(&self) -> Category {
        self.category
    }
}

fn usage(message: impl Into<String>) -> InitError {
    InitError {
        category: Category::Invalid,
        message: message.into(),
    }
}

fn env(path: &Path, e: std::io::Error) -> InitError {
    InitError {
        category: Category::Storage,
        message: format!("{}: {e}", path.display()),
    }
}

fn tree(e: TreeError) -> InitError {
    InitError {
        category: e.category(),
        message: e.to_string(),
    }
}

/// Writes the sample project, or the one-scene project if `blank`, into `dir`, which may be
/// absent or an existing directory. Refuses if any file it would write already exists there.
/// Returns the files written, relative to `dir`, sorted.
pub fn run(dir: &Path, blank: bool) -> Result<Vec<PathBuf>, InitError> {
    let starter = if blank { BLANK } else { SAMPLE };
    match std::fs::metadata(dir) {
        Ok(m) if !m.is_dir() => {
            return Err(usage(format!("{} is not a directory", dir.display())));
        }
        Ok(_) => {}
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Err(env(dir, e)),
    }

    let mut sources: Vec<(String, Vec<u8>)> =
        vec![("video.toml".into(), starter.video_toml.as_bytes().to_vec())];
    for (id, scene_ts, narration) in starter.scenes {
        sources.push((
            format!("scenes/{id}/scene.ts"),
            scene_ts.as_bytes().to_vec(),
        ));
        sources.push((
            format!("scenes/{id}/narration.xml"),
            narration.as_bytes().to_vec(),
        ));
        sources.push((
            format!("scenes/{id}/index.html"),
            INDEX_HTML.as_bytes().to_vec(),
        ));
    }
    for (rel, bytes) in built_in_tree(STYLE).expect("the init style is built in") {
        sources.push((format!("styles/{STYLE}/{rel}"), bytes));
    }

    // The spoken text comes from the sources just assembled, so the takes follow the narration.
    // `Script::load` reads a directory, so load them from a scratch copy.
    let scratch = tempfile::tempdir().map_err(|e| env(Path::new("temporary directory"), e))?;
    write_tree(
        scratch.path(),
        sources.iter().map(|(p, t)| TreeFile { path: p, bytes: t }),
    )
    .map_err(tree)?;
    let script = Script::load(scratch.path()).map_err(|e| InitError {
        category: Category::Failure,
        message: format!("init template is invalid: {e}"),
    })?;
    for scene in &script.scenes {
        let mut at: u64 = 0;
        let mut words = Vec::new();
        for seg in &scene.segments {
            at += seg.pause_before_ms;
            for w in seg.text.split_whitespace() {
                words.push(TakeWord {
                    word: w.to_string(),
                    start_ms: at,
                    end_ms: at + WORD_MS,
                });
                at += WORD_MS;
            }
        }
        let take = Take {
            text_hash: PLACEHOLDER_HASH.into(),
            voice_hash: PLACEHOLDER_HASH.into(),
            words,
        };
        let json = serde_json::to_string_pretty(&take).expect("a take serializes");
        sources.push((
            format!("takes/{}.words.json", scene.id),
            (json + "\n").into_bytes(),
        ));
    }
    sources.sort();

    // `symlink_metadata`, so a dangling symlink counts as existing.
    for (rel, _) in &sources {
        let path = dir.join(rel);
        match std::fs::symlink_metadata(&path) {
            Ok(_) => {
                return Err(InitError {
                    category: Category::Refused,
                    message: format!("refusing to overwrite {}", path.display()),
                });
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            // A file where a directory should be: write_tree reports it precisely.
            Err(e) if e.kind() == std::io::ErrorKind::NotADirectory => {}
            Err(e) => return Err(env(&path, e)),
        }
    }

    write_tree(
        dir,
        sources.iter().map(|(p, t)| TreeFile { path: p, bytes: t }),
    )
    .map_err(tree)?;
    Ok(sources.into_iter().map(|(p, _)| PathBuf::from(p)).collect())
}
