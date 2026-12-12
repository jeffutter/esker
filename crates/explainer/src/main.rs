mod doctor;
#[cfg(test)]
mod kit_tests;
mod project;
#[cfg(test)]
mod project_tests;
mod render;
#[cfg(test)]
mod render_tests;
#[cfg(test)]
mod runtime_tests;
mod stage;
mod strip;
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
    /// Report whether ffmpeg, the browser and a TypeScript checker are available.
    Doctor {
        /// Download a missing browser (not implemented yet).
        #[arg(long)]
        install: bool,
    },
    /// Render a timing file to an MP4 (or a PNG sequence with --frames).
    Render {
        /// The timing TOML file.
        timing: PathBuf,
        /// MP4 to write (default: the timing file with an .mp4 extension).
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

fn render_command(
    json: bool,
    timing_path: PathBuf,
    out: Option<PathBuf>,
    frames: Option<PathBuf>,
    workers: u32,
    shuffle_seed: Option<u64>,
) -> Exit {
    let fail = |e: render::RenderError| {
        eprintln!("render: {e}");
        e.exit
    };
    let timing = match render::Timing::load(&timing_path) {
        Ok(t) => t,
        Err(e) => return fail(e),
    };
    let (Some(browser), Some(ffmpeg)) = (doctor::browser_path(), doctor::find_on_path("ffmpeg"))
    else {
        eprintln!("render: needs ffmpeg on PATH and EXPLAINER_BROWSER set; run `explainer doctor`");
        return Exit::Environment;
    };
    let output = match frames {
        Some(dir) => render::Output::Frames(dir),
        None => render::Output::Mp4(out.unwrap_or_else(|| timing_path.with_extension("mp4"))),
    };
    let opts = render::Options {
        browser,
        ffmpeg,
        workers: workers as usize,
        output,
        shuffle_seed,
        chunk_frames: render::DEFAULT_CHUNK_FRAMES,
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
                    serde_json::json!({
                        "frames": s.frames,
                        "workers": s.workers,
                        "seconds": s.seconds,
                        "fps_effective": fps,
                        "out": opts.output.path(),
                    })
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
            }
            Exit::Success
        }
    }
}

fn main() -> ProcessExitCode {
    let cli = Cli::parse();
    match cli.command {
        Command::Doctor { install } => {
            if install {
                eprintln!("doctor --install: not implemented yet");
                return Exit::Environment.into();
            }
            doctor::run(cli.json).into()
        }
        Command::Render {
            timing,
            out,
            frames,
            workers,
            shuffle_seed,
        } => render_command(cli.json, timing, out, frames, workers, shuffle_seed).into(),
        Command::Voice {
            dir,
            scene,
            dry_run,
        } => voice_command(cli.json, dir, scene, dry_run).into(),
    }
}
