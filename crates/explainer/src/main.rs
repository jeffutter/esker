mod doctor;
#[cfg(test)]
mod runtime_tests;
#[allow(dead_code)]
mod stage;
mod strip;

use clap::{Parser, Subcommand};
use std::process::ExitCode as ProcessExitCode;

/// Exit codes shared by every command (PLAN "CLI").
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Exit {
    Success = 0,
    Findings = 1,
    /// Bad usage is produced by clap itself; listed here so the table is complete.
    #[allow(dead_code)]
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
    }
}
