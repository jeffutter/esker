use belay_core::{
    Diagnostics, Env, Format, FormatReason, FormatReport, PathReport, Render, Status, Style,
    Warning,
};
use serde::Serialize;
use std::collections::BTreeMap;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;

#[derive(Debug, Serialize, PartialEq, schemars::JsonSchema)]
pub struct ToolReport {
    #[serde(skip)]
    #[schemars(skip)]
    pub name: &'static str,
    pub found: bool,
    pub path: Option<String>,
    pub version: Option<String>,
    pub error: Option<String>,
}

/// The `doctor` report: belay's [`Diagnostics`] (format, config, cache, problems) with one fact
/// per program, plus notes from earlier steps of the command such as an install.
pub struct DoctorReport {
    diagnostics: Diagnostics,
    warnings: Vec<Warning>,
}

impl belay_core::Report for DoctorReport {
    fn status(&self) -> Status {
        self.diagnostics.status()
    }

    fn warnings(&self) -> &[Warning] {
        &self.warnings
    }
}

impl Render for DoctorReport {
    fn json(&self) -> serde_json::Result<String> {
        serde_json::to_string_pretty(&self.diagnostics)
    }

    fn text(&self, style: &Style) -> String {
        let mut out = self.diagnostics.text(style);
        out.push('\n');
        out
    }
}

/// The shape `doctor --json` prints. `Diagnostics` does not derive `JsonSchema`, so this mirrors
/// it; a unit test keeps the two in step.
#[derive(schemars::JsonSchema)]
#[schemars(deny_unknown_fields)]
#[allow(
    dead_code,
    reason = "exists only to derive the JSON schema; its fields are never read"
)]
pub struct DoctorSchema {
    format: Option<FormatSchema>,
    config: Option<PathSchema>,
    cache: Option<PathSchema>,
    /// One entry for each missing or broken required program.
    problems: Option<Vec<String>>,
    ffmpeg: ToolReport,
    browser: ToolReport,
    /// Optional: its absence is a fact, not a problem.
    tsc: ToolReport,
}

#[derive(schemars::JsonSchema)]
#[allow(
    dead_code,
    reason = "exists only to derive the JSON schema; its fields are never read"
)]
struct FormatSchema {
    /// `json` or `text`.
    format: String,
    /// `flag`, `variable`, `terminal`, `not_terminal`, or `{"marker": name}`.
    reason: serde_json::Value,
}

#[derive(schemars::JsonSchema)]
#[allow(
    dead_code,
    reason = "exists only to derive the JSON schema; its fields are never read"
)]
struct PathSchema {
    path: String,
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

/// The first line of `<browser> --version`, for keys that must change when the browser does.
pub fn browser_version(path: &Path) -> Result<String, String> {
    let r = probe("browser", path, "--version");
    match (r.version, r.error) {
        (Some(v), None) => Ok(v),
        (_, Some(e)) => Err(e),
        (None, None) => Err("no version output".into()),
    }
}

fn ffmpeg(env: &Env) -> ToolReport {
    match find_on_path("ffmpeg", env) {
        Some(p) => probe("ffmpeg", &p, "-version"),
        None => missing("ffmpeg", "not found on PATH; run inside `nix develop`"),
    }
}

/// The browser named by `explicit` (`ESKER_BROWSER`) when set and executable, else the one
/// `doctor --install` put in `cache` (`None` when no cache directory can be located). A set but broken `explicit` does not fall back.
pub fn browser_path(explicit: Option<PathBuf>, cache: Option<&Path>) -> Option<PathBuf> {
    match explicit {
        Some(p) => Some(p).filter(|p| is_executable(p)),
        None => crate::install::installed_browser(cache?),
    }
}

/// `--version` only proves the binary runs. Launch it for real, so a browser that executes but
/// cannot start (a sandbox denying Chromium its mach ports) is reported with the reason.
fn launch_checked(mut r: ToolReport) -> ToolReport {
    if r.error.is_some() {
        return r;
    }
    let Some(path) = r.path.as_deref().map(PathBuf::from) else {
        return r;
    };
    let cause = match belay_cli::run_async(crate::stage::smoke(&path)) {
        Ok(Ok(())) => return r,
        Ok(Err(crate::stage::StageError::Launch(m))) => m,
        Ok(Err(e)) => e.to_string(),
        Err(e) => e.to_string(),
    };
    r.error = Some(format!("launch failed: {cause}"));
    r
}

fn browser(explicit: Option<PathBuf>, cache: Option<&Path>) -> ToolReport {
    launch_checked(browser_version_probe(explicit, cache))
}

fn browser_version_probe(explicit: Option<PathBuf>, cache: Option<&Path>) -> ToolReport {
    match explicit {
        None => match cache.and_then(crate::install::installed_browser) {
            Some(p) => probe("browser", &p, "--version"),
            None => missing(
                "browser",
                "ESKER_BROWSER is not set and none is installed; run `esker doctor --install` (or `nix develop`)",
            ),
        },
        Some(p) => {
            if is_executable(&p) {
                probe("browser", &p, "--version")
            } else {
                missing(
                    "browser",
                    &format!("ESKER_BROWSER={} is not an executable file", p.display()),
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

/// A problem for each required program (ffmpeg, browser) that is missing or located but cannot
/// run. tsc is optional, so its state is a fact only.
fn problems(tools: &[&ToolReport]) -> Vec<String> {
    tools
        .iter()
        .filter(|t| matches!(t.name, "ffmpeg" | "browser"))
        .filter_map(|t| match (t.found, &t.error) {
            (false, e) => Some(format!(
                "{}: {}",
                t.name,
                e.as_deref().unwrap_or("not found")
            )),
            (true, Some(e)) => Some(format!("{} was found but cannot run: {e}", t.name)),
            (true, None) => None,
        })
        .collect()
}

/// Probes every tool. `warnings` are notes from earlier steps of the command, such as an install.
/// A path that cannot be resolved is left out of the report.
pub fn run(
    env: &Env,
    explicit_browser: Option<PathBuf>,
    cache: Option<&Path>,
    config: Option<&Path>,
    format: (Format, FormatReason),
    warnings: Vec<Warning>,
) -> DoctorReport {
    let (ffmpeg, browser, tsc) = (ffmpeg(env), browser(explicit_browser, cache), tsc(env));
    let problems = problems(&[&ffmpeg, &browser, &tsc]);
    let fact = |t: &ToolReport| serde_json::to_value(t).expect("a ToolReport serializes");
    let tool_fields = BTreeMap::from([
        ("ffmpeg".to_owned(), fact(&ffmpeg)),
        ("browser".to_owned(), fact(&browser)),
        ("tsc".to_owned(), fact(&tsc)),
    ]);
    DoctorReport {
        diagnostics: Diagnostics {
            format: Some(FormatReport {
                format: format.0,
                reason: format.1,
            }),
            config: config.map(PathReport::new),
            cache: cache.map(PathReport::new),
            problems,
            tool_fields,
            ..Diagnostics::default()
        },
        warnings,
    }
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
    fn required_missing_or_broken_is_a_problem_and_optional_tsc_is_not() {
        let ok = [
            tool("ffmpeg", true, None),
            tool("browser", true, None),
            tool("tsc", false, Some("x")),
        ];
        assert!(problems(&ok.iter().collect::<Vec<_>>()).is_empty());
        let no_browser = [
            tool("ffmpeg", true, None),
            tool("browser", false, Some("gone")),
        ];
        let p = problems(&no_browser.iter().collect::<Vec<_>>());
        assert_eq!(p, vec!["browser: gone".to_owned()]);
        let broken = [
            tool("ffmpeg", true, Some("cannot execute")),
            tool("browser", true, None),
        ];
        let p = problems(&broken.iter().collect::<Vec<_>>());
        assert_eq!(
            p,
            vec!["ffmpeg was found but cannot run: cannot execute".to_owned()]
        );
    }

    #[test]
    fn schema_lists_every_key_a_report_prints() {
        let env = crate::runtime_tests::process_env();
        let report = run(
            &env,
            None,
            Some(Path::new("/c")),
            Some(Path::new("/cfg")),
            (Format::Json, FormatReason::Flag),
            vec![],
        );
        let printed: serde_json::Value = serde_json::from_str(&report.json().unwrap()).unwrap();
        let schema = serde_json::to_value(schemars::schema_for!(DoctorSchema)).unwrap();
        let props = schema["properties"].as_object().unwrap();
        for key in printed.as_object().unwrap().keys() {
            assert!(props.contains_key(key), "schema lacks {key}");
        }
        let required: Vec<_> = schema["required"]
            .as_array()
            .unwrap()
            .iter()
            .map(|k| k.as_str().unwrap())
            .collect();
        for key in required {
            assert!(printed.get(key).is_some(), "report lacks required {key}");
        }
    }
}
