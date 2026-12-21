#![allow(
    clippy::disallowed_methods,
    clippy::disallowed_macros,
    reason = "tests gate on ESKER_BROWSER/ffmpeg from the environment and report skips on stderr; there is no adapter in test code"
)]
//! Runs the real binary: `voice --dry-run` exit codes, and `render` with a provider that must
//! never start and a network that does not exist. Needs ffmpeg; the render test also needs
//! ESKER_BROWSER. Each is skipped with a message when its tools are missing.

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
        common::esker()
            .arg("voice")
            .arg(&self.dir)
            .args(args)
            .env("ESKER_CONFIG", &self.config)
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
fn force_makes_one_fresh_take_again_and_needs_a_scene() {
    if !have_ffmpeg() {
        eprintln!("ffmpeg missing: skipping");
        return;
    }
    let stub = manifest().join("tests/fixtures/voice-basic/stub-provider.sh");
    let p = Project::new(&stub.display().to_string());
    assert_eq!(p.voice(&[]).status.code(), Some(0));
    let calls = p.calls();

    for args in [
        &["--force"][..],
        &["--scene", "intro", "--force", "--dry-run"],
    ] {
        assert_eq!(p.voice(args).status.code(), Some(2), "{args:?}");
    }
    assert_eq!(p.calls(), calls, "a rejected command calls no provider");

    let modified = |id: &str| {
        std::fs::metadata(p.dir.join(format!("takes/{id}.wav")))
            .unwrap()
            .modified()
            .unwrap()
    };
    let before = ["intro", "middle", "outro"].map(modified);
    let out = p.voice(&["--scene", "intro", "--force"]);
    assert_eq!(out.status.code(), Some(0), "{out:?}");
    assert_eq!(
        String::from_utf8_lossy(&out.stdout).trim(),
        "intro: generated"
    );
    assert!(p.calls() > calls);
    let after = ["intro", "middle", "outro"].map(modified);
    assert_ne!(after[0], before[0]);
    assert_eq!(after[1..], before[1..]);
}

#[test]
fn a_silent_scene_has_nothing_to_voice_and_an_unknown_one_is_not_found() {
    // No ffmpeg gate: none of this reaches the provider.
    let p = Project::new("/nonexistent/provider");
    let toml = p.dir.join("video.toml");
    let mut text = std::fs::read_to_string(&toml).unwrap();
    text.push_str("\n[[scene]]\nid = \"b\"\nduration = \"2s\"\n");
    std::fs::write(&toml, text).unwrap();
    std::fs::create_dir_all(p.dir.join("takes")).unwrap();
    std::fs::write(p.dir.join("takes/b.words.json"), "{}").unwrap();

    for args in [
        &["--scene", "b"][..],
        &["--scene", "b", "--dry-run"],
        &["--scene", "b", "--force"],
    ] {
        let out = p.voice(args);
        assert_eq!(out.status.code(), Some(0), "{args:?}: {out:?}");
        assert_eq!(
            String::from_utf8_lossy(&out.stdout),
            "b: silent, nothing to voice\n"
        );
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(!stderr.contains("has no scene"), "{stderr}");
    }

    let out = p.voice(&["--scene", "nope", "--json"]);
    assert!(!out.status.success());
    let all = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(
        all.contains("not_found") && all.contains("no scene \\\"nope\\\" in video.toml"),
        "{all}"
    );
    assert_eq!(p.calls(), 0);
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
    let browser = std::env::var_os("ESKER_BROWSER");
    if !have_ffmpeg() || browser.is_none() {
        eprintln!("ESKER_BROWSER or ffmpeg missing: skipping render test");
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
    let out = common::esker()
        .arg("render")
        .arg(manifest().join("tests/fixtures/render-basic/small.toml"))
        .arg("--frames")
        .arg(frames.path())
        .env("ESKER_CONFIG", &p.config)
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

/// A fake HTTP proxy: answers every request with 500 and records each request line.
fn fake_proxy() -> (String, std::sync::Arc<std::sync::Mutex<Vec<String>>>) {
    use std::io::{BufRead, BufReader, Write};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = format!("http://{}", listener.local_addr().unwrap());
    let seen = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let log = seen.clone();
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let log = log.clone();
            std::thread::spawn(move || {
                let mut reader = BufReader::new(stream.try_clone().unwrap());
                let mut line = String::new();
                if reader.read_line(&mut line).is_ok() && !line.is_empty() {
                    log.lock().unwrap().push(line.trim().to_string());
                }
                let mut stream = stream;
                let _ = stream.write_all(
                    b"HTTP/1.1 500 Proxy Test\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                );
            });
        }
    });
    (addr, seen)
}

fn http_provider_project(scheme: &str) -> Project {
    let p = Project::new("unused");
    std::fs::write(
        &p.config,
        format!(
            "[voice.stub]\nspeech = {{ kind = \"openai-speech\", base_url = \"{scheme}://speech.invalid:8123\", model = \"m\" }}\n"
        ),
    )
    .unwrap();
    p
}

#[test]
fn http_providers_go_through_http_proxy_unless_no_proxy_matches() {
    if !have_ffmpeg() {
        eprintln!("ffmpeg missing: skipping");
        return;
    }
    let run = |p: &Project, proxy: &str, no_proxy: &str| {
        common::esker()
            .arg("voice")
            .arg(&p.dir)
            .env("ESKER_CONFIG", &p.config)
            .env("HTTP_PROXY", proxy)
            .env("HTTPS_PROXY", proxy)
            .env("https_proxy", proxy)
            .env("http_proxy", proxy)
            .env("NO_PROXY", no_proxy)
            .env("no_proxy", no_proxy)
            .output()
            .unwrap()
    };

    let (proxy, seen) = fake_proxy();
    let p = http_provider_project("http");
    run(&p, &proxy, "");
    let lines = seen.lock().unwrap().clone();
    assert!(
        lines
            .iter()
            .any(|l| l.starts_with("POST http://speech.invalid:8123/v1/audio/speech")),
        "the proxy should have received the speech request, saw {lines:?}"
    );

    let (proxy, seen) = fake_proxy();
    let p = http_provider_project("https");
    run(&p, &proxy, "");
    let lines = seen.lock().unwrap().clone();
    assert!(
        lines
            .iter()
            .any(|l| l.starts_with("CONNECT speech.invalid:8123")),
        "HTTPS should tunnel through the proxy with CONNECT, saw {lines:?}"
    );

    let (proxy, seen) = fake_proxy();
    let p = http_provider_project("http");
    run(&p, &proxy, "speech.invalid");
    assert!(
        seen.lock().unwrap().is_empty(),
        "NO_PROXY must bypass the proxy, saw {:?}",
        seen.lock().unwrap()
    );
}
