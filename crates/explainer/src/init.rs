//! `explainer init <dir>`: writes a minimal project that passes `check` and renders today.
//!
//! Two files are interim and exist only because the tool is not finished:
//! - `takes/<id>.words.json`: `Video::load` needs a take for every scene, and init has no
//!   voice provider. Each is a placeholder with evenly spaced words (`PLACEHOLDER_HASH` in both
//!   hashes). There is no `takes/<id>.wav` beside it, so `voice` classes the scene "missing"
//!   and replaces the placeholder on the first real run.
//! - `timing.toml` and `scenes/<id>/index.html`: `render` and `verify` take a timing file and a
//!   page per scene, not a project. Whoever builds page assembly (render from a project)
//!   deletes both from here.
//!
//! Nothing is left behind on failure: everything is written into a sibling directory and
//! renamed into place once complete.

use std::fmt;
use std::path::{Path, PathBuf};

use crate::Exit;
use crate::project::{Script, Take, TakeWord};

/// One scene of the sample: its id, `scene.ts` and `narration.xml`.
const SCENES: &[(&str, &str, &str)] = &[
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
];
const VIDEO_TOML: &str = include_str!("init/video.toml");
const INDEX_HTML: &str = include_str!("init/index.html");

/// The scene `video.toml` crossfades into; `timing.toml` must say the same.
const CROSSFADE_INTO: &str = "kit";
const PLACEHOLDER_HASH: &str = "init-placeholder";
/// Length given to each placeholder word.
const WORD_MS: u64 = 300;
/// Silence after the last word, so a scene outlasts its narration and a transition fits.
const TAIL_MS: u64 = 1000;

#[derive(serde::Serialize, schemars::JsonSchema)]
pub struct InitOutput {
    pub dir: PathBuf,
    /// Written files, relative to `dir`.
    pub files: Vec<PathBuf>,
}

#[derive(Debug)]
pub struct InitError {
    pub exit: Exit,
    pub message: String,
}

impl fmt::Display for InitError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for InitError {}

fn usage(message: impl Into<String>) -> InitError {
    InitError {
        exit: Exit::Usage,
        message: message.into(),
    }
}

fn env(path: &Path, e: std::io::Error) -> InitError {
    InitError {
        exit: Exit::Environment,
        message: format!("{}: {e}", path.display()),
    }
}

fn write(root: &Path, rel: &str, text: &str, files: &mut Vec<PathBuf>) -> Result<(), InitError> {
    let path = root.join(rel);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| env(parent, e))?;
    }
    std::fs::write(&path, text).map_err(|e| env(&path, e))?;
    files.push(PathBuf::from(rel));
    Ok(())
}

/// Writes the sample project into `dir`, which must be absent or empty. Returns the files
/// written, relative to `dir`, sorted.
pub fn run(dir: &Path) -> Result<Vec<PathBuf>, InitError> {
    match std::fs::read_dir(dir) {
        Ok(mut entries) => {
            if entries.next().is_some() {
                return Err(usage(format!("{} is not empty", dir.display())));
            }
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(_) => return Err(usage(format!("{} is not a directory", dir.display()))),
    }
    let abs = std::path::absolute(dir).map_err(|e| env(dir, e))?;
    let (Some(parent), Some(name)) = (abs.parent(), abs.file_name()) else {
        return Err(usage(format!("{} has no name to create", dir.display())));
    };
    std::fs::create_dir_all(parent).map_err(|e| env(parent, e))?;
    let staging = parent.join(format!(
        ".{}.init-{}",
        name.to_string_lossy(),
        std::process::id()
    ));
    std::fs::create_dir(&staging).map_err(|e| env(&staging, e))?;
    let result = build(&staging).and_then(|files| {
        // An empty target directory is replaced by the finished one.
        if abs.is_dir() {
            std::fs::remove_dir(&abs).map_err(|e| env(&abs, e))?;
        }
        std::fs::rename(&staging, &abs).map_err(|e| env(&abs, e))?;
        Ok(files)
    });
    if result.is_err() {
        let _ = std::fs::remove_dir_all(&staging);
    }
    result
}

fn build(root: &Path) -> Result<Vec<PathBuf>, InitError> {
    let mut files = Vec::new();
    write(root, "video.toml", VIDEO_TOML, &mut files)?;
    for (id, scene_ts, narration) in SCENES {
        write(root, &format!("scenes/{id}/scene.ts"), scene_ts, &mut files)?;
        write(
            root,
            &format!("scenes/{id}/narration.xml"),
            narration,
            &mut files,
        )?;
        write(
            root,
            &format!("scenes/{id}/index.html"),
            INDEX_HTML,
            &mut files,
        )?;
    }

    // The spoken text comes from the files just written, so the takes follow the narration.
    let script = Script::load(root).map_err(|e| InitError {
        exit: Exit::Environment,
        message: format!("init template is invalid: {e}"),
    })?;
    let mut timing = String::from(
        "# Interim: render and verify take a timing file until they can take a project.\n\
         schema = 1\nsize = [1280, 720]\nfps = 30\n",
    );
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
        write(
            root,
            &format!("takes/{}.words.json", scene.id),
            &(json + "\n"),
            &mut files,
        )?;
        timing.push_str(&format!(
            "\n[[scene]]\ndir = \"scenes/{}\"\nduration_ms = {}\n",
            scene.id,
            at + TAIL_MS
        ));
        if scene.id == CROSSFADE_INTO {
            timing.push_str("transition = \"crossfade\"\n");
        }
    }
    write(root, "timing.toml", &timing, &mut files)?;
    files.sort();
    Ok(files)
}
