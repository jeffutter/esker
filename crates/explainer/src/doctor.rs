use belay_core::{Categorize, Category, Env, Render, Status, Style, Warning};
use serde::Serialize;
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

/// The `doctor --json` document.
#[derive(Serialize, schemars::JsonSchema)]
pub struct DoctorReport {
    ok: bool,
    tools: Vec<ToolReport>,
    #[serde(skip)]
    #[schemars(skip)]
    warnings: Vec<Warning>,
}

impl belay_core::Report for DoctorReport {
    fn status(&self) -> Status {
        if self.ok {
            Status::Done
        } else {
            Status::Findings
        }
    }

    fn warnings(&self) -> &[Warning] {
        &self.warnings
    }
}

impl Render for DoctorReport {
    fn json(&self) -> serde_json::Result<String> {
        serde_json::to_string_pretty(self)
    }

    fn text(&self, _: &Style) -> String {
        let mut out = String::new();
        for t in &self.tools {
            let detail = match (&t.version, &t.error) {
                (Some(v), _) => format!("{v} ({})", t.path.as_deref().unwrap_or("?")),
                (None, Some(e)) => e.clone(),
                (None, None) => String::new(),
            };
            let status = if t.found { "ok     " } else { "missing" };
            out.push_str(&format!("{status} {:<8} {detail}\n", t.name));
        }
        out
    }
}

/// A tool that was located but cannot be run: the environment is broken, which is not a finding
/// about the project.
#[derive(Debug, thiserror::Error)]
#[error("{name} was found but cannot run: {error}")]
pub struct BrokenTool {
    name: &'static str,
    error: String,
}

impl Categorize for BrokenTool {
    fn category(&self) -> Category {
        Category::Unavailable
    }
}

pub fn is_executable(p: &Path) -> bool {
    p.metadata()
        .map(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
        .unwrap_or(false)
}

pub fn find_on_path(name: &str, env: &Env) -> Option<PathBuf> {
    std::env::split_paths(env.get_os("PATH")?)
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

fn ffmpeg(env: &Env) -> ToolReport {
    match find_on_path("ffmpeg", env) {
        Some(p) => probe("ffmpeg", &p, "-version"),
        None => missing("ffmpeg", "not found on PATH; run inside `nix develop`"),
    }
}

/// The browser named by `explicit` (`EXPLAINER_BROWSER`) when set and executable, else the one
/// `doctor --install` put in `cache` (`None` when no cache directory can be located). A set but broken `explicit` does not fall back.
pub fn browser_path(explicit: Option<PathBuf>, cache: Option<&Path>) -> Option<PathBuf> {
    match explicit {
        Some(p) => Some(p).filter(|p| is_executable(p)),
        None => crate::install::installed_browser(cache?),
    }
}

fn browser(explicit: Option<PathBuf>, cache: Option<&Path>) -> ToolReport {
    match explicit {
        None => match cache.and_then(crate::install::installed_browser) {
            Some(p) => probe("browser", &p, "--version"),
            None => missing(
                "browser",
                "EXPLAINER_BROWSER is not set and none is installed; run `explainer doctor --install` (or `nix develop`)",
            ),
        },
        Some(p) => {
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

fn tsc(env: &Env) -> ToolReport {
    for name in ["tsgo", "tsc"] {
        if let Some(p) = find_on_path(name, env) {
            return probe("tsc", &p, "--version");
        }
    }
    missing(
        "tsc",
        "neither tsgo nor tsc found on PATH; `check` skips the type check without one (optional)",
    )
}

/// ffmpeg and browser are required (missing is a finding); tsc is optional.
/// A located tool that failed to run is an unavailable environment.
pub fn verdict(tools: &[ToolReport]) -> Result<Status, BrokenTool> {
    if let Some(t) = tools.iter().find(|t| t.found && t.error.is_some()) {
        return Err(BrokenTool {
            name: t.name,
            error: t.error.clone().unwrap_or_default(),
        });
    }
    let required_missing = tools
        .iter()
        .any(|t| matches!(t.name, "ffmpeg" | "browser") && !t.found);
    Ok(if required_missing {
        Status::Findings
    } else {
        Status::Done
    })
}

/// Probes every tool. `warnings` are notes from earlier steps of the command, such as an install.
pub fn run(
    env: &Env,
    explicit_browser: Option<PathBuf>,
    cache: Option<&Path>,
    warnings: Vec<Warning>,
) -> Result<DoctorReport, BrokenTool> {
    let tools = vec![ffmpeg(env), browser(explicit_browser, cache), tsc(env)];
    let status = verdict(&tools)?;
    Ok(DoctorReport {
        ok: status == Status::Done,
        tools,
        warnings,
    })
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
        assert_eq!(verdict(&ok).unwrap(), Status::Done);
        let no_browser = vec![
            tool("ffmpeg", true, None),
            tool("browser", false, Some("x")),
            tool("tsc", true, None),
        ];
        assert_eq!(verdict(&no_browser).unwrap(), Status::Findings);
        let broken = vec![
            tool("ffmpeg", true, Some("cannot execute")),
            tool("browser", true, None),
        ];
        assert_eq!(
            verdict(&broken).unwrap_err().category(),
            Category::Unavailable
        );
    }
}
