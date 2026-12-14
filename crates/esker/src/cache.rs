//! The frame cache: finished PNG frames on disk, keyed by a hash of everything a frame is a
//! function of, so a re-render pays only for the scenes (and transitions) that changed.
//!
//! Layout: `<root>/<key>/<local>.png`, one directory per (scene, role), one file per frame index
//! inside the scene. A plain frame's key hashes the scene fingerprint, size, fps, browser and tool
//! version; a transition frame's key also hashes the outgoing scene's fingerprint, the kind, the
//! overlap and the outgoing scene's frame count (which fixes which of its frames is under each
//! composite). The scene's own frame count is not in a plain key: pages only see `seek(ms)`.
//!
//! Reads treat anything unexpected (missing file, I/O error, a PNG without its IEND trailer) as a
//! miss. Writes go to a temp file and rename, so a killed render never leaves a truncated frame.

use crate::render::Timing;
use crate::stage::scene_fingerprint;
use sha2::{Digest, Sha256};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, SystemTime};

/// Bumped when the meaning of a cached frame changes without the tool version changing.
const CACHE_FORMAT: &str = "1";
/// Key directories not used by any render for this long are deleted after a cached render.
pub const PRUNE_AFTER: Duration = Duration::from_secs(14 * 24 * 60 * 60);
const USED_FILE: &str = ".used";
const PNG_IEND: [u8; 12] = [0, 0, 0, 0, b'I', b'E', b'N', b'D', 0xAE, 0x42, 0x60, 0x82];

/// What a cached render reused.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, schemars::JsonSchema)]
pub struct CacheStats {
    pub hits: usize,
    pub misses: usize,
}

pub(crate) struct FrameCache {
    root: PathBuf,
    /// Per scene: the key of its plain frames, and of its transition frames. `None` when the
    /// scene (or its outgoing neighbour) could not be fingerprinted: those frames are not cached.
    keys: Vec<SceneKeys>,
    hits: AtomicUsize,
    misses: AtomicUsize,
    used: Mutex<HashSet<String>>,
    tmp_counter: AtomicUsize,
}

#[derive(Default, Clone)]
struct SceneKeys {
    plain: Option<String>,
    transition: Option<String>,
}

fn digest(parts: &[&[u8]]) -> String {
    let mut h = Sha256::new();
    for p in parts {
        h.update((p.len() as u64).to_le_bytes());
        h.update(p);
    }
    format!("{:x}", h.finalize())
}

impl FrameCache {
    /// Compute every key for `timing`. `browser_version` is part of each key.
    pub(crate) fn new(root: PathBuf, timing: &Timing, browser_version: &str) -> FrameCache {
        let prints: Vec<Option<[u8; 32]>> = timing
            .scenes
            .iter()
            .map(|s| scene_fingerprint(&s.dir).ok())
            .collect();
        let common = format!(
            "{CACHE_FORMAT}|{}|{}x{}|{}fps|{browser_version}",
            env!("CARGO_PKG_VERSION"),
            timing.size.0,
            timing.size.1,
            timing.fps
        );
        let keys = (0..timing.scenes.len())
            .map(|s| {
                let sc = &timing.scenes[s];
                let plain = prints[s].map(|p| digest(&[b"plain", common.as_bytes(), &p]));
                let transition = match (sc.transition, s.checked_sub(1)) {
                    (Some(kind), Some(prev)) => prints[s].zip(prints[prev]).map(|(p, q)| {
                        digest(&[
                            b"transition",
                            common.as_bytes(),
                            &p,
                            &q,
                            format!(
                                "{kind:?}|{}|{}",
                                sc.overlap_frames, timing.scenes[prev].frames
                            )
                            .as_bytes(),
                        ])
                    }),
                    _ => None,
                };
                SceneKeys { plain, transition }
            })
            .collect();
        FrameCache {
            root,
            keys,
            hits: AtomicUsize::new(0),
            misses: AtomicUsize::new(0),
            used: Mutex::new(HashSet::new()),
            tmp_counter: AtomicUsize::new(0),
        }
    }

    fn slot(&self, timing: &Timing, scene: usize, local: u32) -> Option<(&str, PathBuf)> {
        let k = &self.keys[scene];
        let in_transition = local < timing.scenes[scene].overlap_frames;
        let key = if in_transition {
            &k.transition
        } else {
            &k.plain
        };
        let key = key.as_deref()?;
        Some((key, self.root.join(key).join(format!("{local}.png"))))
    }

    /// The cached PNG for this frame, or `None` (counted as a miss).
    pub(crate) fn get(&self, timing: &Timing, scene: usize, local: u32) -> Option<Vec<u8>> {
        let found = self.slot(timing, scene, local).and_then(|(key, path)| {
            let bytes = std::fs::read(path).ok()?;
            bytes.ends_with(&PNG_IEND).then(|| {
                self.used.lock().expect("used lock").insert(key.to_string());
                bytes
            })
        });
        match &found {
            Some(_) => self.hits.fetch_add(1, Ordering::Relaxed),
            None => self.misses.fetch_add(1, Ordering::Relaxed),
        };
        found
    }

    /// Store a freshly rendered frame. Failures are ignored: the cache is an optimisation.
    pub(crate) fn put(&self, timing: &Timing, scene: usize, local: u32, png: &[u8]) {
        let Some((key, path)) = self.slot(timing, scene, local) else {
            return;
        };
        let Some(dir) = path.parent() else { return };
        if std::fs::create_dir_all(dir).is_err() {
            return;
        }
        let tmp = dir.join(format!(
            ".{local}.{}.{}.tmp",
            std::process::id(),
            self.tmp_counter.fetch_add(1, Ordering::Relaxed)
        ));
        if std::fs::write(&tmp, png).is_err() || std::fs::rename(&tmp, &path).is_err() {
            let _ = std::fs::remove_file(&tmp);
            return;
        }
        self.used.lock().expect("used lock").insert(key.to_string());
    }

    pub(crate) fn stats(&self) -> CacheStats {
        CacheStats {
            hits: self.hits.load(Ordering::Relaxed),
            misses: self.misses.load(Ordering::Relaxed),
        }
    }

    /// Mark the key directories this render used and delete the ones nothing has used for
    /// `PRUNE_AFTER`. Failures are ignored.
    pub(crate) fn finish(&self) {
        let now = SystemTime::now();
        for key in self.used.lock().expect("used lock").iter() {
            touch(&self.root.join(key).join(USED_FILE), now);
        }
        prune(&self.root, now, PRUNE_AFTER);
    }
}

fn touch(path: &Path, now: SystemTime) {
    let file = std::fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .open(path);
    if let Ok(f) = file {
        let _ = f.set_modified(now);
    }
}

/// Delete key directories under `root` whose `.used` mark (else the directory itself) is older
/// than `max_age` at `now`.
pub(crate) fn prune(root: &Path, now: SystemTime, max_age: Duration) {
    let Ok(entries) = std::fs::read_dir(root) else {
        return;
    };
    for e in entries.flatten() {
        let dir = e.path();
        if !dir.is_dir() {
            continue;
        }
        let stamp = std::fs::metadata(dir.join(USED_FILE))
            .or_else(|_| std::fs::metadata(&dir))
            .and_then(|m| m.modified());
        if let Ok(t) = stamp
            && now.duration_since(t).is_ok_and(|age| age > max_age)
        {
            let _ = std::fs::remove_dir_all(&dir);
        }
    }
}
