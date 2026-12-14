//! Type-checks scene code with `tsgo` or `tsc` when one is on PATH.
//!
//! Nothing is written into the project: the declarations (`scene.d.ts`, `kit.d.ts`) and a
//! tsconfig go in a temp dir. Scenes import their types by a relative path to `scene.d.ts`
//! (`docs types`), which does not exist in the project, so `rootDirs` merges the project and the
//! temp dir and the import resolves into the temp copy. `/__kit.js` is mapped with `paths`.
//! The checker runs with the project as its working directory and `--pretty false`, whose
//! diagnostics are one `path(line,col): error TSnnnn: message` line each.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use crate::check::{Finding, rule};
use crate::doctor::find_on_path;
use crate::project::Video;

const TIMEOUT: Duration = Duration::from_secs(120);

pub struct Outcome {
    /// The checker that ran, or `None` when neither `tsgo` nor `tsc` is on PATH.
    pub checker: Option<String>,
    pub findings: Vec<Finding>,
}

/// One parsed diagnostic line.
#[derive(Debug, PartialEq)]
pub(crate) struct Diagnostic {
    pub path: String,
    pub line: usize,
    pub col: usize,
    pub message: String,
}

/// Parses `path(line,col): error TS2322: text`. Continuation lines (indented) and anything else
/// return `None`.
pub(crate) fn parse_diagnostic(line: &str) -> Option<Diagnostic> {
    let (head, rest) = line.split_once("): error TS")?;
    let (path, pos) = head.rsplit_once('(')?;
    let (l, c) = pos.split_once(',')?;
    Some(Diagnostic {
        path: path.to_owned(),
        line: l.trim().parse().ok()?,
        col: c.trim().parse().ok()?,
        message: format!("TS{rest}"),
    })
}

/// The scene whose directory `scenes/<id>/` holds the diagnostic's file, and the file's path
/// inside that directory. Helper modules a scene imports live there too.
fn scene_of<'a>(path: &str, video: &'a Video) -> Option<(&'a str, String)> {
    let path = path.replace('\\', "/");
    video.scenes.iter().find_map(|s| {
        let prefix = format!("scenes/{}/", s.id);
        let rest = if let Some(r) = path.strip_prefix(&prefix) {
            r
        } else {
            let at = path.find(&format!("/{prefix}"))?;
            &path[at + 1 + prefix.len()..]
        };
        (!rest.is_empty()).then(|| (s.id.as_str(), rest.to_owned()))
    })
}

/// Type-checks every existing scene. `Err` is an environment failure: the checker could not be
/// run or its output was not understood, which must not read as a pass.
pub fn run(dir: &Path, video: &Video, env: &belay_core::Env) -> Result<Outcome, String> {
    let Some((name, checker)) = ["tsgo", "tsc"]
        .into_iter()
        .find_map(|n| find_on_path(n, env).map(|p| (n, p)))
    else {
        return Ok(Outcome {
            checker: None,
            findings: Vec::new(),
        });
    };
    let dir = std::path::absolute(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let scenes: Vec<PathBuf> = video
        .scenes
        .iter()
        .map(|s| dir.join("scenes").join(&s.id).join("scene.ts"))
        .filter(|p| p.is_file())
        .collect();
    let done = |findings| {
        Ok(Outcome {
            checker: Some(name.to_owned()),
            findings,
        })
    };
    if scenes.is_empty() {
        return done(Vec::new());
    }

    let tmp = tempfile::tempdir().map_err(|e| format!("tempdir: {e}"))?;
    let write = |file: &str, text: &str| {
        std::fs::write(tmp.path().join(file), text).map_err(|e| format!("{file}: {e}"))
    };
    write("scene.d.ts", crate::contract::SCENE_DTS)?;
    write("kit.d.ts", crate::stage::KIT_DTS)?;
    let tsconfig = serde_json::json!({
        "compilerOptions": {
            "strict": true,
            "noEmit": true,
            "allowImportingTsExtensions": true,
            "module": "esnext",
            "moduleResolution": "bundler",
            "target": "es2022",
            "lib": ["es2022", "dom"],
            "rootDirs": [dir, tmp.path()],
            "paths": { "/__kit.js": [tmp.path().join("kit.d.ts")] }
        },
        "include": scenes,
    });
    write("tsconfig.json", &tsconfig.to_string())?;

    // Output goes to a file so a chatty checker cannot fill a pipe while this waits.
    let out_path = tmp.path().join("out.txt");
    let out_file = std::fs::File::create(&out_path).map_err(|e| format!("out.txt: {e}"))?;
    let mut child = Command::new(&checker)
        .arg("-p")
        .arg(tmp.path().join("tsconfig.json"))
        .args(["--pretty", "false"])
        .current_dir(&dir)
        .stdin(Stdio::null())
        .stdout(out_file)
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("cannot run {name}: {e}"))?;
    let started = Instant::now();
    let status = loop {
        match child.try_wait().map_err(|e| format!("{name}: {e}"))? {
            Some(s) => break s,
            None if started.elapsed() > TIMEOUT => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(format!("{name} did not finish in {}s", TIMEOUT.as_secs()));
            }
            None => std::thread::sleep(Duration::from_millis(20)),
        }
    };
    let text = std::fs::read_to_string(&out_path).map_err(|e| format!("{name} output: {e}"))?;
    if status.success() {
        return done(Vec::new());
    }

    let mut findings = Vec::new();
    for line in text.lines().filter(|l| !l.trim().is_empty()) {
        if line.starts_with(char::is_whitespace) {
            continue; // continuation of the previous diagnostic
        }
        let d = parse_diagnostic(line)
            .ok_or_else(|| format!("{name} reported something unexpected: {line}"))?;
        let (id, rel) = scene_of(&d.path, video)
            .ok_or_else(|| format!("{name} reported a problem outside the scenes: {line}"))?;
        findings.push(Finding {
            code: "EX-TYPE",
            scene: id.to_owned(),
            file: dir.join("scenes").join(id).join(rel).display().to_string(),
            line: d.line,
            col: d.col,
            message: d.message,
            use_instead: rule("EX-TYPE").use_instead,
        });
    }
    if findings.is_empty() {
        return Err(format!("{name} exited with {status} and no diagnostics"));
    }
    done(findings)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_a_diagnostic_line() {
        let d =
            parse_diagnostic("scenes/x/scene.ts(3,7): error TS2322: Type 'a' is not 'b'.").unwrap();
        assert_eq!(d.path, "scenes/x/scene.ts");
        assert_eq!((d.line, d.col), (3, 7));
        assert_eq!(d.message, "TS2322: Type 'a' is not 'b'.");
    }

    #[test]
    fn paths_with_parens_keep_them() {
        let d = parse_diagnostic("/p (1)/scenes/x/scene.ts(10,2): error TS1005: ';' expected.")
            .unwrap();
        assert_eq!(d.path, "/p (1)/scenes/x/scene.ts");
        assert_eq!((d.line, d.col), (10, 2));
    }

    #[test]
    fn other_lines_are_not_diagnostics() {
        assert_eq!(parse_diagnostic("error TS5023: Unknown option"), None);
        assert_eq!(parse_diagnostic("  Type 'x' is not assignable"), None);
        assert_eq!(parse_diagnostic(""), None);
    }
}
