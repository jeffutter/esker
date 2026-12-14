//! Comments: review notes pinned to a scene and a time, kept in `comments.json`.
//!
//! Callers see `Comment`, `Status`, `CommentsOutput`, `CommentsError` and the functions `load`,
//! `add`, `resolve`, `reopen` and `visible`. The file format (location, ordering, atomic
//! replacement) and id assignment are hidden here, so the CLI and a future viewer share one code
//! path and cannot disagree about the file.
//!
//! The file is `<project root>/comments.json`: a JSON array sorted by id, pretty-printed with a
//! trailing newline so it diffs well. A missing file is an empty list. Ids only grow (new id is the
//! largest present plus one) and comments are never removed, so an id never means two comments.

use crate::project::Video;
use belay_core::{Categorize, Category};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};

/// Serializes every load-modify-save in this process (the preview server handles each request on
/// its own thread). Other processes writing the same file are not excluded: the tmp name is unique
/// per process, so they cannot corrupt the file, but two processes can still lose an update.
static WRITE_LOCK: Mutex<()> = Mutex::new(());
static TMP_COUNTER: AtomicU64 = AtomicU64::new(0);

/// The file name, at the project root.
pub const FILE: &str = "comments.json";

/// Where a comment stands. `Reopened` is `Open` again after someone said it was addressed.
#[derive(
    Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize, schemars::JsonSchema,
)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    Open,
    Addressed,
    Reopened,
}

impl Status {
    pub fn as_str(self) -> &'static str {
        match self {
            Status::Open => "open",
            Status::Addressed => "addressed",
            Status::Reopened => "reopened",
        }
    }
}

#[derive(
    Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize, schemars::JsonSchema,
)]
pub struct Comment {
    pub id: u32,
    /// Scene id from video.toml.
    pub scene: String,
    /// Scene-local time in milliseconds.
    pub time_ms: u64,
    pub text: String,
    pub status: Status,
    /// What was done about it; set by `resolve`, kept by `reopen`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

/// The `comments --json` document.
#[derive(serde::Serialize, schemars::JsonSchema)]
pub struct CommentsOutput {
    pub comments: Vec<Comment>,
}

#[derive(Debug, thiserror::Error)]
pub enum CommentsError {
    #[error("cannot read {}", path.display())]
    Read {
        path: PathBuf,
        source: std::io::Error,
    },
    #[error("cannot write {}", path.display())]
    Write {
        path: PathBuf,
        source: std::io::Error,
    },
    #[error("{} is not a valid comments file: {message}", path.display())]
    Malformed { path: PathBuf, message: String },
    #[error("unknown scene \"{scene}\" (known: {})", known.join(", "))]
    UnknownScene { scene: String, known: Vec<String> },
    #[error("unknown comment id {id}")]
    UnknownComment { id: u32 },
    #[error("comment text is empty")]
    EmptyText,
}

impl Categorize for CommentsError {
    fn category(&self) -> Category {
        match self {
            CommentsError::Read { .. } | CommentsError::Write { .. } => Category::Storage,
            CommentsError::Malformed { .. } => Category::Invalid,
            CommentsError::UnknownScene { .. } | CommentsError::UnknownComment { .. } => {
                Category::NotFound
            }
            CommentsError::EmptyText => Category::Usage,
        }
    }
}

/// Every comment in the project, sorted by id. A missing file is an empty list.
pub fn load(dir: &Path) -> Result<Vec<Comment>, CommentsError> {
    let path = dir.join(FILE);
    let text = match std::fs::read_to_string(&path) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(source) => return Err(CommentsError::Read { path, source }),
    };
    let mut comments: Vec<Comment> =
        serde_json::from_str(&text).map_err(|e| CommentsError::Malformed {
            path: path.clone(),
            message: e.to_string(),
        })?;
    comments.sort_by_key(|c| c.id);
    Ok(comments)
}

/// Replaces the file through a temporary file in the same directory, so a reader never sees half
/// of it.
fn save(dir: &Path, comments: &[Comment]) -> Result<(), CommentsError> {
    let path = dir.join(FILE);
    let mut sorted = comments.to_vec();
    sorted.sort_by_key(|c| c.id);
    let mut text = serde_json::to_string_pretty(&sorted).expect("comments serialize");
    text.push('\n');
    let tmp = dir.join(format!(
        ".{FILE}.{}.{}.tmp",
        std::process::id(),
        TMP_COUNTER.fetch_add(1, Ordering::Relaxed)
    ));
    let write = std::fs::write(&tmp, text).and_then(|()| std::fs::rename(&tmp, &path));
    write.map_err(|source| {
        let _ = std::fs::remove_file(&tmp);
        CommentsError::Write { path, source }
    })
}

/// Appends an open comment on `scene` at `time_ms`. The time is not checked against the scene's
/// length: durations depend on takes that may not exist yet.
pub fn add(
    dir: &Path,
    video: &Video,
    scene: &str,
    time_ms: u64,
    text: &str,
) -> Result<Comment, CommentsError> {
    if !video.scenes.iter().any(|s| s.id == scene) {
        return Err(CommentsError::UnknownScene {
            scene: scene.to_string(),
            known: video.scenes.iter().map(|s| s.id.clone()).collect(),
        });
    }
    let text = text.trim();
    if text.is_empty() {
        return Err(CommentsError::EmptyText);
    }
    let _guard = WRITE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut comments = load(dir)?;
    let comment = Comment {
        id: comments.iter().map(|c| c.id).max().map_or(1, |m| m + 1),
        scene: scene.to_string(),
        time_ms,
        text: text.to_string(),
        status: Status::Open,
        note: None,
    };
    comments.push(comment.clone());
    save(dir, &comments)?;
    Ok(comment)
}

/// Finds comment `id`, applies `change` to it and saves.
fn update(
    dir: &Path,
    id: u32,
    change: impl FnOnce(&mut Comment),
) -> Result<Comment, CommentsError> {
    let _guard = WRITE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut comments = load(dir)?;
    let Some(comment) = comments.iter_mut().find(|c| c.id == id) else {
        return Err(CommentsError::UnknownComment { id });
    };
    change(comment);
    let changed = comment.clone();
    save(dir, &comments)?;
    Ok(changed)
}

/// Marks a comment addressed and stores what was done about it.
pub fn resolve(dir: &Path, id: u32, note: Option<String>) -> Result<Comment, CommentsError> {
    update(dir, id, |c| {
        c.status = Status::Addressed;
        c.note = note;
    })
}

/// Marks a comment reopened. The note stays, so the history of what was tried is not lost.
pub fn reopen(dir: &Path, id: u32) -> Result<Comment, CommentsError> {
    update(dir, id, |c| c.status = Status::Reopened)
}

/// The comments to show: everything with `all`, otherwise only the unaddressed ones.
pub fn visible(comments: &[Comment], all: bool) -> Vec<Comment> {
    comments
        .iter()
        .filter(|c| all || c.status != Status::Addressed)
        .cloned()
        .collect()
}

/// One line per comment, plus an indented note line when there is one.
pub fn format_text(comments: &[Comment], all: bool) -> String {
    if comments.is_empty() {
        return if all {
            "no comments\n".to_string()
        } else {
            "no open comments\n".to_string()
        };
    }
    let mut text = String::new();
    for c in comments {
        text.push_str(&format_one(c));
    }
    text
}

pub fn format_one(c: &Comment) -> String {
    let mut text = format!(
        "#{} [{}] {} @{}ms  {}\n",
        c.id,
        c.status.as_str(),
        c.scene,
        c.time_ms,
        c.text
    );
    if let Some(note) = &c.note {
        text.push_str(&format!("  note: {note}\n"));
    }
    text
}
