mod atomic;
#[cfg(test)]
mod atomic_tests;
#[cfg(test)]
mod beats_tests;
mod cache;
#[cfg(test)]
#[allow(
    clippy::disallowed_methods,
    clippy::disallowed_macros,
    reason = "tests gate on ESKER_BROWSER/ffmpeg from the environment and report skips on stderr; there is no adapter in test code"
)]
mod cache_tests;
mod captions;
#[cfg(test)]
mod captions_tests;
mod check;
#[cfg(test)]
mod check_tests;
mod comments;
#[cfg(test)]
mod comments_tests;
mod contract;
mod doctor;
mod init;
#[cfg(test)]
mod init_tests;
mod install;
#[cfg(test)]
mod kit_tests;
mod launch;
mod layout;
mod mix;
#[cfg(test)]
#[allow(
    clippy::disallowed_methods,
    clippy::disallowed_macros,
    reason = "tests gate on ESKER_BROWSER/ffmpeg from the environment and report skips on stderr; there is no adapter in test code"
)]
mod mix_tests;
#[cfg(test)]
mod paths_tests;
mod preview;
mod preview_mix;
#[cfg(test)]
mod preview_tests;
mod profile;
#[cfg(test)]
mod profile_tests;
mod project;
#[cfg(test)]
mod project_tests;
#[cfg(test)]
mod project_timing_tests;
mod render;
#[cfg(test)]
#[allow(
    clippy::disallowed_methods,
    clippy::disallowed_macros,
    reason = "tests gate on ESKER_BROWSER/ffmpeg from the environment and report skips on stderr; there is no adapter in test code"
)]
mod render_tests;
mod results;
#[cfg(test)]
#[allow(
    clippy::disallowed_methods,
    clippy::disallowed_macros,
    reason = "tests gate on ESKER_BROWSER/ffmpeg from the environment and report skips on stderr; there is no adapter in test code"
)]
mod runtime_tests;
mod shapes;
mod sheet;
#[cfg(test)]
mod skill_tests;
mod speech;
#[cfg(test)]
#[allow(
    clippy::disallowed_methods,
    clippy::disallowed_macros,
    reason = "tests gate on ESKER_BROWSER/ffmpeg from the environment and report skips on stderr; there is no adapter in test code"
)]
mod speech_tests;
mod stage;
mod still;
mod strip;
mod style;
#[cfg(test)]
mod style_tests;
mod transition;
#[cfg(test)]
mod transition_tests;
mod typecheck;
mod verify;
#[cfg(test)]
#[allow(
    clippy::disallowed_methods,
    clippy::disallowed_macros,
    reason = "tests gate on ESKER_BROWSER/ffmpeg from the environment and report skips on stderr; there is no adapter in test code"
)]
mod verify_tests;
mod voice;
#[cfg(test)]
#[allow(
    clippy::disallowed_methods,
    clippy::disallowed_macros,
    reason = "tests gate on ESKER_BROWSER/ffmpeg from the environment and report skips on stderr; there is no adapter in test code"
)]
mod voice_http_tests;
#[cfg(test)]
#[allow(
    clippy::disallowed_methods,
    clippy::disallowed_macros,
    reason = "tests gate on ESKER_BROWSER/ffmpeg from the environment and report skips on stderr; there is no adapter in test code"
)]
mod voice_tests;

use std::io;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use belay_cli::{
    Cli, CliError, Completions, Parsed, Shell, args_from_process, env_from_process, run_async,
};
use belay_core::{Categorize, Category, RawText, Specs, ToolInfo, Warning};
use belay_skill::Skill;
use clap::{CommandFactory, Parser, Subcommand};
use serde::Serialize;
use thiserror::Error;

use results::{Output, ReviewOutput};

pub(crate) const TOOL: ToolInfo = ToolInfo {
    name: "esker",
    env_prefix: "ESKER",
    human_role: None,
    version: env!("CARGO_PKG_VERSION"),
};

belay_cli::global_args!("ESKER");

/// Narrated, timed, animated videos.
#[derive(Parser)]
#[command(name = "esker", version)]
struct Root {
    #[command(flatten)]
    global: GlobalArgs,
    #[command(subcommand)]
    command: Option<Command>,
}

impl Parsed for Root {
    fn globals(&self) -> belay_cli::Globals {
        self.global.values()
    }
}

#[derive(Subcommand, belay_core::Specs)]
enum Command {
    /// Print the agent skill, or check an installed copy.
    #[belay(local, needs_dir, hidden_from_skill)]
    Skill {
        /// Compare this file with the skill instead of printing it.
        #[arg(long, value_name = "PATH")]
        check: Option<PathBuf>,
    },
    /// Print the completions of this tool for a shell.
    #[belay(local, hidden_from_skill)]
    Completions {
        /// The shell to complete for.
        #[arg(value_enum)]
        shell: Shell,
    },
    /// Write a new project into a directory, refusing to overwrite any file.
    #[belay(writes)]
    Init {
        /// The directory to create.
        dir: PathBuf,
        /// Write one empty scene instead of the three sample scenes.
        #[arg(long)]
        blank: bool,
    },
    /// Report whether ffmpeg, a browser that launches and a TypeScript checker are available.
    #[belay(local)]
    Doctor {
        /// Download the pinned browser into the user cache if none is available.
        #[arg(long)]
        install: bool,
    },
    /// Render a project to an MP4 (or a PNG sequence with --frames).
    #[belay(writes)]
    Render {
        /// The project directory or its video.toml (durations, narration and transitions come
        /// from the takes), or a hand-written timing TOML file.
        timing: PathBuf,
        /// MP4 to write; missing directories are created (default: out/video.mp4 in the project,
        /// or the timing file with an .mp4 extension).
        #[arg(long, conflicts_with = "frames")]
        out: Option<PathBuf>,
        /// Write numbered PNGs into this directory instead of an MP4.
        #[arg(long)]
        frames: Option<PathBuf>,
        /// Browser processes rendering in parallel.
        #[arg(long, default_value_t = 6, value_parser = clap::value_parser!(u32).range(1..=64))]
        workers: u32,
        /// Permute the order chunks are handed to workers (the output must not change).
        #[arg(long)]
        shuffle_seed: Option<u64>,
        /// Burn this SRT file into the MP4 (not with --frames).
        #[arg(long, conflicts_with = "frames")]
        captions: Option<PathBuf>,
        /// Print per-phase, per-scene timing after the render (the `profile` field with --json) (or set ESKER_PROFILE=1).
        /// Frames are unchanged.
        #[arg(long)]
        profile: bool,
        /// Do not read or write the frame cache; render every frame fresh. By default finished
        /// frames are cached under the esker cache directory and reused when the scene, its
        /// takes, the style, the kit, size, fps and browser are unchanged. Only `render` uses the
        /// cache; `verify`, `still` and `preview` never do.
        #[arg(long)]
        no_cache: bool,
    },
    /// Serve a project on 127.0.0.1 and play its scenes in your browser; reloads when files change.
    #[belay(local)]
    Preview {
        /// The project directory (holds video.toml).
        #[arg(default_value = ".")]
        dir: PathBuf,
        /// Port to listen on (0 picks a free one).
        #[arg(long, default_value_t = 0)]
        port: u16,
        /// Open the page in the default browser.
        #[arg(long)]
        open: bool,
    },
    /// Write captions (SRT or WebVTT) from the narration text and word times.
    #[belay(writes)]
    Captions {
        /// The project directory (holds video.toml and takes/).
        #[arg(default_value = ".")]
        dir: PathBuf,
        #[arg(long, value_enum, default_value = "srt")]
        format: captions::Format,
        /// File to write (default: out/captions.srt or .vtt in the project).
        #[arg(long)]
        out: Option<PathBuf>,
    },
    /// Render sampled frames in two different ways and fail if any differ.
    #[belay(reads)]
    Verify {
        /// The project directory or its video.toml, or a hand-written timing TOML file.
        timing: PathBuf,
        /// Compare every frame instead of a sample.
        #[arg(long)]
        all: bool,
    },
    /// Write frames of scenes as PNGs, or tile them into one contact sheet.
    #[belay(writes)]
    Still {
        /// Frames to take. SCENE is an id from video.toml; TIME is scene-local: a cue (`intro-done`), `cue+0.3s`, `1.5s`, `500ms` or plain milliseconds, or with `[beats]` in video.toml `beat:3`, `bar:2` or `bar:2+0.1s` (1-based, optional +/- offset). Cue names come from `<mark>` in narration.xml.
        #[arg(value_name = "SCENE@TIME")]
        shots: Vec<String>,
        /// Write one image of labelled tiles instead of one file per frame. With no SCENE@TIME it takes every scene at its start, every cue, midpoint and last frame, and with `[beats]` every bar downbeat (at most 32 per scene, evenly strided beyond that).
        #[arg(long)]
        sheet: bool,
        /// The project directory (holds video.toml).
        #[arg(long, default_value = ".")]
        dir: PathBuf,
        /// File to write, for one frame or a sheet (default: `out/<scene>-<ms>ms.png` or `out/sheet.png` under --dir).
        #[arg(long)]
        out: Option<PathBuf>,
    },
    /// Validate scene code against the authoring deny list; exit 1 on findings.
    #[belay(reads)]
    Check {
        /// The project directory (holds video.toml).
        #[arg(default_value = ".")]
        dir: PathBuf,
    },
    /// Measure each scene's boxes at sampled times; report overlaps, strokes through text, spilling or clipped text, text under 24px, low-contrast text and off-canvas elements; exit 1 on findings.
    #[belay(reads)]
    Layout {
        /// The project directory (holds video.toml).
        #[arg(default_value = ".")]
        dir: PathBuf,
        /// Only this scene.
        #[arg(long)]
        scene: Option<String>,
        /// Ignore overlaps and clipping smaller than this many square pixels.
        #[arg(long, default_value_t = layout::DEFAULT_MIN_AREA)]
        min_area: f64,
    },
    /// Run check and layout and write a contact sheet of every scene; exit 1 on findings.
    #[belay(writes)]
    Review {
        /// The project directory (holds video.toml).
        #[arg(default_value = ".")]
        dir: PathBuf,
    },
    /// Generate `takes/<id>.wav` and .words.json for missing or stale scenes.
    #[belay(writes)]
    Voice {
        /// The project directory (holds video.toml).
        #[arg(default_value = ".")]
        dir: PathBuf,
        /// Only this scene.
        #[arg(long)]
        scene: Option<String>,
        /// Report missing and stale takes without calling a provider; exit 1 if any.
        #[arg(long)]
        dry_run: bool,
        /// Make the take of --scene again even if it is fresh.
        #[arg(long, requires = "scene", conflicts_with = "dry_run")]
        force: bool,
    },
    /// List review comments (open and reopened; --all for every one), or add, resolve or reopen one.
    #[belay(reads)]
    #[command(args_conflicts_with_subcommands = true)]
    Comments {
        #[command(subcommand)]
        action: Option<CommentsAction>,
        /// The project directory (holds video.toml and comments.json).
        #[arg(long, default_value = ".")]
        dir: PathBuf,
        /// Include addressed comments.
        #[arg(long)]
        all: bool,
    },
    /// Print a JSON schema (or TypeScript declarations) for a file or output format.
    #[belay(local)]
    Schema {
        /// video, timing, take, init, check, layout, review, voice, doctor, render, verify, still, comments, scene or kit. Omit to list them.
        name: Option<String>,
    },
    /// Print authoring documentation. Omit the topic to list the topics.
    #[belay(local)]
    Docs {
        /// author, scene, rules, kit, types, preview, timing, timing-file, voice, layout, layout-measure, style, shapes, comments or readability.
        topic: Option<String>,
        /// With `style`: print only that style's STYLE.md. With `author`: the style to include (default paper; built-ins: paper, terminal, blueprint, ledger, poster). Project styles come first, then built-in.
        name: Option<String>,
        /// With `style <name>`: print the source of that style's sample scenes instead of its STYLE.md.
        #[arg(long)]
        scenes: bool,
    },
}

#[derive(Subcommand, belay_core::Specs)]
enum CommentsAction {
    /// Add an open comment on a scene at a scene-local time.
    #[belay(writes)]
    Add {
        /// Scene id from video.toml.
        scene: String,
        /// Scene-local time in milliseconds.
        #[arg(long, value_name = "MS")]
        at: u64,
        /// What to change.
        #[arg(value_name = "TEXT")]
        body: String,
        /// The project directory (holds video.toml and comments.json).
        #[arg(long, default_value = ".")]
        dir: PathBuf,
    },
    /// Mark a comment addressed, with a note saying what was done.
    #[belay(writes)]
    Resolve {
        /// The comment id, as `comments` lists it.
        id: u32,
        /// What was done about it.
        #[arg(long)]
        note: Option<String>,
        /// The project directory (holds video.toml and comments.json).
        #[arg(long, default_value = ".")]
        dir: PathBuf,
    },
    /// Mark a comment reopened, so the default listing shows it again.
    #[belay(writes)]
    Reopen {
        /// The comment id, as `comments` lists it.
        id: u32,
        /// The project directory (holds video.toml and comments.json).
        #[arg(long, default_value = ".")]
        dir: PathBuf,
    },
}

/// Every way a command can fail. Each module error already knows its category.
#[derive(Debug, Error)]
enum MainError {
    #[error(transparent)]
    Init(#[from] init::InitError),
    #[error(transparent)]
    Project(#[from] project::ProjectError),
    #[error(transparent)]
    Voice(#[from] voice::VoiceError),
    #[error(transparent)]
    Captions(#[from] captions::CaptionsError),
    #[error(transparent)]
    Render(#[from] render::RenderError),
    #[error(transparent)]
    Still(#[from] still::StillError),
    #[error(transparent)]
    Comments(#[from] comments::CommentsError),
    #[error(transparent)]
    Layout(#[from] layout::LayoutError),
    /// A take `check` cannot decode or measure.
    #[error(transparent)]
    Audio(#[from] mix::MixError),
    #[error(transparent)]
    Preview(#[from] preview::PreviewError),
    #[error(transparent)]
    Cli(#[from] CliError),
    /// No config file or cache directory can be located from the environment.
    #[error(transparent)]
    Paths(#[from] belay_core::PathError),
    /// A required program or browser that `esker doctor` would report missing.
    #[error("{0}")]
    Missing(&'static str),
    /// `doctor --install` could not install the browser.
    #[error("cannot install the browser")]
    Install(#[source] Message),
    /// A type checker that runs but fails, which must not read as a pass.
    #[error("type check failed")]
    Typecheck(#[source] Message),
    /// `schema` or `docs` was given a name that does not exist.
    #[error(transparent)]
    Contract(#[from] belay_cli::ContractError),
    /// The skill's template does not fit its commands, or a skill file cannot be read.
    #[error(transparent)]
    Skill(#[from] belay_skill::Error),
    /// The runtime of `preview` could not start.
    #[error("cannot start the async runtime")]
    Runtime(#[source] io::Error),
}

/// A plain message as the source of an error, for failures that only carry text.
#[derive(Debug, Error)]
#[error("{0}")]
struct Message(String);

impl Categorize for MainError {
    fn category(&self) -> Category {
        match self {
            Self::Init(e) => e.category(),
            Self::Project(e) => e.category(),
            Self::Voice(e) => e.category(),
            Self::Captions(e) => e.category(),
            Self::Render(e) => e.category(),
            Self::Still(e) => e.category(),
            Self::Comments(e) => e.category(),
            Self::Layout(e) => e.category(),
            Self::Audio(e) => e.category(),
            Self::Preview(e) => e.category(),
            Self::Cli(e) => e.category(),
            Self::Paths(e) => e.category(),
            Self::Missing(_) | Self::Install(_) | Self::Typecheck(_) => Category::Unavailable,
            Self::Contract(e) => e.category(),
            Self::Skill(e) => e.category(),
            Self::Runtime(_) => Category::Storage,
        }
    }
}

/// The browser the user named with `ESKER_BROWSER`; empty counts as unset.
fn browser_override(cli: &Cli) -> Option<PathBuf> {
    cli.env().get_os("ESKER_BROWSER").map(PathBuf::from)
}

/// The browser to drive: `ESKER_BROWSER`, else the one `doctor --install` cached.
fn browser(cli: &Cli) -> Option<PathBuf> {
    let cache = belay_core::cache_dir(&TOOL, cli.env()).ok();
    doctor::browser_path(browser_override(cli), cache.as_deref())
}

fn init_command(dir: PathBuf, blank: bool) -> Result<Output<init::InitOutput>, MainError> {
    let files = init::run(&dir, blank)?;
    let text = format!(
        "wrote {} files -> {}\nnext: esker check {}\n      esker render {}\n",
        files.len(),
        dir.display(),
        dir.display(),
        dir.display()
    );
    Ok(Output::done(init::InitOutput { dir, files }, text))
}

/// One source of check findings. The stale-take check adds an entry here.
type FindingSource = fn(&Path, &project::Video) -> Vec<check::Finding>;

fn check_command(cli: &Cli, dir: PathBuf) -> Result<Output<check::CheckOutput>, MainError> {
    // The project cannot be loaded at all: bad input, not a finding.
    let video = project::Video::load(&dir)?;
    let ids: Vec<String> = video.scenes.iter().map(|s| s.id.clone()).collect();
    let mut warnings: Vec<Warning> = project::orphan_takes(&dir, &ids)
        .iter()
        .map(|t| Warning(project::orphan_warning(t)))
        .collect();
    let sources: Vec<FindingSource> = vec![check::scan];
    let mut findings: Vec<check::Finding> = sources.iter().flat_map(|s| s(&dir, &video)).collect();
    // A checker that cannot run is skipped; one that runs but fails is unavailable.
    let outcome =
        typecheck::run(&dir, &video, cli.env()).map_err(|m| MainError::Typecheck(Message(m)))?;
    findings.extend(outcome.findings);
    let typecheck = match outcome.checker {
        Some(c) => check::TypeCheck {
            ran: true,
            checker: Some(c),
            skipped: None,
        },
        None => check::TypeCheck {
            ran: false,
            checker: None,
            skipped: Some("no tsgo or tsc on PATH".into()),
        },
    };
    let mut text = String::new();
    for f in &findings {
        text.push_str(&format!(
            "{}:{}:{}  {}  {} (use: {})\n",
            f.file, f.line, f.col, f.code, f.message, f.use_instead
        ));
    }
    if findings.is_empty() {
        let tc = match (&typecheck.checker, &typecheck.skipped) {
            (Some(c), _) => format!("ran with {c}"),
            (None, Some(why)) => format!("skipped ({why})"),
            (None, None) => "skipped".to_string(),
        };
        text.push_str(&format!(
            "check: ok - {} scenes, {} rules, type check {tc}\n",
            video.scenes.len(),
            check::RULES.len()
        ));
    }
    if let Some(why) = &typecheck.skipped {
        warnings.push(Warning(format!("type check skipped ({why})")));
    }
    let takes = take_levels(cli, &dir, &video, &mut text, &mut warnings)?;
    let found = !findings.is_empty();
    Ok(Output::done(
        check::CheckOutput {
            findings,
            typecheck,
            takes,
        },
        text,
    )
    .status(found)
    .warnings(warnings))
}

/// The loudness report of `check`: a line per take, and a warning for each scene that starts
/// noticeably louder or quieter than the one before ended. None of it is a finding.
fn take_levels(
    cli: &Cli,
    dir: &Path,
    video: &project::Video,
    text: &mut String,
    warnings: &mut Vec<Warning>,
) -> Result<Vec<speech::TakeReport>, MainError> {
    if !video
        .scenes
        .iter()
        .any(|s| project::take_audio_path(dir, &s.id).is_file())
    {
        return Ok(Vec::new());
    }
    let Some(ffmpeg) = doctor::find_on_path("ffmpeg", cli.env()) else {
        warnings.push(Warning(
            "take loudness check skipped (no ffmpeg on PATH)".into(),
        ));
        return Ok(Vec::new());
    };
    let takes = speech::report(&ffmpeg, dir, video)?;
    let db = |v: Option<f64>| v.map_or("-".to_string(), |v| format!("{v:+.1} dB"));
    for t in &takes {
        text.push_str(&format!(
            "take {}: {:.1} LUFS, jump at start {}\n",
            t.scene,
            t.integrated_lufs,
            db(t.jump_db)
        ));
        if let Some(jump) = t.jump_db.filter(|j| j.abs() > speech::JUMP_WARN_DB) {
            warnings.push(Warning(format!(
                "scene {}: speech level jumps {jump:+.1} dB at its start (more than {} dB); {}",
                t.scene,
                speech::JUMP_WARN_DB,
                jump_remedy(dir, video, &t.scene)
            )));
        }
    }
    Ok(takes)
}

/// What can remove the level jump at the start of `scene`, which is left only when it is too big
/// for the mix to close (`speech::jump_fixes`). The same text read again comes back at nearly the
/// same levels, so a new take of unchanged text is no remedy. A jump is only measured when the
/// scene before has a take, so there is one to name.
fn jump_remedy(dir: &Path, video: &project::Video, scene: &str) -> String {
    let previous = video
        .scenes
        .windows(2)
        .find(|pair| pair[1].id == scene)
        .map(|pair| pair[0].id.as_str())
        .expect("a scene with a jump follows another");
    let mut remedy = if video.voice.is_some() {
        format!(
            "the mix already closes part of it, and a new take of the same text would sound the \
             same; change the narration of {scene} or {previous} near their boundary and run \
             `esker voice {}`, or record takes/{scene}.wav or takes/{previous}.wav again (then \
             `esker voice {} --scene {scene} --force` if the voice provider is `file`), then run \
             check again",
            dir.display(),
            dir.display()
        )
    } else {
        format!(
            "the mix already closes part of it; record takes/{scene}.wav or takes/{previous}.wav \
             again (with its .words.json) at a level closer to its neighbour, then run check again"
        )
    };
    if !video.speech_leveller {
        remedy.push_str(
            "; removing `speech_leveller = false` from video.toml also evens out each take",
        );
    }
    remedy
}

fn voice_command(
    cli: &Cli,
    dir: PathBuf,
    scene: Option<String>,
    dry_run: bool,
    force: bool,
) -> Result<Output<Vec<voice::SceneReport>>, MainError> {
    let warnings: Vec<Warning> = voice::orphan_warnings(&dir)
        .into_iter()
        .map(Warning)
        .collect();
    let config = belay_core::config_path(&TOOL, None, cli.env())?;
    let report = match voice::run(
        &dir,
        scene.as_deref(),
        dry_run,
        force,
        &config,
        cli.env(),
        &cli.progress(),
    ) {
        Ok(r) => r,
        Err(e) => {
            // The command is about to fail, so its warnings would never be written.
            for w in &warnings {
                cli.warn(w);
            }
            return Err(e.into());
        }
    };
    let text: String = report
        .iter()
        .map(|r| {
            let note = if r.status == "silent" {
                ", nothing to voice"
            } else {
                ""
            };
            format!("{}: {}{note}\n", r.scene, r.status)
        })
        .collect();
    let stale = dry_run
        && report
            .iter()
            .any(|r| !matches!(r.status.as_str(), "fresh" | "silent"));
    Ok(Output::done(report, text).status(stale).warnings(warnings))
}

#[derive(Serialize)]
struct CaptionsOutput {
    cues: usize,
    out: PathBuf,
}

fn captions_command(
    dir: PathBuf,
    format: captions::Format,
    out: Option<PathBuf>,
) -> Result<Output<CaptionsOutput>, MainError> {
    let ext = match format {
        captions::Format::Srt => "srt",
        captions::Format::Vtt => "vtt",
    };
    let out = out.unwrap_or_else(|| dir.join("out").join(format!("captions.{ext}")));
    let cues = captions::write(&dir, format, &out)?;
    let text = format!("wrote {cues} cues -> {}\n", out.display());
    Ok(Output::done(CaptionsOutput { cues, out }, text))
}

/// Where `render` writes when `--out` is absent: `out/video.mp4` in a project, or the timing
/// file's own name with an `.mp4` extension.
fn default_mp4(path: &Path) -> PathBuf {
    if path.is_dir() {
        path.join("out/video.mp4")
    } else if path.file_name().is_some_and(|n| n == "video.toml") {
        path.with_file_name("out/video.mp4")
    } else {
        path.with_extension("mp4")
    }
}

/// The warnings a timing carries into `render` and `verify`.
fn timing_warnings(timing: &render::Timing, silent_check: bool) -> Vec<Warning> {
    let mut warnings = Vec::new();
    if !timing.missing_takes.is_empty() {
        warnings.push(Warning(format!(
            "no take audio for scene(s) {}: they play without narration and last as long as their placeholder words; run `esker voice` to record them",
            timing.missing_takes.join(", ")
        )));
    }
    if silent_check && let Some(w) = timing.silent_audio_warning() {
        warnings.push(Warning(w));
    }
    warnings
}

/// The `render` arguments, as parsed.
struct RenderArgs {
    timing: PathBuf,
    out: Option<PathBuf>,
    frames: Option<PathBuf>,
    workers: u32,
    shuffle_seed: Option<u64>,
    captions: Option<PathBuf>,
    profile: bool,
    no_cache: bool,
}

fn render_command(cli: &Cli, args: RenderArgs) -> Result<Output<render::RenderOutput>, MainError> {
    let RenderArgs {
        timing: timing_path,
        out,
        frames,
        workers,
        shuffle_seed,
        captions,
        profile,
        no_cache,
    } = args;
    let timing = render::Timing::resolve(&timing_path)?;
    let warnings = timing_warnings(&timing, frames.is_none());
    let (Some(browser), Some(ffmpeg)) = (browser(cli), doctor::find_on_path("ffmpeg", cli.env()))
    else {
        return Err(MainError::Missing(
            "needs ffmpeg on PATH and a browser; run `esker doctor`",
        ));
    };
    let output = match frames {
        Some(dir) => render::Output::Frames(dir),
        None => render::Output::Mp4(out.unwrap_or_else(|| default_mp4(&timing_path))),
    };
    let opts = render::Options {
        browser,
        ffmpeg,
        workers: workers as usize,
        output,
        shuffle_seed,
        chunk_frames: render::DEFAULT_CHUNK_FRAMES,
        captions,
        profile: profile || cli.env().get_os("ESKER_PROFILE").is_some_and(|v| v == "1"),
        cache: if no_cache {
            None
        } else {
            belay_core::cache_dir(&TOOL, cli.env())
                .ok()
                .map(|d| d.join("frames"))
        },
    };
    let s = run_async(render::render(timing, &opts, &cli.progress()))??;
    let fps = s.frames as f64 / s.seconds;
    let mut text = format!(
        "rendered {} frames with {} workers in {:.1}s ({:.1} frames/s) -> {}\n",
        s.frames,
        s.workers,
        s.seconds,
        fps,
        opts.output.path().display()
    );
    if let Some(a) = &s.audio {
        text.push_str(&format!(
            "audio: {:.1} LUFS integrated, {:.1} dBTP true peak (linear gain {:+.1} dB",
            a.integrated_lufs, a.true_peak_dbtp, a.gain_db
        ));
        if a.peak_limited_db > 0.0 {
            text.push_str(&format!(", peaks limited by {:.1} dB", a.peak_limited_db));
        }
        text.push_str(")\n");
    }
    if let Some(c) = &s.cache {
        text.push_str(&format!(
            "cache: {} of {} frames reused\n",
            c.hits,
            c.hits + c.misses
        ));
    }
    if let Some(table) = &s.profile {
        text.push_str(table);
    }
    let value = render::RenderOutput {
        frames: s.frames,
        workers: s.workers,
        seconds: s.seconds,
        fps_effective: fps,
        out: opts.output.path().to_path_buf(),
        audio: s.audio,
        profile: s.profile,
        cache: s.cache,
    };
    Ok(Output::done(value, text).warnings(warnings))
}

fn still_command(
    cli: &Cli,
    dir: PathBuf,
    shots: &[String],
    sheet: bool,
    out: Option<PathBuf>,
) -> Result<Output<still::StillOutput>, MainError> {
    let video = project::Video::load(&dir)?;
    // Resolve before the browser check so a bad scene or cue is reported without one.
    let target = still::resolve(&video, &dir, shots, sheet, out)?;
    let Some(browser) = browser(cli) else {
        return Err(MainError::Missing("needs a browser; run `esker doctor`"));
    };
    let o = run_async(still::still(&target, &browser))??;
    let text = match &o.sheet {
        Some(sheet) => format!(
            "wrote {} ({}x{}, {} frames)\n",
            sheet.out.display(),
            sheet.width,
            sheet.height,
            o.frames.len()
        ),
        None => o
            .frames
            .iter()
            .filter_map(|f| f.out.as_ref().map(|out| (out, f.at_ms)))
            .map(|(out, at_ms)| {
                format!(
                    "wrote {} ({}x{}, {at_ms} ms)\n",
                    out.display(),
                    o.width,
                    o.height
                )
            })
            .collect(),
    };
    Ok(Output::done(o, text))
}

/// `check`, `layout` and the sheet of every scene as one result. The sheet is written whether or
/// not there are findings.
fn review_command(cli: &Cli, dir: PathBuf) -> Result<Output<ReviewOutput>, MainError> {
    let check = check_command(cli, dir.clone())?;
    // A later step that fails ends the command, so what was already found goes out first.
    let report_found = |found: bool, text: &str, warnings: &[Warning]| {
        if found {
            for w in warnings {
                cli.warn(w);
            }
            cli.warn(&Warning(text.to_string()));
        }
    };
    let check_found = !check.value.findings.is_empty();
    let layout = layout_command(cli, dir.clone(), None, layout::DEFAULT_MIN_AREA)
        .inspect_err(|_| report_found(check_found, &check.text, &check.warnings))?;
    let layout_found = !layout.value.findings.is_empty();
    let sheet = still_command(cli, dir, &[], true, None).inspect_err(|_| {
        report_found(check_found, &check.text, &check.warnings);
        report_found(layout_found, &layout.text, &layout.warnings);
    })?;
    let text = [check.text, layout.text, sheet.text].concat();
    let warnings = [check.warnings, layout.warnings, sheet.warnings]
        .into_iter()
        .flatten()
        .collect();
    let value = ReviewOutput {
        check: check.value,
        layout: layout.value,
        sheet: sheet.value,
    };
    Ok(Output::done(value, text)
        .status(check_found || layout_found)
        .warnings(warnings))
}

fn comments_list_command(
    dir: &Path,
    all: bool,
) -> Result<Output<comments::CommentsOutput>, MainError> {
    let shown = comments::visible(&comments::load(dir)?, all);
    let text = comments::format_text(&shown, all);
    Ok(Output::done(
        comments::CommentsOutput { comments: shown },
        text,
    ))
}

fn comment_result(
    comment: Result<comments::Comment, comments::CommentsError>,
) -> Result<Output<comments::Comment>, MainError> {
    let comment = comment?;
    let text = comments::format_one(&comment);
    Ok(Output::done(comment, text))
}

fn layout_command(
    cli: &Cli,
    dir: PathBuf,
    scene: Option<String>,
    min_area: f64,
) -> Result<Output<layout::LayoutOutput>, MainError> {
    let video = project::Video::load(&dir)?;
    // Plan before the browser check so a bad scene or option is reported without one.
    let plan = layout::plan(&video, &dir, scene.as_deref(), min_area)?;
    let Some(browser) = browser(cli) else {
        return Err(MainError::Missing("needs a browser; run `esker doctor`"));
    };
    let out = run_async(layout::run(&plan, &browser, &cli.progress()))??;
    let text = layout::format_text(&out);
    let found = !out.findings.is_empty();
    Ok(Output::done(out, text).status(found))
}

#[derive(Serialize)]
struct PreviewUrl {
    url: String,
}

/// Serves until SIGINT or SIGTERM. The URL goes out as the command's result as soon as the
/// server listens, since the command ends only when the caller stops it.
fn preview_command(cli: &Cli, dir: PathBuf, port: u16, open: bool) -> Result<(), MainError> {
    project::Video::load(&dir)?;
    // Not `run_async`: a server stops on SIGTERM too, so it has its own runtime and signal.
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .map_err(MainError::Runtime)?;
    runtime.block_on(async {
        let preview = preview::start(&dir, port, doctor::find_on_path("ffmpeg", cli.env())).await?;
        if let Some(why) = &preview.watch_fallback {
            cli.warn(&Warning(format!(
                "preview: file watcher unavailable ({why}); polling every {}ms",
                preview.poll_interval.as_millis()
            )));
        }
        // Registered before the URL tells a caller that it may send the signal.
        let stop = belay_cli::shutdown_signal()?;
        let url = preview.url.clone();
        cli.emit(&Output::done(
            PreviewUrl { url: url.clone() },
            format!("preview: {url}\n"),
        ))?;
        if open {
            preview::open_in_browser(&url);
        }
        tokio::select! {
            served = preview.serve() => served?,
            () = stop => {}
        }
        Ok(())
    })
}

fn verify_command(
    cli: &Cli,
    timing_path: PathBuf,
    all: bool,
) -> Result<Output<verify::VerifyOutput>, MainError> {
    let timing = render::Timing::resolve(&timing_path)?;
    let warnings = timing_warnings(&timing, true);
    let Some(browser) = browser(cli) else {
        return Err(MainError::Missing("needs a browser; run `esker doctor`"));
    };
    let report = run_async(verify::verify(
        timing,
        &verify::Options { browser, all },
        &cli.progress(),
    ))??;
    let mut text = String::new();
    for d in &report.differing {
        text.push_str(&format!(
            "scene {} ({}) frame {} ({} ms): differs between in-order and perturbed rendering\n",
            d.scene,
            d.dir.display(),
            d.frame,
            d.ms
        ));
    }
    if report.differing.is_empty() {
        text.push_str(&format!("verify: ok - {} frames match\n", report.sampled));
    }
    let found = !report.differing.is_empty();
    let out = verify::VerifyOutput {
        sampled: report.sampled,
        differing: report
            .differing
            .iter()
            .map(|d| verify::DifferenceOutput {
                scene: d.scene,
                dir: d.dir.clone(),
                frame: d.frame,
                ms: d.ms,
            })
            .collect(),
    };
    Ok(Output::done(out, text).status(found).warnings(warnings))
}

fn doctor_command(cli: &Cli, install: bool) -> Result<doctor::DoctorReport, MainError> {
    let mut warnings = Vec::new();
    if install {
        let cache = belay_core::cache_dir(&TOOL, cli.env())?;
        // Both or neither: `install` rejects one without the other.
        let url = cli.env().get("ESKER_BROWSER_URL").map(str::to_owned);
        let sha256 = cli.env().get("ESKER_BROWSER_SHA256").map(str::to_owned);
        let installed =
            install::install(&cache, url, sha256).map_err(|m| MainError::Install(Message(m)))?;
        warnings.push(Warning(match installed.downloaded_from {
            Some(url) => format!(
                "installed {} (downloaded from {url})",
                installed.path.display()
            ),
            None => format!("already installed: {}", installed.path.display()),
        }));
    }
    let cache = belay_core::cache_dir(&TOOL, cli.env()).ok();
    let config = belay_core::config_path(&TOOL, None, cli.env()).ok();
    Ok(doctor::run(
        cli.env(),
        browser_override(cli),
        cache.as_deref(),
        config.as_deref(),
        cli.format(),
        warnings,
    ))
}

/// The agent skill: `skill/template.md` with the command reference generated from the CLI.
pub(crate) fn skill() -> Skill<'static> {
    Skill {
        tool: &TOOL,
        description: "Make a narrated video from a project of scenes (video.toml, narration.xml, scene.ts) with the `esker` CLI. Use when asked to author, check, preview or render a narrated video.",
        template: include_str!("../skill/template.md"),
        slots: &[],
        command: Root::command(),
        specs: Command::specs(),
        advice: &[
            (
                1,
                "A check, layout, review, verify or voice --dry-run found problems: read the findings and fix the project. With an error line instead, report it.",
            ),
            (
                4,
                "A project or timing file cannot load, or init refused to overwrite a file: read the message, fix the file or pick another directory.",
            ),
            (
                6,
                "A program or service is missing or unreachable, not your files: run `esker doctor`.",
            ),
        ],
    }
}

fn main() -> ExitCode {
    let (cli, root) = match Cli::parse::<Root>(&TOOL, args_from_process(), env_from_process()) {
        Ok(parsed) => parsed,
        Err(status) => return status,
    };
    let Some(command) = root.command else {
        return cli.help_as_usage(Root::command());
    };
    match command {
        Command::Doctor { install } => {
            let result = doctor_command(&cli, install);
            cli.finish(result)
        }
        Command::Skill { check: None } => cli.finish(skill().generate().map_err(MainError::from)),
        Command::Skill { check: Some(path) } => {
            cli.finish(skill().check(&path).map_err(MainError::from))
        }
        Command::Completions { shell } => cli.finish(Ok::<_, MainError>(Completions::new(
            Root::command(),
            shell,
            TOOL.name,
        ))),
        Command::Init { dir, blank } => cli.finish(init_command(dir, blank)),
        Command::Render {
            timing,
            out,
            frames,
            workers,
            shuffle_seed,
            captions,
            profile,
            no_cache,
        } => {
            let result = render_command(
                &cli,
                RenderArgs {
                    timing,
                    out,
                    frames,
                    workers,
                    shuffle_seed,
                    captions,
                    profile,
                    no_cache,
                },
            );
            cli.finish(result)
        }
        Command::Captions { dir, format, out } => cli.finish(captions_command(dir, format, out)),
        Command::Preview { dir, port, open } => match preview_command(&cli, dir, port, open) {
            Ok(()) => ExitCode::SUCCESS,
            Err(error) => cli.finish(Err::<RawText, _>(error)),
        },
        Command::Verify { timing, all } => {
            let result = verify_command(&cli, timing, all);
            cli.finish(result)
        }
        Command::Still {
            shots,
            sheet,
            dir,
            out,
        } => {
            let result = still_command(&cli, dir, &shots, sheet, out);
            cli.finish(result)
        }
        Command::Review { dir } => {
            let result = review_command(&cli, dir);
            cli.finish(result)
        }
        Command::Check { dir } => {
            let result = check_command(&cli, dir);
            cli.finish(result)
        }
        Command::Comments {
            action: None,
            dir,
            all,
        } => cli.finish(comments_list_command(&dir, all)),
        Command::Comments {
            action:
                Some(CommentsAction::Add {
                    scene,
                    at,
                    body,
                    dir,
                }),
            ..
        } => {
            let result = project::Video::load(&dir)
                .map_err(MainError::from)
                .and_then(|video| comment_result(comments::add(&dir, &video, &scene, at, &body)));
            cli.finish(result)
        }
        Command::Comments {
            action: Some(CommentsAction::Resolve { id, note, dir }),
            ..
        } => cli.finish(comment_result(comments::resolve(&dir, id, note))),
        Command::Comments {
            action: Some(CommentsAction::Reopen { id, dir }),
            ..
        } => cli.finish(comment_result(comments::reopen(&dir, id))),
        Command::Layout {
            dir,
            scene,
            min_area,
        } => {
            let result = layout_command(&cli, dir, scene, min_area);
            cli.finish(result)
        }
        Command::Voice {
            dir,
            scene,
            dry_run,
            force,
        } => {
            let result = voice_command(&cli, dir, scene, dry_run, force);
            cli.finish(result)
        }
        Command::Schema { name } => cli.finish(
            contract::contract()
                .schema_reply(name.as_deref())
                .map_err(MainError::from),
        ),
        Command::Docs {
            topic,
            name,
            scenes,
        } => cli.finish(match (topic.as_deref(), name.as_deref()) {
            (Some("style"), Some(name)) if scenes => {
                style::sample_scenes_reply(Path::new("."), name).map_err(MainError::from)
            }
            _ if scenes => Err(belay_cli::ContractError::Unknown {
                kind: "docs argument (--scenes needs `docs style <name>`)",
                name: topic.unwrap_or_default(),
                valid: "style".to_string(),
            }
            .into()),
            (Some("style"), Some(name)) => {
                style::style_md_reply(Path::new("."), name).map_err(MainError::from)
            }
            (Some("author"), name) => {
                style::style_md_reply(Path::new("."), name.unwrap_or(contract::DEFAULT_STYLE))
                    .map(|reply| match reply {
                        belay_cli::ContractReply::Body(md) => {
                            belay_cli::ContractReply::Body(contract::author_doc(&md))
                        }
                        other => other,
                    })
                    .map_err(MainError::from)
            }
            (_, Some(_)) => Err(belay_cli::ContractError::Unknown {
                kind: "doc topic with a name (only `author` and `style` take one)",
                name: topic.unwrap_or_default(),
                valid: "author, style".to_string(),
            }
            .into()),
            // The project's own shapes/ is read from the working directory, like `style <name>`.
            (Some("shapes"), None) => shapes::docs_reply(Path::new(".")).map_err(MainError::from),
            (topic, None) => contract::contract()
                .docs_reply(topic)
                .map_err(MainError::from),
        }),
    }
}
