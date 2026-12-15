//! Captions: cues from a loaded `Video`'s words and scene start times, written as SRT or WebVTT.
//!
//! Cue text is the words' captions (the narration text as authored, not what the aligner heard)
//! joined by single spaces, so concatenating every cue reproduces the narration exactly. No line
//! wrapping is inserted; the player or libass wraps. Times are the aligner's word times plus the
//! scene start.

use crate::atomic;
use crate::mix::{overlaps_ms, scene_durations, scene_starts};
use crate::project::{Ms, Video, take_audio_path};
use std::path::Path;

/// A cue ends early when it would pass this many characters or this many milliseconds.
const MAX_CUE_CHARS: usize = 84;
const MAX_CUE_MS: Ms = 6000;

#[derive(Debug, Clone, PartialEq)]
pub struct CaptionCue {
    pub start_ms: Ms,
    pub end_ms: Ms,
    pub text: String,
}

/// Cues for every scene, in order. `scene_starts` has one entry per scene (see
/// `mix::scene_starts`). A scene with no timed words yields no cue. Cues never overlap.
pub fn cues(video: &Video, scene_starts: &[Ms]) -> Vec<CaptionCue> {
    let mut out: Vec<CaptionCue> = Vec::new();
    for (scene, &offset) in video.scenes.iter().zip(scene_starts) {
        let times = fill_times(&scene.words);
        let mut cur: Option<CaptionCue> = None;
        for (i, w) in scene.words.iter().enumerate() {
            let Some((s, e)) = times[i] else { continue };
            let (s, e) = (s + offset, e + offset);
            let at_break = scene.breaks.iter().any(|b| b.before_word == i);
            if let Some(c) = &cur {
                let too_long = c.text.len() + 1 + w.caption.len() > MAX_CUE_CHARS
                    || e.saturating_sub(c.start_ms) > MAX_CUE_MS;
                if at_break || too_long || ends_sentence(&c.text) {
                    out.extend(cur.take());
                }
            }
            match &mut cur {
                Some(c) => {
                    c.text.push(' ');
                    c.text.push_str(&w.caption);
                    c.end_ms = e;
                }
                None => {
                    cur = Some(CaptionCue {
                        start_ms: s,
                        end_ms: e,
                        text: w.caption.clone(),
                    })
                }
            }
        }
        out.extend(cur);
    }
    for i in 1..out.len() {
        let next_start = out[i].start_ms;
        let prev = &mut out[i - 1];
        prev.end_ms = prev.end_ms.min(next_start).max(prev.start_ms);
    }
    out
}

fn ends_sentence(text: &str) -> bool {
    text.ends_with(['.', '?', '!'])
}

/// Scene-local `(start, end)` per word. A missing start takes the previous word's end, a missing
/// end the next word's start; a word that cannot be placed either way is `None`.
fn fill_times(words: &[crate::project::Word]) -> Vec<Option<(Ms, Ms)>> {
    let n = words.len();
    let mut s: Vec<Option<Ms>> = words.iter().map(|w| w.start_ms).collect();
    let mut e: Vec<Option<Ms>> = words.iter().map(|w| w.end_ms).collect();
    for i in 1..n {
        if s[i].is_none() {
            s[i] = e[i - 1];
        }
    }
    for i in (0..n).rev() {
        if e[i].is_none() {
            e[i] = s.get(i + 1).copied().flatten().or(s[i]);
        }
        if s[i].is_none() {
            s[i] = s.get(i + 1).copied().flatten().or(e[i]);
        }
    }
    s.into_iter()
        .zip(e)
        .map(|(s, e)| Some((s?, e?.max(s?))))
        .collect()
}

fn timestamp(ms: Ms, sep: char) -> String {
    format!(
        "{:02}:{:02}:{:02}{sep}{:03}",
        ms / 3_600_000,
        ms / 60_000 % 60,
        ms / 1000 % 60,
        ms % 1000
    )
}

pub fn to_srt(cues: &[CaptionCue]) -> String {
    let mut s = String::new();
    for (i, c) in cues.iter().enumerate() {
        s.push_str(&format!(
            "{}\n{} --> {}\n{}\n\n",
            i + 1,
            timestamp(c.start_ms, ','),
            timestamp(c.end_ms, ','),
            c.text
        ));
    }
    s
}

pub fn to_vtt(cues: &[CaptionCue]) -> String {
    let mut s = String::from("WEBVTT\n\n");
    for c in cues {
        s.push_str(&format!(
            "{} --> {}\n{}\n\n",
            timestamp(c.start_ms, '.'),
            timestamp(c.end_ms, '.'),
            c.text
        ));
    }
    s
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, clap::ValueEnum)]
pub enum Format {
    Srt,
    Vtt,
}

/// `Input` is a project or take that captions cannot be made from; `Write` is an output that
/// cannot be written.
#[derive(Debug, thiserror::Error)]
pub enum CaptionsError {
    #[error("{0}")]
    Input(String),
    #[error("{0}")]
    Write(String),
}

impl belay_core::Categorize for CaptionsError {
    fn category(&self) -> belay_core::Category {
        match self {
            CaptionsError::Input(_) => belay_core::Category::Invalid,
            CaptionsError::Write(_) => belay_core::Category::Storage,
        }
    }
}

/// Writes captions for the project in `dir` and returns the cue count.
///
/// Scene starts come from `mix::scene_durations`, the same call render uses, so captions and
/// audio agree on where each scene starts. Captions need a real take for every scene.
pub fn write(dir: &Path, format: Format, out: &Path) -> Result<usize, CaptionsError> {
    let video = Video::load(dir).map_err(|e| CaptionsError::Input(e.to_string()))?;
    let durations =
        scene_durations(dir, &video).map_err(|e| CaptionsError::Input(e.to_string()))?;
    if let Some(id) = durations.missing_takes.first() {
        return Err(CaptionsError::Input(format!(
            "scene \"{id}\" has no take audio ({}); captions need a real take, so run `esker voice` first (it needs a voice named in video.toml)",
            take_audio_path(dir, id).display()
        )));
    }
    let scene_ms = durations.ms;
    let cues = cues(&video, &scene_starts(&scene_ms, &overlaps_ms(&video)));
    let text = match format {
        Format::Srt => to_srt(&cues),
        Format::Vtt => to_vtt(&cues),
    };
    if let Some(parent) = out.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| CaptionsError::Write(format!("{}: {e}", parent.display())))?;
    }
    atomic::write(out, text.as_bytes())
        .map_err(|e| CaptionsError::Write(format!("{}: {e}", out.display())))?;
    Ok(cues.len())
}
