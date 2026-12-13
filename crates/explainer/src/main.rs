mod captions;
#[cfg(test)]
mod captions_tests;
mod check;
#[cfg(test)]
mod check_tests;
mod contract;
mod doctor;
mod init;
#[cfg(test)]
mod init_tests;
mod install;
#[cfg(test)]
mod kit_tests;
mod layout;
mod mix;
#[cfg(test)]
mod mix_tests;
mod preview;
#[cfg(test)]
mod preview_tests;
mod project;
#[cfg(test)]
mod project_tests;
#[cfg(test)]
mod project_timing_tests;
mod render;
#[cfg(test)]
mod render_tests;
#[cfg(test)]
mod runtime_tests;
mod stage;
mod still;
mod strip;
mod transition;
#[cfg(test)]
mod transition_tests;
mod typecheck;
mod verify;
#[cfg(test)]
mod verify_tests;
mod voice;
#[cfg(test)]
mod voice_http_tests;
#[cfg(test)]
mod voice_tests;

use clap::{Parser, Subcommand};
use std::path::PathBuf;
use std::process::ExitCode as ProcessExitCode;

/// Exit codes shared by every command (PLAN "CLI").
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Exit {
    Success = 0,
    Findings = 1,
    /// Bad usage: clap's own errors and unusable project or voice config.
    Usage = 2,
    Environment = 3,
}

impl From<Exit> for ProcessExitCode {
    fn from(e: Exit) -> Self {
        ProcessExitCode::from(e as u8)
    }
}

#[derive(Parser)]
#[command(
    name = "explainer",
    version,
    about = "Narrated, timed, animated explainer videos"
)]
struct Cli {
    /// Emit machine-readable JSON on stdout.
    #[arg(long, global = true)]
    json: bool,
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Write a minimal sample project into an empty or new directory.
    Init {
        /// The directory to create.
        dir: PathBuf,
    },
    /// Report whether ffmpeg, the browser and a TypeScript checker are available.
    Doctor {
        /// Download the pinned browser into the user cache if none is available.
        #[arg(long)]
        install: bool,
    },
    /// Render a project to an MP4 (or a PNG sequence with --frames).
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
        #[arg(long, default_value_t = 4, value_parser = clap::value_parser!(u32).range(1..=64))]
        workers: u32,
        /// Permute the order chunks are handed to workers (the output must not change).
        #[arg(long)]
        shuffle_seed: Option<u64>,
        /// Burn this SRT file into the MP4 (not with --frames).
        #[arg(long, conflicts_with = "frames")]
        captions: Option<PathBuf>,
    },
    /// Serve a project on 127.0.0.1 and play its scenes in your browser; reloads when files change.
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
    Verify {
        /// The project directory or its video.toml, or a hand-written timing TOML file.
        timing: PathBuf,
        /// Compare every frame instead of a sample.
        #[arg(long)]
        all: bool,
    },
    /// Write one frame of a scene as a PNG.
    Still {
        /// Scene id from video.toml.
        scene: String,
        /// Scene-local time: a cue (`intro-done`), `cue+0.3s`, `1.5s`, `500ms` or plain milliseconds. Cue names come from <mark> in narration.xml.
        #[arg(long)]
        at: String,
        /// The project directory (holds video.toml).
        #[arg(long, default_value = ".")]
        dir: PathBuf,
        /// File to write (default: out/<scene>-<ms>ms.png under --dir).
        #[arg(long)]
        out: Option<PathBuf>,
    },
    /// Validate scene code against the authoring deny list; exit 1 on findings.
    Check {
        /// The project directory (holds video.toml).
        #[arg(default_value = ".")]
        dir: PathBuf,
    },
    /// Measure each scene's boxes at sampled times; report overlaps, clipped text and off-canvas elements; exit 1 on findings.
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
    /// Generate takes/<id>.wav and .words.json for missing or stale scenes.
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
    },
    /// Print a JSON schema (or TypeScript declarations) for a file or output format.
    Schema {
        /// video, take, init, check, layout, voice, doctor, render, verify, still, scene or kit. Omit to list them.
        name: Option<String>,
    },
    /// Print authoring documentation. Omit the topic to list the topics.
    Docs {
        /// scene, rules, kit, types, preview, timing, voice or layout.
        topic: Option<String>,
    },
}

fn init_command(json: bool, dir: PathBuf) -> Exit {
    match init::run(&dir) {
        Err(e) => {
            eprintln!("init: {e}");
            e.exit
        }
        Ok(files) => {
            if json {
                println!(
                    "{}",
                    serde_json::to_string(&init::InitOutput { dir, files }).unwrap()
                );
            } else {
                println!("wrote {} files -> {}", files.len(), dir.display());
                println!("next: explainer check {}", dir.display());
                println!("      explainer render {}", dir.display());
            }
            Exit::Success
        }
    }
}

/// One source of check findings. The stale-take check adds an entry here.
type FindingSource = fn(&std::path::Path, &project::Video) -> Vec<check::Finding>;

fn check_command(json: bool, dir: PathBuf) -> Exit {
    let video = match project::Video::load(&dir) {
        Ok(v) => v,
        Err(e) => {
            // The project cannot be loaded at all, which is bad input and not a finding.
            eprintln!("check: {e}");
            return Exit::Usage;
        }
    };
    let ids: Vec<String> = video.scenes.iter().map(|s| s.id.clone()).collect();
    for t in project::orphan_takes(&dir, &ids) {
        eprintln!("{}", project::orphan_warning("check", &t));
    }
    let sources: Vec<FindingSource> = vec![check::scan];
    let mut findings: Vec<check::Finding> = sources.iter().flat_map(|s| s(&dir, &video)).collect();
    // A checker that cannot run is skipped; one that runs but fails is an environment error.
    let typecheck = match typecheck::run(&dir, &video) {
        Err(e) => {
            eprintln!("check: type check failed: {e}");
            return Exit::Environment;
        }
        Ok(o) => {
            findings.extend(o.findings);
            match o.checker {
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
            }
        }
    };
    if json {
        println!(
            "{}",
            serde_json::to_string(&check::CheckOutput {
                findings: &findings,
                typecheck,
            })
            .unwrap()
        );
    } else {
        for f in &findings {
            println!(
                "{}:{}:{}  {}  {} (use: {})",
                f.file, f.line, f.col, f.code, f.message, f.use_instead
            );
        }
        if findings.is_empty() {
            let tc = match (&typecheck.checker, &typecheck.skipped) {
                (Some(c), _) => format!("ran with {c}"),
                (None, Some(why)) => format!("skipped ({why})"),
                (None, None) => "skipped".to_string(),
            };
            println!(
                "check: ok - {} scenes, {} rules, type check {tc}",
                video.scenes.len(),
                check::RULES.len()
            );
        }
        if let Some(why) = &typecheck.skipped {
            eprintln!("check: type check skipped ({why})");
        }
    }
    if findings.is_empty() {
        Exit::Success
    } else {
        Exit::Findings
    }
}

fn voice_command(json: bool, dir: PathBuf, scene: Option<String>, dry_run: bool) -> Exit {
    match voice::run(
        &dir,
        scene.as_deref(),
        dry_run,
        voice::config_path().as_deref(),
    ) {
        Err(e) => {
            eprintln!("voice: {e}");
            e.exit
        }
        Ok(report) => {
            if json {
                println!("{}", serde_json::to_string(&report).unwrap());
            } else {
                for r in &report {
                    println!("{}: {}", r.scene, r.status);
                }
            }
            if dry_run && report.iter().any(|r| r.status != "fresh") {
                Exit::Findings
            } else {
                Exit::Success
            }
        }
    }
}

fn captions_command(
    json: bool,
    dir: PathBuf,
    format: captions::Format,
    out: Option<PathBuf>,
) -> Exit {
    let ext = match format {
        captions::Format::Srt => "srt",
        captions::Format::Vtt => "vtt",
    };
    let out = out.unwrap_or_else(|| dir.join("out").join(format!("captions.{ext}")));
    match captions::write(&dir, format, &out) {
        Err(e) => {
            eprintln!("captions: {e}");
            Exit::Usage
        }
        Ok(cues) => {
            if json {
                println!("{}", serde_json::json!({ "cues": cues, "out": out }));
            } else {
                println!("wrote {cues} cues -> {}", out.display());
            }
            Exit::Success
        }
    }
}

/// Where `render` writes when `--out` is absent: `out/video.mp4` in a project, or the timing
/// file's own name with an `.mp4` extension.
fn default_mp4(path: &std::path::Path) -> PathBuf {
    if path.is_dir() {
        path.join("out/video.mp4")
    } else if path.file_name().is_some_and(|n| n == "video.toml") {
        path.with_file_name("out/video.mp4")
    } else {
        path.with_extension("mp4")
    }
}

fn warn_missing_takes(timing: &render::Timing) {
    if !timing.missing_takes.is_empty() {
        eprintln!(
            "warning: no take audio for scene(s) {}: they play without narration and last as long as their placeholder words; run `explainer voice` to record them",
            timing.missing_takes.join(", ")
        );
    }
}

fn render_command(
    json: bool,
    timing_path: PathBuf,
    out: Option<PathBuf>,
    frames: Option<PathBuf>,
    workers: u32,
    shuffle_seed: Option<u64>,
    captions: Option<PathBuf>,
) -> Exit {
    let fail = |e: render::RenderError| {
        eprintln!("render: {e}");
        e.exit
    };
    let timing = match render::Timing::resolve(&timing_path) {
        Ok(t) => t,
        Err(e) => return fail(e),
    };
    warn_missing_takes(&timing);
    if frames.is_none()
        && let Some(w) = timing.silent_audio_warning()
    {
        eprintln!("warning: {w}");
    }
    let (Some(browser), Some(ffmpeg)) = (doctor::browser_path(), doctor::find_on_path("ffmpeg"))
    else {
        eprintln!("render: needs ffmpeg on PATH and a browser; run `explainer doctor`");
        return Exit::Environment;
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
    };
    let runtime = match tokio::runtime::Runtime::new() {
        Ok(r) => r,
        Err(e) => {
            eprintln!("render: cannot start the async runtime: {e}");
            return Exit::Environment;
        }
    };
    match runtime.block_on(render::render(timing, &opts)) {
        Err(e) => fail(e),
        Ok(s) => {
            let fps = s.frames as f64 / s.seconds;
            if json {
                println!(
                    "{}",
                    serde_json::to_string(&render::RenderOutput {
                        frames: s.frames,
                        workers: s.workers,
                        seconds: s.seconds,
                        fps_effective: fps,
                        out: opts.output.path().to_path_buf(),
                        audio: s.audio.clone(),
                    })
                    .unwrap()
                );
            } else {
                println!(
                    "rendered {} frames with {} workers in {:.1}s ({:.1} frames/s) -> {}",
                    s.frames,
                    s.workers,
                    s.seconds,
                    fps,
                    opts.output.path().display()
                );
                if let Some(a) = &s.audio {
                    println!(
                        "audio: {:.1} LUFS integrated, {:.1} dBTP true peak ({})",
                        a.integrated_lufs, a.true_peak_dbtp, a.mode
                    );
                }
            }
            Exit::Success
        }
    }
}

fn still_command(
    json: bool,
    dir: PathBuf,
    scene: String,
    at: String,
    out: Option<PathBuf>,
) -> Exit {
    let video = match project::Video::load(&dir) {
        Ok(v) => v,
        Err(e) => {
            eprintln!("still: {e}");
            return Exit::Usage;
        }
    };
    // Resolve before the browser check so a bad scene or cue is reported without one.
    let target = match still::resolve(&video, &dir, &scene, &at, out) {
        Ok(t) => t,
        Err(e) => {
            eprintln!("still: {e}");
            return Exit::Usage;
        }
    };
    let Some(browser) = doctor::browser_path() else {
        eprintln!("still: needs a browser; run `explainer doctor`");
        return Exit::Environment;
    };
    let runtime = match tokio::runtime::Runtime::new() {
        Ok(r) => r,
        Err(e) => {
            eprintln!("still: cannot start the async runtime: {e}");
            return Exit::Environment;
        }
    };
    match runtime.block_on(still::still(&target, &browser)) {
        Ok(o) => {
            if json {
                println!("{}", serde_json::to_string(&o).unwrap());
            } else {
                println!(
                    "wrote {} ({}x{}, {} ms)",
                    o.out.display(),
                    o.width,
                    o.height,
                    o.at_ms
                );
            }
            Exit::Success
        }
        Err(e) => {
            eprintln!("still: {e}");
            Exit::Environment
        }
    }
}

fn layout_command(json: bool, dir: PathBuf, scene: Option<String>, min_area: f64) -> Exit {
    let video = match project::Video::load(&dir) {
        Ok(v) => v,
        Err(e) => {
            eprintln!("layout: {e}");
            return Exit::Usage;
        }
    };
    // Plan before the browser check so a bad scene or option is reported without one.
    let plan = match layout::plan(&video, &dir, scene.as_deref(), min_area) {
        Ok(p) => p,
        Err(e) => {
            eprintln!("layout: {e}");
            return Exit::Usage;
        }
    };
    let Some(browser) = doctor::browser_path() else {
        eprintln!("layout: needs a browser; run `explainer doctor`");
        return Exit::Environment;
    };
    let runtime = match tokio::runtime::Runtime::new() {
        Ok(r) => r,
        Err(e) => {
            eprintln!("layout: cannot start the async runtime: {e}");
            return Exit::Environment;
        }
    };
    match runtime.block_on(layout::run(&plan, &browser)) {
        Err(e) => {
            eprintln!("layout: {e}");
            Exit::Environment
        }
        Ok(out) => {
            if json {
                println!("{}", serde_json::to_string(&out).unwrap());
            } else {
                print!("{}", layout::format_text(&out));
            }
            if out.findings.is_empty() {
                Exit::Success
            } else {
                Exit::Findings
            }
        }
    }
}

fn preview_command(json: bool, dir: PathBuf, port: u16, open: bool) -> Exit {
    if let Err(e) = project::Video::load(&dir) {
        eprintln!("preview: {e}");
        return Exit::Usage;
    }
    let runtime = match tokio::runtime::Runtime::new() {
        Ok(r) => r,
        Err(e) => {
            eprintln!("preview: cannot start the async runtime: {e}");
            return Exit::Environment;
        }
    };
    let announce = |url: &str| {
        if json {
            println!("{}", serde_json::json!({ "url": url }));
        } else {
            println!("preview: {url}");
        }
        if open {
            preview::open_in_browser(url);
        }
    };
    match runtime.block_on(preview::run(&dir, port, announce)) {
        Ok(()) => Exit::Success,
        Err(e) => {
            eprintln!("preview: {e}");
            Exit::Environment
        }
    }
}

fn verify_command(json: bool, timing_path: PathBuf, all: bool) -> Exit {
    let fail = |e: render::RenderError| {
        eprintln!("verify: {e}");
        e.exit
    };
    let timing = match render::Timing::resolve(&timing_path) {
        Ok(t) => t,
        Err(e) => return fail(e),
    };
    warn_missing_takes(&timing);
    if let Some(w) = timing.silent_audio_warning() {
        eprintln!("warning: {w}");
    }
    let Some(browser) = doctor::browser_path() else {
        eprintln!("verify: needs a browser; run `explainer doctor`");
        return Exit::Environment;
    };
    let runtime = match tokio::runtime::Runtime::new() {
        Ok(r) => r,
        Err(e) => {
            eprintln!("verify: cannot start the async runtime: {e}");
            return Exit::Environment;
        }
    };
    let report = match runtime.block_on(verify::verify(timing, &verify::Options { browser, all })) {
        Ok(r) => r,
        Err(e) => return fail(e),
    };
    if json {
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
        println!("{}", serde_json::to_string(&out).unwrap());
    } else {
        for d in &report.differing {
            println!(
                "scene {} ({}) frame {} ({} ms): differs between in-order and perturbed rendering",
                d.scene,
                d.dir.display(),
                d.frame,
                d.ms
            );
        }
    }
    if report.differing.is_empty() {
        Exit::Success
    } else {
        Exit::Findings
    }
}

/// Prints `text` (or the index when `name` is `None`); an unknown name is a usage error.
fn contract_command(
    json: bool,
    kind: &str,
    name: Option<String>,
    lookup: fn(&str) -> Option<String>,
    index: fn() -> String,
) -> Exit {
    let Some(name) = name else {
        print!("{}", index());
        return Exit::Success;
    };
    match lookup(&name) {
        Some(text) => {
            // Schemas are JSON already; docs and declarations are wrapped for --json.
            if json && kind == "docs" {
                println!("{}", serde_json::json!({ "topic": name, "text": text }));
            } else {
                print!("{text}");
                if !text.ends_with('\n') {
                    println!();
                }
            }
            Exit::Success
        }
        None => {
            eprintln!("{kind}: unknown name {name:?}; valid names:\n{}", index());
            Exit::Usage
        }
    }
}

fn main() -> ProcessExitCode {
    let cli = Cli::parse();
    match cli.command {
        Command::Doctor { install } => {
            if install {
                match install::install() {
                    Ok((path, true)) => eprintln!("installed {}", path.display()),
                    Ok((path, false)) => eprintln!("already installed: {}", path.display()),
                    Err(e) => {
                        eprintln!("doctor --install: {e}");
                        return Exit::Environment.into();
                    }
                }
            }
            doctor::run(cli.json).into()
        }
        Command::Init { dir } => init_command(cli.json, dir).into(),
        Command::Render {
            timing,
            out,
            frames,
            workers,
            shuffle_seed,
            captions,
        } => render_command(
            cli.json,
            timing,
            out,
            frames,
            workers,
            shuffle_seed,
            captions,
        )
        .into(),
        Command::Captions { dir, format, out } => {
            captions_command(cli.json, dir, format, out).into()
        }
        Command::Preview { dir, port, open } => preview_command(cli.json, dir, port, open).into(),
        Command::Verify { timing, all } => verify_command(cli.json, timing, all).into(),
        Command::Still {
            scene,
            at,
            dir,
            out,
        } => still_command(cli.json, dir, scene, at, out).into(),
        Command::Check { dir } => check_command(cli.json, dir).into(),
        Command::Layout {
            dir,
            scene,
            min_area,
        } => layout_command(cli.json, dir, scene, min_area).into(),
        Command::Voice {
            dir,
            scene,
            dry_run,
        } => voice_command(cli.json, dir, scene, dry_run).into(),
        Command::Schema { name } => contract_command(
            cli.json,
            "schema",
            name,
            contract::schema,
            contract::schema_index,
        )
        .into(),
        Command::Docs { topic } => contract_command(
            cli.json,
            "docs",
            topic,
            contract::docs,
            contract::docs_index,
        )
        .into(),
    }
}
