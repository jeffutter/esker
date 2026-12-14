//! Type-checks scene code with `tsgo` or `tsc` when one is on PATH.
//!
//! Nothing is written into the project: the declarations (`scene.d.ts`, `kit.d.ts`) and a
//! tsconfig go in a temp dir. Scenes import their types by a relative path to `scene.d.ts`
//! (`docs types`), which does not exist in the project, so `rootDirs` merges the project and the
//! temp dir and the import resolves into the temp copy. `/__kit.js` is mapped with `paths`.
//! The project's `scenes/` is a root too: the scene server serves `<project>/lib/` at `../lib/`
//! from a scene, and this makes `scenes/lib/` and `lib/` one directory to the checker.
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

/// The `scene` and `file` of a finding for a diagnostic at `path`, which is relative to the
/// project `dir` or absolute. Shared code in `lib/` belongs to no scene and is reported as
/// `lib`, a reserved scene id. `None` for a file outside both `lib/` and the scenes.
fn locate<'a>(dir: &Path, path: &str, video: &'a Video) -> Option<(&'a str, PathBuf)> {
    // The checker names a file relative to its real working directory, so when the project or
    // lib/ is reached through a symlink only the resolved paths compare. The finding keeps the
    // caller's spelling of the project.
    let lib = dir.join("lib");
    let real = |p: PathBuf| std::fs::canonicalize(p).ok();
    let file = real(dir.to_path_buf()).and_then(|d| real(d.join(path)));
    if let (Some(file), Some(real_lib)) = (file, real(lib.clone()))
        && let Ok(rel) = file.strip_prefix(real_lib)
    {
        return Some(("lib", lib.join(rel)));
    }
    let (id, rel) = scene_of(path, video)?;
    Some((id, dir.join("scenes").join(id).join(rel)))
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
            "rootDirs": [dir, tmp.path(), dir.join("scenes")],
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
        let (scene, file) = locate(&dir, &d.path, video).ok_or_else(|| {
            format!("{name} reported a problem outside the scenes and lib/: {line}")
        })?;
        findings.push(Finding {
            code: "EX-TYPE",
            scene: scene.to_owned(),
            file: file.display().to_string(),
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
