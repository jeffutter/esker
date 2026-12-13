use crate::Exit;
use serde::Serialize;
use std::env;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;

#[derive(Debug, Serialize, PartialEq, schemars::JsonSchema)]
pub struct ToolReport {
    pub name: &'static str,
    pub found: bool,
    pub path: Option<String>,
    pub version: Option<String>,
    pub error: Option<String>,
}

#[derive(Serialize, schemars::JsonSchema)]
pub struct Report {
    ok: bool,
    tools: Vec<ToolReport>,
}

pub fn is_executable(p: &Path) -> bool {
    p.metadata()
        .map(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
        .unwrap_or(false)
}

pub fn find_on_path(name: &str) -> Option<PathBuf> {
    env::split_paths(&env::var_os("PATH")?)
        .map(|d| d.join(name))
        .find(|p| is_executable(p))
}

/// First non-empty line of the version output.
pub fn parse_version_line(output: &str) -> Option<String> {
    output
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty())
        .map(str::to_owned)
}

fn missing(name: &'static str, error: &str) -> ToolReport {
    ToolReport {
        name,
        found: false,
        path: None,
        version: None,
        error: Some(error.to_owned()),
    }
}

/// Run `<path> <flag>` and build the report for a located tool. A tool that
/// was located but cannot be run is `found` with an error (environment failure).
fn probe(name: &'static str, path: &Path, flag: &str) -> ToolReport {
    let mut r = ToolReport {
        name,
        found: true,
        path: Some(path.display().to_string()),
        version: None,
        error: None,
    };
    match Command::new(path).arg(flag).output() {
        Ok(out) if out.status.success() => {
            r.version = parse_version_line(&String::from_utf8_lossy(&out.stdout));
            if r.version.is_none() {
                r.error = Some("version output was empty".into());
            }
        }
        Ok(out) => r.error = Some(format!("{flag} exited with {}", out.status)),
        Err(e) => r.error = Some(format!("cannot execute: {e}")),
    }
    r
}

fn ffmpeg() -> ToolReport {
    match find_on_path("ffmpeg") {
        Some(p) => probe("ffmpeg", &p, "-version"),
        None => missing("ffmpeg", "not found on PATH; run inside `nix develop`"),
    }
}

/// The browser from EXPLAINER_BROWSER when set and executable, else the one `doctor --install`
/// put in the cache. A set but broken EXPLAINER_BROWSER does not fall back.
pub fn browser_path() -> Option<PathBuf> {
    match env::var_os("EXPLAINER_BROWSER").filter(|v| !v.is_empty()) {
        Some(v) => Some(PathBuf::from(v)).filter(|p| is_executable(p)),
        None => crate::install::installed_browser(),
    }
}

fn browser() -> ToolReport {
    match env::var_os("EXPLAINER_BROWSER").filter(|v| !v.is_empty()) {
        None => match crate::install::installed_browser() {
            Some(p) => probe("browser", &p, "--version"),
            None => missing(
                "browser",
                "EXPLAINER_BROWSER is not set and none is installed; run `explainer doctor --install` (or `nix develop`)",
            ),
        },
        Some(v) => {
            let p = PathBuf::from(v);
            if is_executable(&p) {
                probe("browser", &p, "--version")
            } else {
                missing(
                    "browser",
                    &format!(
                        "EXPLAINER_BROWSER={} is not an executable file",
                        p.display()
                    ),
                )
            }
        }
    }
}

fn tsc() -> ToolReport {
    for name in ["tsgo", "tsc"] {
        if let Some(p) = find_on_path(name) {
            return probe("tsc", &p, "--version");
        }
    }
    missing(
        "tsc",
        "neither tsgo nor tsc found on PATH; `check` skips the type check without one (optional)",
    )
}

/// ffmpeg and browser are required (missing is a finding); tsc is optional.
/// A located tool that failed to run is an environment failure.
pub fn exit_for(tools: &[ToolReport]) -> Exit {
    if tools.iter().any(|t| t.found && t.error.is_some()) {
        return Exit::Environment;
    }
    let required_missing = tools
        .iter()
        .any(|t| matches!(t.name, "ffmpeg" | "browser") && !t.found);
    if required_missing {
        Exit::Findings
    } else {
        Exit::Success
    }
}

pub fn run(json: bool) -> Exit {
    let tools = vec![ffmpeg(), browser(), tsc()];
    let exit = exit_for(&tools);
    if json {
        let report = Report {
            ok: exit == Exit::Success,
            tools,
        };
        println!(
            "{}",
            serde_json::to_string_pretty(&report).expect("report serializes")
        );
    } else {
        for t in &tools {
            let detail = match (&t.version, &t.error) {
                (Some(v), _) => format!("{v} ({})", t.path.as_deref().unwrap_or("?")),
                (None, Some(e)) => e.clone(),
                (None, None) => String::new(),
            };
            let status = if t.found { "ok     " } else { "missing" };
            println!("{status} {:<8} {detail}", t.name);
        }
    }
    exit
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tool(name: &'static str, found: bool, error: Option<&str>) -> ToolReport {
        ToolReport {
            name,
            found,
            path: None,
            version: None,
            error: error.map(str::to_owned),
        }
    }

    #[test]
    fn version_line_skips_blank_lines() {
        assert_eq!(
            parse_version_line("\n  ffmpeg version 9\nmore\n").as_deref(),
            Some("ffmpeg version 9")
        );
        assert_eq!(parse_version_line(" \n"), None);
    }

    #[test]
    fn exit_mapping() {
        let ok = vec![
            tool("ffmpeg", true, None),
            tool("browser", true, None),
            tool("tsc", false, Some("x")),
        ];
        assert_eq!(exit_for(&ok), Exit::Success);
        let no_browser = vec![
            tool("ffmpeg", true, None),
            tool("browser", false, Some("x")),
            tool("tsc", true, None),
        ];
        assert_eq!(exit_for(&no_browser), Exit::Findings);
        let broken = vec![
            tool("ffmpeg", true, Some("cannot execute")),
            tool("browser", true, None),
        ];
        assert_eq!(exit_for(&broken), Exit::Environment);
    }
}
