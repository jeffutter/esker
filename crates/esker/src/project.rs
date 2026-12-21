//! A video project on disk: `video.toml`, `scenes/<id>/narration.xml` and
//! `takes/<id>.words.json`, checked and joined into one `Video`.
//!
//! `Video::load` is the only entry point. It parses the three file formats, aligns the script
//! against the speech aligner's words, resolves every `<mark>` to a scene-local time, and
//! reports any failure as `path:line: message`. Cue times are milliseconds from the start of
//! their scene.
#![allow(
    dead_code,
    reason = "callers (takes, check, render wiring) arrive in later tickets"
)]

use std::collections::BTreeMap;
use std::fmt;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use similar::{Algorithm, DiffOp, capture_diff_slices};
use toml::Spanned;

pub type Ms = u64;

#[derive(Debug)]
pub struct ProjectError {
    pub file: PathBuf,
    pub line: usize,
    pub message: String,
}

/// A project that fails to load is bad input, not a finding.
impl belay_core::Categorize for ProjectError {
    fn category(&self) -> belay_core::Category {
        belay_core::Category::Invalid
    }
}

impl fmt::Display for ProjectError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}:{}: {}", self.file.display(), self.line, self.message)
    }
}

impl std::error::Error for ProjectError {}

pub(crate) fn err(file: &Path, line: usize, message: impl Into<String>) -> ProjectError {
    ProjectError {
        file: file.to_path_buf(),
        line,
        message: message.into(),
    }
}

/// `takes/*.words.json` and `takes/*.wav` files whose stem is not one of `scene_ids`, sorted.
/// Hidden files are skipped: a take being written has such a name (see `atomic`).
pub fn orphan_takes(dir: &Path, scene_ids: &[String]) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(dir.join("takes")) else {
        return Vec::new();
    };
    let mut orphans: Vec<PathBuf> = entries
        .filter_map(|e| e.ok())
        .filter_map(|e| {
            let name = e.file_name().into_string().ok()?;
            if name.starts_with('.') {
                return None;
            }
            let stem = name
                .strip_suffix(".words.json")
                .or_else(|| name.strip_suffix(".wav"))?;
            (!scene_ids.iter().any(|id| id == stem)).then(|| PathBuf::from("takes").join(&name))
        })
        .collect();
    orphans.sort();
    orphans
}

/// The warning text for one orphan take, shared by `check` and `voice`.
pub fn orphan_warning(take: &Path) -> String {
    let name = take
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or_default();
    let stem = name
        .strip_suffix(".words.json")
        .or_else(|| name.strip_suffix(".wav"))
        .unwrap_or(name);
    format!(
        "{} has no scene \"{stem}\" in video.toml (delete it)",
        take.display()
    )
}

#[derive(Debug)]
pub struct Video {
    pub title: String,
    pub size: [u32; 2],
    pub fps: u32,
    pub browser: Option<String>,
    pub voice: Option<String>,
    pub loudness_lufs: Option<f64>,
    pub speech_leveller: bool,
    /// The style named by `style` in video.toml, validated at load.
    #[allow(
        dead_code,
        reason = "later EXP-28 subtasks read it; this one loads and validates it"
    )]
    pub style: Option<crate::style::Style>,
    /// The declared tempo grid, when `[beats]` is present.
    pub beats: Option<Beats>,
    pub scenes: Vec<Scene>,
    pub music: Vec<Music>,
    pub effects: Vec<Effect>,
}

/// The tempo grid declared in `[beats]`. Beat `k` falls at `offset_ms + k * 60000 / bpm` on the
/// finished video's timeline.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Beats {
    pub bpm: f64,
    pub beats_per_bar: u32,
    pub offset_ms: Ms,
}

/// The `[beats]` grid as one scene sees it: times are scene-local and exact (not rounded to
/// ms), so a beat position is rounded once, after the offset, and never drifts by the scene's own
/// rounding to a frame. The same numbers go to the runtime as `/__beats.json`, whose `resolveAt`
/// repeats `BeatGrid::position`; keep the two in step.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct BeatGrid {
    /// The first beat at or after the scene's start (within half a frame), counted from it.
    pub first_beat_ms: f64,
    /// The first bar downbeat at or after that beat.
    pub first_downbeat_ms: f64,
    pub beat_ms: f64,
    pub beats_per_bar: u32,
}

impl Beats {
    fn beat_ms(&self) -> f64 {
        60_000.0 / self.bpm
    }

    /// Where beat `k` (0 is the beat at `offset_ms`) falls on the finished video's timeline.
    pub(crate) fn time_of(&self, k: f64) -> f64 {
        self.offset_ms as f64 + k * self.beat_ms()
    }

    /// The index of the first beat at or after `start_ms`. A beat within half a frame before the
    /// start counts as at the start. Beat durations and `beat:` positions both count from here.
    pub(crate) fn first_beat_from(&self, start_ms: Ms, fps: u32) -> f64 {
        let half_frame = 500.0 / f64::from(fps);
        ((start_ms as f64 - self.offset_ms as f64 - half_frame - 1.0) / self.beat_ms())
            .ceil()
            .max(0.0)
    }

    /// The grid seen from a scene that starts at `start_ms` of the finished video, counted from
    /// [`Self::first_beat_from`].
    pub fn grid_for(&self, start_ms: Ms, fps: u32) -> BeatGrid {
        let k = self.first_beat_from(start_ms, fps);
        let bar = f64::from(self.beats_per_bar);
        let j = (k / bar).ceil() * bar;
        BeatGrid {
            first_beat_ms: self.time_of(k) - start_ms as f64,
            first_downbeat_ms: self.time_of(j) - start_ms as f64,
            beat_ms: self.beat_ms(),
            beats_per_bar: self.beats_per_bar,
        }
    }
}

impl BeatGrid {
    /// `beat:3`, `bar:2` or `bar:2+0.1s`, 1-based: `None` when `at` is not that form, else the
    /// scene-local time in ms. `beat:1` is the grid's first beat, `bar:1` its first downbeat; a
    /// count may be fractional. One rounding, after the offset.
    pub fn position(&self, at: &str) -> Option<Result<Ms, String>> {
        let (unit, rest) = at
            .strip_prefix("beat:")
            .map(|r| ("beat", r))
            .or_else(|| at.strip_prefix("bar:").map(|r| ("bar", r)))?;
        let n_end = rest
            .find(|c: char| !(c.is_ascii_digit() || c == '.'))
            .unwrap_or(rest.len());
        let Some(n) = rest[..n_end].parse::<f64>().ok().filter(|n| *n >= 1.0) else {
            return Some(Err(format!(
                "\"{at}\" needs a count of 1 or more, such as \"{unit}:1\" or \"{unit}:2+0.1s\""
            )));
        };
        let tail = &rest[n_end..];
        let offset = match tail.chars().next() {
            None => 0,
            Some(c @ ('+' | '-')) => match parse_duration(&tail[1..]) {
                Some(d) if c == '+' => d,
                Some(d) => -d,
                None => {
                    return Some(Err(format!(
                        "\"{at}\": the offset after the count must be like +0.1s or -200ms"
                    )));
                }
            },
            Some(_) => {
                return Some(Err(format!(
                    "\"{at}\": expected {unit}:<count> with an optional +/- offset"
                )));
            }
        };
        let base = if unit == "beat" {
            self.first_beat_ms + (n - 1.0) * self.beat_ms
        } else {
            self.first_downbeat_ms + (n - 1.0) * f64::from(self.beats_per_bar) * self.beat_ms
        };
        // The first beat may fall up to half a frame before the scene starts (the scene's start
        // is a whole frame); it then counts as at the start. Later beats are never negative.
        let ms = (base.max(0.0) + offset as f64).round();
        Some(if ms < 0.0 {
            Err(format!("\"{at}\" is before the start of the scene"))
        } else {
            Ok(ms as Ms)
        })
    }
}

/// A scene's declared length: absolute, or in beats of the `[beats]` grid.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Length {
    Ms(Ms),
    /// A number of beats (a bar is already multiplied out by `beats_per_bar`).
    Beats(f64),
}

#[derive(Debug, Default)]
pub struct Music {
    pub file: String,
    pub gain_db: Option<f64>,
    /// Scene the bed starts in, when it has an `at`; None starts it with the video.
    pub scene: Option<String>,
    /// Scene-local start; 0 while `beat_at` is set (as on `Effect`).
    pub at_ms: Ms,
    pub beat_at: Option<String>,
    pub from_ms: Option<Ms>,
    pub to_ms: Option<Ms>,
    pub fade_in_ms: Option<Ms>,
    pub fade_out_ms: Option<Ms>,
}

#[derive(Debug)]
pub struct Effect {
    pub file: String,
    pub scene: String,
    /// Scene-local time the effect plays at; 0 while `beat_at` is set.
    pub at_ms: Ms,
    /// A `beat:`/`bar:` position (the part after `scene:`), resolved against the scene's beat
    /// grid when the audio plan is built, because the grid needs the scene's start.
    pub beat_at: Option<String>,
}

/// Length of a transition when the scene does not say.
pub const DEFAULT_TRANSITION_MS: u64 = 700;

/// Quiet after a scene's narration, before the next scene or the transition to it starts, when
/// the scene does not say (`tail_ms`).
pub const DEFAULT_TAIL_MS: u64 = 700;

#[derive(Debug)]
pub struct Scene {
    pub id: String,
    pub transition: Option<String>,
    /// Overlap with the previous scene; `DEFAULT_TRANSITION_MS` when absent.
    pub transition_ms: Option<Ms>,
    /// Quiet after its narration ends, before the next scene or the transition to it starts;
    /// `DEFAULT_TAIL_MS` when absent.
    pub tail_ms: Option<Ms>,
    /// The length the scene declared (`duration`), without the transition overlap. Required for a
    /// silent scene; for a narrated one it is a length the speech plus tail must fit in.
    pub duration: Option<Length>,
    /// `allow_bleed`: `esker layout` lists overlap and off-canvas findings for this scene in
    /// `allowed` instead of `findings`. Legibility findings still count.
    pub allow_bleed: bool,
    /// No narration: `duration` is set and narration.xml is missing or has no spoken words. It
    /// has no take, no voice and no captions.
    pub silent: bool,
    /// Spoken words in order, as captioned, with the aligner's times where it found them.
    pub words: Vec<Word>,
    /// Silences from `<break>`: `before_word` is the index of the word that follows.
    pub breaks: Vec<Break>,
    /// Cue name to scene-local start time.
    pub cues: BTreeMap<String, Ms>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Word {
    pub caption: String,
    pub start_ms: Option<Ms>,
    pub end_ms: Option<Ms>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Break {
    pub before_word: usize,
    pub ms: Ms,
}

impl Scene {
    /// Resolves `cue`, `cue+0.3s`, `cue-200ms`, `0.5s` or plain milliseconds to a scene-local
    /// time. Cue names may contain `-`; a trailing `-<duration>` is an offset only when it
    /// parses as one.
    pub fn resolve(&self, at: &str) -> Result<Ms, String> {
        self.resolve_with(at, None)
    }

    /// `resolve`, plus `beat:N` and `bar:N[+offset]` against `grid` (the scene's view of the
    /// `[beats]` grid). Mark names cannot contain `:`, so those forms never clash with a cue.
    pub fn resolve_with(&self, at: &str, grid: Option<&BeatGrid>) -> Result<Ms, String> {
        let at = at.trim();
        if at.starts_with("beat:") || at.starts_with("bar:") {
            return match grid {
                Some(g) => g.position(at).expect("prefix checked"),
                None => Err(format!(
                    "\"{at}\" needs a [beats] table (bpm = ...) in video.toml"
                )),
            };
        }
        if let Ok(ms) = at.parse::<Ms>() {
            return Ok(ms);
        }
        if let Some(ms) = parse_duration(at) {
            return Ok(ms as Ms);
        }
        if let Some(&ms) = self.cues.get(at) {
            return Ok(ms);
        }
        for (i, c) in at.char_indices().rev() {
            if (c == '+' || c == '-')
                && i > 0
                && let Some(offset) = parse_duration(&at[i + 1..])
                && let Some(&base) = self.cues.get(&at[..i])
            {
                let base = base as i64;
                let ms = if c == '+' {
                    base + offset
                } else {
                    base - offset
                };
                return u64::try_from(ms)
                    .map_err(|_| format!("\"{at}\" is before the start of scene \"{}\"", self.id));
            }
        }
        self.cue(at).map(|ms| ms as Ms)
    }

    fn cue(&self, name: &str) -> Result<Ms, String> {
        self.cues.get(name).copied().ok_or_else(|| {
            let known: Vec<&str> = self.cues.keys().map(String::as_str).collect();
            format!(
                "unknown cue \"{name}\" in scene \"{}\" (known: {})",
                self.id,
                if known.is_empty() {
                    "none".into()
                } else {
                    known.join(", ")
                }
            )
        })
    }
}

/// `1.5s` or `500ms` as whole milliseconds. Digits and `.` only, so cue names never parse.
fn parse_duration(s: &str) -> Option<i64> {
    let (num, scale) = match s.strip_suffix("ms") {
        Some(n) => (n, 1.0),
        None => (s.strip_suffix('s')?, 1000.0),
    };
    if num.is_empty() || !num.chars().all(|c| c.is_ascii_digit() || c == '.') {
        return None;
    }
    let v: f64 = num.parse().ok()?;
    Some((v * scale).round() as i64)
}

/// Lowercase alphanumeric runs, split again at letter/digit boundaries, so "XXH64" and
/// "xxh 64", "HTTP2" and "http two" line up token by token. This is the single place that
/// decides what counts as the same word.
pub fn tokens(s: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut kind = 0u8;
    for c in s.chars() {
        let k = if c.is_alphabetic() {
            1
        } else if c.is_numeric() {
            2
        } else {
            0
        };
        if (k == 0 || k != kind) && !cur.is_empty() {
            out.push(std::mem::take(&mut cur));
        }
        if k != 0 {
            cur.extend(c.to_lowercase());
        }
        kind = k;
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

// ---- video.toml ----

#[derive(Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct RawVideo {
    schema: u32,
    title: String,
    size: [u32; 2],
    fps: u32,
    browser: Option<String>,
    voice: Option<String>,
    /// Integrated loudness target in LUFS; the mix defaults to -18.
    loudness_lufs: Option<f64>,
    /// Even out loudness drift inside each narration take (default true). Turn it off for
    /// recorded takes. Every take is brought to one speech loudness either way.
    speech_leveller: Option<bool>,
    /// Name of a style: a directory `styles/<name>/` in the project or a built-in one.
    #[schemars(with = "Option<String>")]
    style: Option<Spanned<String>>,
    /// Type size of the style: "normal" (default) or "compact", for dense scenes. "compact"
    /// needs a style with a compact.css.
    #[schemars(with = "Option<crate::style::Density>")]
    density: Option<Spanned<crate::style::Density>>,
    /// Tempo grid for beat-aligned cuts. Scenes may then last "4 bars" or "2 beats".
    #[schemars(with = "Option<RawBeats>")]
    beats: Option<Spanned<RawBeats>>,
    #[serde(default)]
    scene: Vec<RawScene>,
    #[serde(default)]
    music: Vec<RawMusic>,
    #[serde(default)]
    effect: Vec<RawEffect>,
}

/// A constant tempo, declared rather than detected. Beat `k` falls at `offset_ms + k * 60000 /
/// bpm` on the finished video's timeline, independent of how a music file is trimmed.
#[derive(Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct RawBeats {
    /// Beats per minute, above 0 and at most 1000. It may be fractional, such as 127.5.
    #[schemars(with = "f64")]
    bpm: Spanned<f64>,
    /// Beats in a bar (default 4), so "2 bars" lasts 2 * beats_per_bar beats. At least 1.
    #[schemars(with = "Option<u32>")]
    beats_per_bar: Option<Spanned<u32>>,
    /// Milliseconds into the finished video at which bar 1 beat 1 falls (default 0).
    offset_ms: Option<u64>,
}

#[derive(Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct RawScene {
    #[schemars(with = "String")]
    id: Spanned<String>,
    /// How this scene comes in. "crossfade" (a calm blend), "wipe" (a hard edge sweeps left to right), "flash" (dip to white, for an emphatic beat), "whip" (a fast sideways slide with motion blur, for quick pacing), or "zoom" (push into the old scene and land in the new one). Leave it out for a hard cut (there is no
    /// "cut" value). Not allowed on the first scene.
    transition: Option<String>,
    /// Length of the transition in milliseconds, rounded to whole frames (default 700). Needs
    /// `transition`.
    transition_ms: Option<u64>,
    /// Milliseconds the scene lasts after its narration ends (default 700), for a last animation.
    tail_ms: Option<u64>,
    /// How long the scene lasts, as "2s" or "1500ms", or with a `[beats]` table as "4 bars" or
    /// "2 beats" (excluding the transition into the next scene). With it, a scene whose narration.xml is missing or has no spoken words is a silent
    /// scene: no narration, no take, no captions. A narrated scene with `duration` must have room
    /// for its take plus the tail, or the load fails; speech is never cut.
    duration: Option<String>,
    /// Allows deliberate bleed and stacking in this scene (default false). `esker layout` and
    /// `esker review` then list text-text, text-media, stroke-text, off-canvas and
    /// overflowing-text findings in `allowed` instead of `findings`, so they do not fail. The
    /// legibility findings small-text, low-contrast, clipped-text and clipped-shape still fail.
    /// Prefer it to `data-overlap-ok` on a whole scene, which silences every kind of finding.
    allow_bleed: Option<bool>,
}

#[derive(Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct RawMusic {
    /// Audio file, relative to the project directory. It loops to the video length, fades in
    /// over 0.5 s and out over the last 1 s, and ducks under narration.
    #[schemars(with = "String")]
    file: Spanned<String>,
    /// Level in dB relative to the narration level (default 0).
    gain_db: Option<f64>,
    /// Where the bed starts, in the same "scene:cue+offset" form as an effect's `at` (for
    /// example "intro:beat:3"). Default: the start of the video. A bed with no `to_ms` runs
    /// from there to the end of the video.
    #[schemars(with = "Option<String>")]
    at: Option<Spanned<String>>,
    /// Where in the file the played part starts, in milliseconds (default 0). Must be inside
    /// the file; checked for WAV files only.
    from_ms: Option<u64>,
    /// Where in the file the played part ends, in milliseconds. With it the part plays once
    /// and the bed ends; it must be after from_ms. Without it the bed loops to the end of the
    /// video (from from_ms when that is set).
    to_ms: Option<u64>,
    /// Fade-in length in milliseconds (default 500).
    fade_in_ms: Option<u64>,
    /// Fade-out length in milliseconds (default 1000, only when the bed is heard for 2 s or
    /// more). A bed cut off by the end of the video fades out there. fade_in_ms plus
    /// fade_out_ms must fit in what is heard in the video. To crossfade two
    /// beds, overlap their windows and give the first a fade_out_ms and the second a
    /// fade_in_ms.
    fade_out_ms: Option<u64>,
}

#[derive(Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct RawEffect {
    /// Sound file, relative to the project directory.
    file: String,
    /// Where the effect starts, as "scene:cue+offset": a scene id, `:`, then a time inside that
    /// scene (a cue, `cue+0.3s`, `cue-200ms`, `1.5s`, `500ms`, plain milliseconds, or with a
    /// `[beats]` table `beat:3`, `bar:2` or `bar:2+0.1s`, counted from 1 from the scene's first
    /// beat or bar). Examples: "intro:subtitle+0.3s", "intro:beat:3".
    #[schemars(with = "String")]
    at: Spanned<String>,
}

/// `takes/<id>.words.json`: what the aligner heard, and the hashes of what produced it
/// (see `voice` for what they cover).
#[derive(Debug, Serialize, Deserialize, schemars::JsonSchema)]
pub struct Take {
    pub text_hash: String,
    pub voice_hash: String,
    pub words: Vec<TakeWord>,
}

#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
pub struct TakeWord {
    pub word: String,
    pub start_ms: Ms,
    pub end_ms: Ms,
}

fn line_at(src: &str, offset: usize) -> usize {
    src[..offset.min(src.len())].matches('\n').count() + 1
}

/// Parses and checks `video.toml`, returning it with its source text and path.
fn read_video_toml(dir: &Path) -> Result<(RawVideo, String, PathBuf), ProjectError> {
    let toml_path = dir.join("video.toml");
    let src = std::fs::read_to_string(&toml_path)
        .map_err(|e| err(&toml_path, 1, format!("cannot read: {e}")))?;
    let raw: RawVideo = toml::from_str(&src).map_err(|e| {
        let line = e.span().map_or(1, |s| line_at(&src, s.start));
        err(&toml_path, line, e.message().to_string())
    })?;
    if raw.schema != 1 {
        return Err(err(
            &toml_path,
            1,
            format!("unsupported schema {}", raw.schema),
        ));
    }
    if raw.size[0] == 0 || raw.size[1] == 0 || raw.fps == 0 {
        return Err(err(&toml_path, 1, "size and fps must be positive"));
    }
    // Scene ids name directories and files, so they are checked here for every reader.
    let mut seen: Vec<&str> = Vec::new();
    for rs in &raw.scene {
        let id = rs.id.get_ref().as_str();
        let line = line_at(&src, rs.id.span().start);
        if id.is_empty()
            || !id
                .chars()
                .all(|c| c.is_alphanumeric() || c == '-' || c == '_')
        {
            return Err(err(&toml_path, line, format!("invalid scene id \"{id}\"")));
        }
        if id == "lib" {
            return Err(err(
                &toml_path,
                line,
                "scene id \"lib\" is reserved for the project's shared lib/ directory",
            ));
        }
        if seen.contains(&id) {
            return Err(err(
                &toml_path,
                line,
                format!("duplicate scene id \"{id}\""),
            ));
        }
        seen.push(id);
    }
    Ok((raw, src, toml_path))
}

/// One piece of speech: the text between `<break>`s, and the silence that precedes it.
#[derive(Debug, Clone, PartialEq)]
pub struct Segment {
    pub pause_before_ms: Ms,
    /// The spoken text (`<sub>` aliases, not captions), words joined by single spaces.
    pub text: String,
}

#[derive(Debug)]
pub struct SceneScript {
    pub id: String,
    /// In order, never empty-texted. A trailing `<break>` has no audio to follow it and is dropped.
    pub segments: Vec<Segment>,
}

/// What a voice provider needs: the voice name and each scene's speech, read without takes so
/// that it works before any take exists.
#[derive(Debug)]
pub struct Script {
    pub voice: Option<String>,
    pub scenes: Vec<SceneScript>,
    /// Ids of the scenes with no speech, in `video.toml` order.
    pub silent: Vec<String>,
}

/// The spoken text of a narration as segments: words between `<break>`s, each with the pause
/// before it.
fn narration_segments(narration: &Narration) -> Vec<Segment> {
    let mut segments: Vec<Segment> = Vec::new();
    let mut pause: Ms = 0;
    let mut words: Vec<&str> = Vec::new();
    let mut breaks = narration.breaks.iter().peekable();
    for (i, w) in narration.words.iter().enumerate() {
        while let Some(b) = breaks.next_if(|b| b.before_word <= i) {
            if !words.is_empty() {
                segments.push(Segment {
                    pause_before_ms: std::mem::take(&mut pause),
                    text: words.join(" "),
                });
                words.clear();
            }
            pause += b.ms;
        }
        words.push(&w.spoken);
    }
    if !words.is_empty() {
        segments.push(Segment {
            pause_before_ms: pause,
            text: words.join(" "),
        });
    }
    segments
}

/// Hash both hashes of a placeholder take carry; `voice` never treats it as fresh.
const PLACEHOLDER_HASH: &str = "placeholder";
/// Length given to each placeholder word.
const PLACEHOLDER_WORD_MS: Ms = 300;

/// The take a scene plays with before `esker voice` has made a real one: its words evenly spaced,
/// `pause_before_ms` honoured. `init` writes it out; `load_scene` builds it in memory for a
/// scene with no take files.
pub fn placeholder_take(segments: &[Segment]) -> Take {
    let mut at: Ms = 0;
    let mut words = Vec::new();
    for seg in segments {
        at += seg.pause_before_ms;
        for w in seg.text.split_whitespace() {
            words.push(TakeWord {
                word: w.to_string(),
                start_ms: at,
                end_ms: at + PLACEHOLDER_WORD_MS,
            });
            at += PLACEHOLDER_WORD_MS;
        }
    }
    Take {
        text_hash: PLACEHOLDER_HASH.into(),
        voice_hash: PLACEHOLDER_HASH.into(),
        words,
    }
}

impl Script {
    pub fn load(dir: &Path) -> Result<Script, ProjectError> {
        let (raw, src, toml_path) = read_video_toml(dir)?;
        let beats = load_beats(&raw, &src, &toml_path)?;
        let mut scenes = Vec::new();
        let mut silent = Vec::new();
        for rs in &raw.scene {
            let id = rs.id.get_ref().as_str();
            let line = line_at(&src, rs.id.span().start);
            let duration = scene_duration(rs, beats.as_ref(), &src, &toml_path)?;
            let Some((narration, xml_path)) =
                read_scene_narration(dir, id, duration.is_some(), &toml_path, line)?
            else {
                silent.push(id.to_string());
                continue;
            };
            let segments = narration_segments(&narration);
            if segments.is_empty() {
                return Err(err(&xml_path, 1, "narration has no spoken words"));
            }
            scenes.push(SceneScript {
                id: id.to_string(),
                segments,
            });
        }
        Ok(Script {
            voice: raw.voice,
            scenes,
            silent,
        })
    }
}

#[cfg(test)]
thread_local! {
    /// `Video::load` calls on this thread, for tests of how often a path loads.
    pub(crate) static LOADS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

impl Video {
    /// The style named in `video.toml`, resolved and validated, without loading scenes or takes.
    /// Scene pages use this so styling does not depend on narration being ready.
    pub fn load_style(dir: &Path) -> Result<Option<crate::style::Style>, ProjectError> {
        let (raw, src, toml_path) = read_video_toml(dir)?;
        resolve_style(dir, &raw, &src, &toml_path)
    }

    pub fn load(dir: &Path) -> Result<Video, ProjectError> {
        #[cfg(test)]
        LOADS.set(LOADS.get() + 1);
        let (raw, src, toml_path) = read_video_toml(dir)?;
        // Fail at load, not at first use, on a malformed project shape.
        crate::shapes::load_project(dir)?;

        let beats = load_beats(&raw, &src, &toml_path)?;
        let mut scenes: Vec<Scene> = Vec::new();
        for rs in &raw.scene {
            let id = rs.id.get_ref().as_str();
            let line = line_at(&src, rs.id.span().start);
            let duration = scene_duration(rs, beats.as_ref(), &src, &toml_path)?;
            let mut scene = load_scene(dir, id, duration.is_some(), &toml_path, line)?;
            if scene.silent && rs.tail_ms.is_some() {
                return Err(err(
                    &toml_path,
                    line,
                    format!(
                        "scene {id}: tail_ms on a silent scene (it has no speech to follow; use duration)"
                    ),
                ));
            }
            scene.duration = duration;
            scene.allow_bleed = rs.allow_bleed.unwrap_or(false);
            if let Some(name) = &rs.transition {
                let line = line_at(&src, rs.id.span().start);
                if crate::transition::Kind::parse(name).is_none() {
                    return Err(err(
                        &toml_path,
                        line,
                        format!(
                            "scene {id}: {}",
                            crate::transition::Kind::unknown_message(name)
                        ),
                    ));
                }
            } else if rs.transition_ms.is_some() {
                return Err(err(
                    &toml_path,
                    line,
                    format!("scene {id}: transition_ms without a transition"),
                ));
            }
            scene.transition = rs.transition.clone();
            scene.transition_ms = rs.transition_ms;
            scene.tail_ms = rs.tail_ms;
            scenes.push(scene);
        }

        let style = resolve_style(dir, &raw, &src, &toml_path)?;

        // A beat position needs the scene's start, known only once takes are measured, so here
        // only its syntax is checked and it is resolved when the plan is built. The grid used
        // puts every beat far from the start, so a negative offset is not judged against a
        // start of 0 (a scene's real first beat may be well after its start).
        let check_grid = beats.as_ref().map(|b| BeatGrid {
            first_beat_ms: 1e9,
            first_downbeat_ms: 1e9,
            beat_ms: 60_000.0 / b.bpm,
            beats_per_bar: b.beats_per_bar,
        });
        let parse_at = |what: &str,
                        at: &Spanned<String>|
         -> Result<(String, Ms, Option<String>), ProjectError> {
            let line = line_at(&src, at.span().start);
            let at = at.get_ref();
            let Some((scene_id, rest)) = at.split_once(':') else {
                return Err(err(
                    &toml_path,
                    line,
                    format!("{what} at \"{at}\" must be scene:cue"),
                ));
            };
            let scene = scenes
                .iter()
                .find(|s| s.id == scene_id)
                .ok_or_else(|| err(&toml_path, line, format!("unknown scene \"{scene_id}\"")))?;
            let rest = rest.trim();
            let beat_at =
                (rest.starts_with("beat:") || rest.starts_with("bar:")).then(|| rest.to_string());
            let at_ms = scene
                .resolve_with(rest, check_grid.as_ref())
                .map_err(|m| err(&toml_path, line, m))?;
            Ok((
                scene_id.to_string(),
                if beat_at.is_some() { 0 } else { at_ms },
                beat_at,
            ))
        };

        let mut effects = Vec::new();
        for e in &raw.effect {
            let (scene, at_ms, beat_at) = parse_at("effect", &e.at)?;
            effects.push(Effect {
                file: e.file.clone(),
                scene,
                at_ms,
                beat_at,
            });
        }

        let mut music = Vec::new();
        for m in &raw.music {
            let line = line_at(&src, m.file.span().start);
            let file = m.file.get_ref();
            crate::mix::check_bed_part(
                file,
                m.from_ms.unwrap_or(0),
                m.to_ms,
                m.fade_in_ms,
                m.fade_out_ms,
                None,
            )
            .map_err(|msg| err(&toml_path, line, msg))?;
            let (scene, at_ms, beat_at) = match &m.at {
                Some(at) => {
                    let (s, a, b) = parse_at("music", at)?;
                    (Some(s), a, b)
                }
                None => (None, 0, None),
            };
            music.push(Music {
                file: file.clone(),
                gain_db: m.gain_db,
                scene,
                at_ms,
                beat_at,
                from_ms: m.from_ms,
                to_ms: m.to_ms,
                fade_in_ms: m.fade_in_ms,
                fade_out_ms: m.fade_out_ms,
            });
        }

        Ok(Video {
            title: raw.title,
            size: raw.size,
            fps: raw.fps,
            browser: raw.browser,
            loudness_lufs: raw.loudness_lufs,
            speech_leveller: raw.speech_leveller.unwrap_or(true),
            voice: raw.voice,
            style,
            beats,
            scenes,
            music,
            effects,
        })
    }
}

/// The style `video.toml` names, at the density it asks for.
fn resolve_style(
    dir: &Path,
    raw: &RawVideo,
    src: &str,
    toml_path: &Path,
) -> Result<Option<crate::style::Style>, ProjectError> {
    let density = raw
        .density
        .as_ref()
        .map(|d| *d.get_ref())
        .unwrap_or_default();
    let Some(name) = &raw.style else {
        return match &raw.density {
            Some(d) if density == crate::style::Density::Compact => Err(err(
                toml_path,
                line_at(src, d.span().start),
                "density = \"compact\" needs a style; add `style = \"paper\"` or remove density",
            )),
            _ => Ok(None),
        };
    };
    let line = line_at(src, name.span().start);
    crate::style::Style::resolve(dir, name.get_ref(), density)
        .map(Some)
        .map_err(|e| err(toml_path, line, e.message))
}

/// `[beats]`, validated, or `None` when absent. Errors name the offending line.
fn load_beats(raw: &RawVideo, src: &str, toml_path: &Path) -> Result<Option<Beats>, ProjectError> {
    let Some(table) = &raw.beats else {
        return Ok(None);
    };
    let t = table.get_ref();
    let bpm = *t.bpm.get_ref();
    let line = line_at(src, t.bpm.span().start);
    if !bpm.is_finite() || bpm <= 0.0 || bpm > 1000.0 {
        return Err(err(
            toml_path,
            line,
            format!("[beats] bpm = {bpm} must be above 0 and at most 1000"),
        ));
    }
    let beats_per_bar = match &t.beats_per_bar {
        Some(b) if *b.get_ref() == 0 => {
            return Err(err(
                toml_path,
                line_at(src, b.span().start),
                "[beats] beats_per_bar must be at least 1",
            ));
        }
        Some(b) => *b.get_ref(),
        None => 4,
    };
    Ok(Some(Beats {
        bpm,
        beats_per_bar,
        offset_ms: t.offset_ms.unwrap_or(0),
    }))
}

/// "<n> bar(s)" or "<n> beat(s)" as a number of beats; `None` when the text is not that form.
fn parse_beat_length(text: &str, beats_per_bar: u32) -> Option<f64> {
    let text = text.trim();
    let at = text.find(|c: char| c.is_alphabetic())?;
    let (num, unit) = text.split_at(at);
    let n: f64 = num.trim().parse().ok()?;
    let per = match unit.trim() {
        "beat" | "beats" => 1.0,
        "bar" | "bars" => f64::from(beats_per_bar),
        _ => return None,
    };
    Some(n * per)
}

/// `duration` of a scene. The one place its text is parsed.
fn scene_duration(
    rs: &RawScene,
    beats: Option<&Beats>,
    src: &str,
    toml_path: &Path,
) -> Result<Option<Length>, ProjectError> {
    let Some(text) = &rs.duration else {
        return Ok(None);
    };
    let line = line_at(src, rs.id.span().start);
    let id = rs.id.get_ref();
    if parse_beat_length(text, 1).is_some() {
        let Some(b) = beats else {
            return Err(err(
                toml_path,
                line,
                format!(
                    "scene {id}: duration \"{text}\" needs a [beats] table (bpm = ...) in video.toml"
                ),
            ));
        };
        return match parse_beat_length(text, b.beats_per_bar) {
            Some(n) if n.is_finite() && n > 0.0 => Ok(Some(Length::Beats(n))),
            _ => Err(err(
                toml_path,
                line,
                format!(
                    "scene {id}: duration \"{text}\" must be a positive length like \"4 bars\" or \"2 beats\""
                ),
            )),
        };
    }
    match parse_duration(text.trim()) {
        Some(ms) if ms > 0 => Ok(Some(Length::Ms(ms as Ms))),
        _ => Err(err(
            toml_path,
            line,
            format!(
                "scene {id}: duration \"{text}\" must be a positive length like \"2s\", \"1500ms\", \"4 bars\" or \"2 beats\""
            ),
        )),
    }
}

/// A scene's narration, or `None` for a silent scene: one that declared a `duration` and has no
/// narration.xml or none with spoken words. Without a `duration` both stay errors, so silence is
/// always explicit.
fn read_scene_narration(
    dir: &Path,
    id: &str,
    has_duration: bool,
    toml_path: &Path,
    toml_line: usize,
) -> Result<Option<(Narration, PathBuf)>, ProjectError> {
    if has_duration && !dir.join("scenes").join(id).join("narration.xml").is_file() {
        return Ok(None);
    }
    let (narration, xml_path) = read_narration(dir, id, toml_path, toml_line)?;
    if has_duration && narration.words.is_empty() {
        return Ok(None);
    }
    Ok(Some((narration, xml_path)))
}

fn read_narration(
    dir: &Path,
    id: &str,
    toml_path: &Path,
    toml_line: usize,
) -> Result<(Narration, PathBuf), ProjectError> {
    let xml_path = dir.join("scenes").join(id).join("narration.xml");
    let xml = std::fs::read_to_string(&xml_path).map_err(|e| {
        err(
            toml_path,
            toml_line,
            format!("scene \"{id}\": cannot read {}: {e}", xml_path.display()),
        )
    })?;
    Ok((parse_narration(&xml, &xml_path)?, xml_path))
}

pub fn take_words_path(dir: &Path, id: &str) -> PathBuf {
    dir.join("takes").join(format!("{id}.words.json"))
}

pub fn take_audio_path(dir: &Path, id: &str) -> PathBuf {
    dir.join("takes").join(format!("{id}.wav"))
}

fn load_scene(
    dir: &Path,
    id: &str,
    has_duration: bool,
    toml_path: &Path,
    toml_line: usize,
) -> Result<Scene, ProjectError> {
    let Some((narration, xml_path)) =
        read_scene_narration(dir, id, has_duration, toml_path, toml_line)?
    else {
        return Ok(Scene {
            id: id.to_string(),
            transition: None,
            transition_ms: None,
            tail_ms: None,
            duration: None,
            allow_bleed: false,
            silent: true,
            words: Vec::new(),
            breaks: Vec::new(),
            cues: BTreeMap::new(),
        });
    };

    let take_path = take_words_path(dir, id);
    let take: Take = match std::fs::read_to_string(&take_path) {
        Ok(src) => serde_json::from_str(&src)
            .map_err(|e| err(&take_path, e.line().max(1), e.to_string()))?,
        // No take at all (a scene added by hand, before any voice run) plays as a placeholder.
        // A wav without its words.json is a broken take and stays an error.
        Err(e)
            if e.kind() == std::io::ErrorKind::NotFound && !take_audio_path(dir, id).is_file() =>
        {
            placeholder_take(&narration_segments(&narration))
        }
        Err(e) => return Err(err(&take_path, 1, format!("cannot read: {e}"))),
    };
    if let Some(w) = take.words.iter().find(|w| w.end_ms < w.start_ms) {
        return Err(err(
            &take_path,
            1,
            format!("word \"{}\" ends before it starts", w.word),
        ));
    }

    // Flatten both sides to tokens; a script word owns the token range it expands to.
    let mut script: Vec<String> = Vec::new();
    let mut ranges: Vec<(usize, usize)> = Vec::new();
    for w in &narration.words {
        let a = script.len();
        script.extend(tokens(&w.spoken));
        ranges.push((a, script.len()));
    }
    let mut heard: Vec<String> = Vec::new();
    let mut heard_time: Vec<(Ms, Ms)> = Vec::new();
    for w in &take.words {
        for t in tokens(&w.word) {
            heard.push(t);
            heard_time.push((w.start_ms, w.end_ms));
        }
    }
    let mapped = align(&script, &heard, &heard_time);

    let mut cues = BTreeMap::new();
    for m in &narration.marks {
        let (a, b) = ranges[m.word];
        let start = mapped
            .get(a)
            .filter(|_| a < b)
            .copied()
            .flatten()
            .map(|t| t.0);
        let Some(start) = start else {
            return Err(err(
                &xml_path,
                m.line,
                format!(
                    "mark \"{}\": word \"{}\" (line {}) not found in {}; the take does not match narration.xml, run `esker voice <dir>`",
                    m.name,
                    narration.words[m.word].caption,
                    narration.words[m.word].line,
                    take_path.display()
                ),
            ));
        };
        cues.insert(m.name.clone(), start);
    }

    let words = narration
        .words
        .iter()
        .zip(&ranges)
        .map(|(w, &(a, b))| Word {
            caption: w.caption.clone(),
            start_ms: mapped[a..b].iter().flatten().next().map(|t| t.0),
            end_ms: mapped[a..b].iter().flatten().next_back().map(|t| t.1),
        })
        .collect();

    Ok(Scene {
        id: id.to_string(),
        transition: None,
        transition_ms: None,
        tail_ms: None,
        duration: None,
        allow_bleed: false,
        silent: false,
        words,
        breaks: narration.breaks,
        cues,
    })
}

/// Maps each script token to the aligner time of the token it matches. Equal runs map one to
/// one. A replaced run of equal length maps pairwise ("3" heard as "three"); a replaced run of
/// different length maps only its first script token, spanning the whole heard run.
fn align(script: &[String], heard: &[String], heard_time: &[(Ms, Ms)]) -> Vec<Option<(Ms, Ms)>> {
    let mut out = vec![None; script.len()];
    for op in capture_diff_slices(Algorithm::Myers, script, heard) {
        match op {
            DiffOp::Equal {
                old_index,
                new_index,
                len,
            } => {
                for i in 0..len {
                    out[old_index + i] = Some(heard_time[new_index + i]);
                }
            }
            DiffOp::Replace {
                old_index,
                old_len,
                new_index,
                new_len,
            } => {
                if old_len == new_len {
                    for i in 0..old_len {
                        out[old_index + i] = Some(heard_time[new_index + i]);
                    }
                } else {
                    out[old_index] = Some((
                        heard_time[new_index].0,
                        heard_time[new_index + new_len - 1].1,
                    ));
                }
            }
            DiffOp::Delete { .. } | DiffOp::Insert { .. } => {}
        }
    }
    out
}

// ---- narration.xml ----

struct ScriptWord {
    caption: String,
    spoken: String,
    line: usize,
}

struct Mark {
    name: String,
    /// Index of the script word the mark precedes.
    word: usize,
    line: usize,
}

struct Narration {
    words: Vec<ScriptWord>,
    marks: Vec<Mark>,
    breaks: Vec<Break>,
}

fn parse_narration(src: &str, path: &Path) -> Result<Narration, ProjectError> {
    let doc = roxmltree::Document::parse(src)
        .map_err(|e| err(path, e.pos().row as usize, e.to_string()))?;
    let line_of = |n: roxmltree::Node| doc.text_pos_at(n.range().start).row as usize;
    let root = doc.root_element();
    if root.tag_name().name() != "speak" {
        return Err(err(path, line_of(root), "root element must be <speak>"));
    }
    if let Some(a) = root.attributes().next() {
        return Err(err(
            path,
            line_of(root),
            format!("<speak> has unsupported attribute \"{}\"", a.name()),
        ));
    }

    let mut out = Narration {
        words: Vec::new(),
        marks: Vec::new(),
        breaks: Vec::new(),
    };
    for node in root.children() {
        let line = line_of(node);
        if node.is_text() {
            let text = node.text().unwrap_or("");
            let mut offset = 0;
            for piece in text.split_inclusive(char::is_whitespace) {
                let word = piece.trim();
                if !word.is_empty() && !tokens(word).is_empty() {
                    let nl = text[..offset].matches('\n').count();
                    out.words.push(ScriptWord {
                        caption: word.into(),
                        spoken: word.into(),
                        line: line + nl,
                    });
                }
                offset += piece.len();
            }
        } else if node.is_element() {
            let name = node.tag_name().name();
            let allowed: &[&str] = match name {
                "mark" => &["name"],
                "sub" => &["alias"],
                "break" => &["time"],
                _ => {
                    return Err(err(
                        path,
                        line,
                        format!("unsupported element <{name}> (allowed: mark, sub, break)"),
                    ));
                }
            };
            if let Some(a) = node.attributes().find(|a| !allowed.contains(&a.name())) {
                return Err(err(
                    path,
                    line,
                    format!("<{name}> has unsupported attribute \"{}\"", a.name()),
                ));
            }
            let attr = |n: &str| node.attribute(n).map(str::trim).filter(|v| !v.is_empty());
            match name {
                "mark" => {
                    let mark =
                        attr("name").ok_or_else(|| err(path, line, "<mark> needs a name"))?;
                    if node.has_children() {
                        return Err(err(path, line, "<mark> must be empty"));
                    }
                    if mark.chars().any(|c| c.is_whitespace() || c == ':') {
                        return Err(err(
                            path,
                            line,
                            format!("mark name \"{mark}\" must not contain spaces or ':'"),
                        ));
                    }
                    if out.marks.iter().any(|m| m.name == mark) {
                        return Err(err(path, line, format!("duplicate mark \"{mark}\"")));
                    }
                    out.marks.push(Mark {
                        name: mark.into(),
                        word: out.words.len(),
                        line,
                    });
                }
                "sub" => {
                    let alias =
                        attr("alias").ok_or_else(|| err(path, line, "<sub> needs an alias"))?;
                    if node.children().any(|c| !c.is_text()) {
                        return Err(err(path, line, "<sub> may contain only text"));
                    }
                    let caption = node
                        .text()
                        .unwrap_or("")
                        .split_whitespace()
                        .collect::<Vec<_>>()
                        .join(" ");
                    if caption.is_empty() {
                        return Err(err(path, line, "<sub> needs text to caption"));
                    }
                    out.words.push(ScriptWord {
                        caption,
                        spoken: alias.into(),
                        line,
                    });
                }
                _ => {
                    let time =
                        attr("time").ok_or_else(|| err(path, line, "<break> needs a time"))?;
                    if node.has_children() {
                        return Err(err(path, line, "<break> must be empty"));
                    }
                    let ms = parse_duration(time).ok_or_else(|| {
                        err(
                            path,
                            line,
                            format!("break time \"{time}\" must look like 1.5s or 500ms"),
                        )
                    })?;
                    out.breaks.push(Break {
                        before_word: out.words.len(),
                        ms: ms as Ms,
                    });
                }
            }
        }
    }
    if let Some(m) = out.marks.iter().find(|m| m.word >= out.words.len()) {
        return Err(err(
            path,
            m.line,
            format!("mark \"{}\" has no word after it", m.name),
        ));
    }
    Ok(out)
}
