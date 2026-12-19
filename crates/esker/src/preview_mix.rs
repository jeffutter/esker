//! Preview's sound: one mix of the whole video, made with the code `render` uses, in the
//! background, so preview plays the same levels, ducking and fades as the MP4.
//!
//! Callers see `MixHost::status` (what the page polls) and `MixHost::ready_file` (the WAV to
//! serve). The plan, the change detection, the one-build-at-a-time queue and the temp files stay
//! here.
//!
//! - The plan is `AudioPlan::from_video_allowing_missing_takes`, as in `Timing::from_project`, and
//!   scene starts come from `mix::scene_starts`; nothing is calculated twice.
//! - A project with no music and no effects gets no mix (`none`): the page keeps playing each
//!   scene's take, as before.
//! - Every `status` call re-reads the plan and the (mtime, length) of every audio file in it. A
//!   different result is a new version; its mix is built after the one that is running, and the
//!   older results are dropped. Only the mix of what is on disk now is ever reported `ready`.
//! - The WAVs live in a temp directory owned by the host, outside the project, so the file
//!   watcher never sees them.

use crate::mix::{self, AudioPlan};
use crate::project::{Ms, Video};
use serde::Serialize;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::SystemTime;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum MixState {
    /// Nothing to mix: no music and no effects. The page plays the takes.
    None,
    Building,
    Ready,
    /// The plan or ffmpeg failed; `message` says why.
    Failed,
    /// There is no ffmpeg to mix with.
    Unavailable,
}

#[derive(Debug, Clone, Serialize)]
pub struct MixStatus {
    pub state: MixState,
    /// Names the mix at `/mix/<version>`; changes whenever the inputs do.
    pub version: u64,
    /// Where each scene starts in the video, in ms.
    pub starts: BTreeMap<String, Ms>,
    pub total_ms: Ms,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
}

impl MixStatus {
    pub fn failed(message: String) -> MixStatus {
        MixStatus::bare(MixState::Failed, Some(message))
    }

    fn bare(state: MixState, message: Option<String>) -> MixStatus {
        MixStatus {
            state,
            version: 0,
            starts: BTreeMap::new(),
            total_ms: 0,
            message,
        }
    }
}

/// Everything a mix depends on. Equal keys give the same mix.
#[derive(Clone, PartialEq)]
struct Key {
    plan: AudioPlan,
    starts: Vec<Ms>,
    files: Vec<(PathBuf, Option<SystemTime>, u64)>,
}

enum Phase {
    Building,
    Ready,
    Failed(String),
}

struct Slot {
    key: Key,
    version: u64,
    phase: Phase,
    /// Whether a thread has been given this slot's build.
    started: bool,
    starts: BTreeMap<String, Ms>,
}

#[derive(Default)]
struct Inner {
    next_version: u64,
    /// The mix of the newest key seen.
    latest: Option<Slot>,
    /// A build thread is running (for this slot or an older one).
    running: bool,
}

struct Shared {
    dir: PathBuf,
    ffmpeg: Option<PathBuf>,
    tmp: tempfile::TempDir,
    inner: Mutex<Inner>,
}

pub struct MixHost {
    shared: Arc<Shared>,
}

fn lock(shared: &Shared) -> MutexGuard<'_, Inner> {
    shared.inner.lock().unwrap_or_else(PoisonError::into_inner)
}

fn wav_path(shared: &Shared, version: u64) -> PathBuf {
    shared.tmp.path().join(format!("mix-{version}.wav"))
}

impl MixHost {
    pub fn new(dir: &Path, ffmpeg: Option<PathBuf>) -> std::io::Result<MixHost> {
        Ok(MixHost {
            shared: Arc::new(Shared {
                dir: dir.to_path_buf(),
                ffmpeg,
                tmp: tempfile::Builder::new()
                    .prefix("esker-preview-")
                    .tempdir()?,
                inner: Mutex::new(Inner::default()),
            }),
        })
    }

    #[cfg(test)]
    pub fn dir(&self) -> &Path {
        self.shared.tmp.path()
    }

    /// The state of the mix of the project as it is on disk now. Blocking: it reads the project.
    /// Starts a background build when the inputs differ from the last call.
    pub fn status(&self) -> MixStatus {
        let shared = &self.shared;
        let Planned {
            plan,
            starts,
            by_id: scene_starts,
        } = match plan_of(&shared.dir) {
            Ok(p) => p,
            Err(message) => return MixStatus::bare(MixState::Failed, Some(message)),
        };
        if plan.music.is_empty() && plan.effects.is_empty() {
            return MixStatus {
                starts: scene_starts,
                total_ms: plan.total_ms,
                ..MixStatus::bare(MixState::None, None)
            };
        }
        if shared.ffmpeg.is_none() {
            return MixStatus::bare(
                MixState::Unavailable,
                Some("ffmpeg was not found on PATH".into()),
            );
        }
        let files = plan
            .narration
            .iter()
            .map(|n| &n.path)
            .chain(plan.music.iter().map(|m| &m.path))
            .chain(plan.effects.iter().map(|e| &e.path))
            .map(|p| {
                let meta = std::fs::metadata(p).ok();
                (
                    p.clone(),
                    meta.as_ref().and_then(|m| m.modified().ok()),
                    meta.map_or(0, |m| m.len()),
                )
            })
            .collect();
        let key = Key {
            plan,
            starts,
            files,
        };
        let total_ms = key.plan.total_ms;
        let report = {
            let mut g = lock(shared);
            if g.latest.as_ref().is_none_or(|s| s.key != key) {
                g.next_version += 1;
                let version = g.next_version;
                if let Some(old) = g.latest.take()
                    && matches!(old.phase, Phase::Ready)
                {
                    let _ = std::fs::remove_file(wav_path(shared, old.version));
                }
                g.latest = Some(Slot {
                    key,
                    version,
                    phase: Phase::Building,
                    started: false,
                    starts: scene_starts,
                });
            }
            let slot = g.latest.as_ref().expect("set above");
            let (state, message) = match &slot.phase {
                Phase::Building => (MixState::Building, None),
                Phase::Ready => (MixState::Ready, None),
                Phase::Failed(m) => (MixState::Failed, Some(m.clone())),
            };
            MixStatus {
                state,
                version: slot.version,
                starts: slot.starts.clone(),
                total_ms,
                message,
            }
        };
        start_next(shared);
        report
    }

    /// The WAV of `version`, only while that is the mix of the newest inputs and it is finished.
    pub fn ready_file(&self, version: u64) -> Option<PathBuf> {
        let g = lock(&self.shared);
        let slot = g.latest.as_ref()?;
        (slot.version == version && matches!(slot.phase, Phase::Ready))
            .then(|| wav_path(&self.shared, version))
    }
}

/// The plan `render` mixes with the scene starts it was made from.
struct Planned {
    plan: AudioPlan,
    starts: Vec<Ms>,
    by_id: BTreeMap<String, Ms>,
}

fn plan_of(dir: &Path) -> Result<Planned, String> {
    let video = Video::load(dir).map_err(|e| e.to_string())?;
    let durations = mix::scene_durations(dir, &video).map_err(|e| e.to_string())?;
    let plan = AudioPlan::from_video_allowing_missing_takes(
        dir,
        &video,
        &durations.ms,
        video.loudness_lufs,
    )
    .map_err(|e| e.to_string())?;
    let starts = mix::scene_starts(&durations.ms, &mix::overlaps_ms(&video));
    let by_id = video
        .scenes
        .iter()
        .map(|s| s.id.clone())
        .zip(starts.iter().copied())
        .collect();
    Ok(Planned {
        plan,
        starts,
        by_id,
    })
}

/// Starts the build of the newest slot when none is running. Called after a new slot is made and
/// when a build ends, so a slot made during a build is built right after it.
fn start_next(shared: &Arc<Shared>) {
    let (plan, version) = {
        let mut g = lock(shared);
        if g.running {
            return;
        }
        let Some(slot) = g.latest.as_mut() else {
            return;
        };
        if slot.started || !matches!(slot.phase, Phase::Building) {
            return;
        }
        slot.started = true;
        let job = (slot.key.plan.clone(), slot.version);
        g.running = true;
        job
    };
    let Some(ffmpeg) = shared.ffmpeg.clone() else {
        return;
    };
    let shared = Arc::clone(shared);
    std::thread::spawn(move || {
        let out = wav_path(&shared, version);
        let result = mix::mix(&plan, &ffmpeg, &out);
        {
            let mut g = lock(&shared);
            g.running = false;
            match g.latest.as_mut() {
                Some(slot) if slot.version == version => {
                    slot.phase = match result {
                        Ok(_) => Phase::Ready,
                        Err(e) => {
                            let _ = std::fs::remove_file(&out);
                            Phase::Failed(e.to_string())
                        }
                    };
                }
                // The inputs changed while this ran: the result is out of date.
                _ => {
                    let _ = std::fs::remove_file(&out);
                }
            }
        }
        start_next(&shared);
    });
}
