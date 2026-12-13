#![allow(
    clippy::disallowed_methods,
    clippy::disallowed_macros,
    reason = "tests gate on EXPLAINER_BROWSER/ffmpeg from the environment and report skips on stderr; there is no adapter in test code"
)]
//! Runs the real binary: `voice --dry-run` exit codes, and `render` with a provider that must
//! never start and a network that does not exist. Needs ffmpeg; the render test also needs
//! EXPLAINER_BROWSER. Each is skipped with a message when its tools are missing.

mod common;

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn manifest() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn copy_dir(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for e in std::fs::read_dir(from).unwrap() {
        let e = e.unwrap();
        let dest = to.join(e.file_name());
        if e.file_type().unwrap().is_dir() {
            copy_dir(&e.path(), &dest);
        } else {
            std::fs::copy(e.path(), dest).unwrap();
        }
    }
}

fn have_ffmpeg() -> bool {
    Command::new("ffmpeg")
        .arg("-version")
        .output()
        .is_ok_and(|o| o.status.success())
}

struct Project {
    _tmp: tempfile::TempDir,
    dir: PathBuf,
    config: PathBuf,
    log: PathBuf,
}

impl Project {
    fn new(provider: &str) -> Project {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("project");
        copy_dir(&manifest().join("tests/fixtures/voice-basic"), &dir);
        let log = tmp.path().join("calls.log");
        let config = tmp.path().join("config.toml");
        std::fs::write(
            &config,
            format!(
                "[voice.stub]\nspeech = {{ kind = \"command\", run = [\"{provider}\"], call_log = \"{}\" }}\n",
                log.display()
            ),
        )
        .unwrap();
        Project {
            _tmp: tmp,
            dir,
            config,
            log,
        }
    }

    fn voice(&self, args: &[&str]) -> Output {
        common::explainer()
            .arg("voice")
            .arg(&self.dir)
            .args(args)
            .env("EXPLAINER_CONFIG", &self.config)
            .output()
            .unwrap()
    }

    fn calls(&self) -> usize {
        std::fs::read_to_string(&self.log).map_or(0, |s| s.lines().count())
    }
}

#[test]
fn dry_run_exits_1_while_takes_are_missing_or_stale_and_0_when_fresh() {
    if !have_ffmpeg() {
        eprintln!("ffmpeg missing: skipping");
        return;
    }
    let stub = manifest().join("tests/fixtures/voice-basic/stub-provider.sh");
    let p = Project::new(&stub.display().to_string());
    let out = p.voice(&["--dry-run"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&out.stdout).contains("intro: missing"));
    assert_eq!(p.calls(), 0, "a dry run calls no provider");

    let out = p.voice(&[]);
    assert_eq!(
        out.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let out = p.voice(&["--dry-run", "--json"]);
    assert_eq!(out.status.code(), Some(0));
    let json: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(
        json[0],
        serde_json::json!({"scene": "intro", "status": "fresh"})
    );

    let narration = p.dir.join("scenes/outro/narration.xml");
    let text = std::fs::read_to_string(&narration).unwrap();
    std::fs::write(
        &narration,
        text.replace("That is all", "That is everything"),
    )
    .unwrap();
    let out = p.voice(&["--dry-run"]);
    assert_eq!(out.status.code(), Some(1));
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        stdout.contains("outro: stale") && stdout.contains("intro: fresh"),
        "{stdout}"
    );
}

#[test]
fn unreachable_provider_is_unavailable_and_unknown_voice_is_usage() {
    let p = Project::new("/nonexistent/provider");
    let out = p.voice(&[]);
    assert_eq!(out.status.code(), Some(6));
    assert!(String::from_utf8_lossy(&out.stderr).contains("/nonexistent/provider"));
    assert!(!p.dir.join("takes").exists());

    let toml = p.dir.join("video.toml");
    let text = std::fs::read_to_string(&toml).unwrap();
    std::fs::write(&toml, text.replace("\"stub\"", "\"other\"")).unwrap();
    assert_eq!(p.voice(&[]).status.code(), Some(2));
}

/// Rendering reads takes and timing only. With takes on disk, a config whose provider cannot
/// run, and proxies pointing nowhere, `render` still succeeds and starts no provider.
#[test]
fn render_succeeds_with_the_network_off_and_never_calls_a_provider() {
    let browser = std::env::var_os("EXPLAINER_BROWSER");
    if !have_ffmpeg() || browser.is_none() {
        eprintln!("EXPLAINER_BROWSER or ffmpeg missing: skipping render test");
        return;
    }
    let stub = manifest().join("tests/fixtures/voice-basic/stub-provider.sh");
    let p = Project::new(&stub.display().to_string());
    assert_eq!(p.voice(&[]).status.code(), Some(0));
    let calls = p.calls();
    assert_eq!(calls, 4); // intro and outro one call each, middle two

    // Break the provider so any attempt to start it would fail loudly.
    std::fs::write(
        &p.config,
        format!(
            "[voice.stub]\nspeech = {{ kind = \"command\", run = [\"/nonexistent/provider\"], call_log = \"{}\" }}\n",
            p.log.display()
        ),
    )
    .unwrap();
    let frames = tempfile::tempdir().unwrap();
    let out = common::explainer()
        .arg("render")
        .arg(manifest().join("tests/fixtures/render-basic/small.toml"))
        .arg("--frames")
        .arg(frames.path())
        .env("EXPLAINER_CONFIG", &p.config)
        .env("HTTP_PROXY", "http://127.0.0.1:9")
        .env("HTTPS_PROXY", "http://127.0.0.1:9")
        .env("ALL_PROXY", "http://127.0.0.1:9")
        .env_remove("NO_PROXY")
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(frames.path().join("000000.png").is_file());
    assert_eq!(p.calls(), calls, "render must not start a provider");

    // The render path has no route to a provider or an HTTP client.
    let render_src = std::fs::read_to_string(manifest().join("src/render.rs")).unwrap();
    assert!(!render_src.contains("voice") && !render_src.contains("reqwest"));
}
