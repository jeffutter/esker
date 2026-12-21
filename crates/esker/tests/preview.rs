#![allow(
    clippy::disallowed_methods,
    clippy::disallowed_macros,
    reason = "tests gate on ESKER_BROWSER/ffmpeg from the environment and report skips on stderr; there is no adapter in test code"
)]
//! Runs `esker preview` as a process. The browser test is skipped with a message when
//! ESKER_BROWSER is not set; the server routes are tested in src/preview_tests.rs.
mod common;

use chromiumoxide::browser::{Browser, BrowserConfig};
use chromiumoxide::cdp::browser_protocol::page::CaptureScreenshotFormat;
use chromiumoxide::page::Page;
use futures::StreamExt;
use std::io::{BufRead, BufReader};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};
use tokio::task::JoinHandle;

fn bin() -> Command {
    common::esker()
}

fn init(tmp: &Path) -> PathBuf {
    let dir = tmp.join("proj");
    let out = bin().arg("init").arg(&dir).output().unwrap();
    assert_eq!(out.status.code(), Some(0), "{out:?}");
    dir
}

/// A running `esker preview`, killed when dropped.
struct Preview {
    child: Child,
    url: String,
}

impl Drop for Preview {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn preview(dir: &Path) -> Preview {
    preview_with(dir, bin())
}

fn preview_with(dir: &Path, mut cmd: Command) -> Preview {
    let mut child = cmd
        .args(["--json", "preview"])
        .arg(dir)
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut line = String::new();
    BufReader::new(child.stdout.take().unwrap())
        .read_line(&mut line)
        .unwrap();
    let v: serde_json::Value = serde_json::from_str(&line).expect(&line);
    Preview {
        child,
        url: v["url"].as_str().unwrap().to_string(),
    }
}

#[test]
fn preview_prints_a_loopback_url_that_serves_the_player() {
    let tmp = tempfile::tempdir().unwrap();
    let p = preview(&init(tmp.path()));
    assert!(p.url.starts_with("http://127.0.0.1:"), "{}", p.url);
    let page = reqwest::blocking::get(&p.url).unwrap();
    assert_eq!(page.status(), 200);
    assert!(page.text().unwrap().contains("player.js"));
}

#[test]
fn preview_of_a_directory_without_a_project_is_invalid_exit_four() {
    let tmp = tempfile::tempdir().unwrap();
    let o = bin().arg("preview").arg(tmp.path()).output().unwrap();
    assert_eq!(o.status.code(), Some(4), "{o:?}");
    assert!(String::from_utf8_lossy(&o.stderr).contains("video.toml"));
}

#[test]
fn preview_port_in_use_is_unavailable_exit_six() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = init(tmp.path());
    let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = l.local_addr().unwrap().port().to_string();
    let o = bin()
        .args(["preview", "--port", &port])
        .arg(&dir)
        .output()
        .unwrap();
    assert_eq!(o.status.code(), Some(6), "{o:?}");
}

fn browser_path() -> Option<PathBuf> {
    let p = std::env::var_os("ESKER_BROWSER").filter(|v| !v.is_empty());
    if p.is_none() {
        eprintln!("ESKER_BROWSER missing: skipping preview browser test");
    }
    p.map(PathBuf::from)
}

/// Starts the browser and opens `url`. The returned task drives the CDP connection; abort it
/// after closing the browser.
async fn open(browser_path: &Path, profile: &Path, url: &str) -> (Browser, JoinHandle<()>, Page) {
    let config = BrowserConfig::builder()
        .chrome_executable(browser_path)
        .arg("hide-scrollbars")
        .window_size(1400, 900)
        .viewport(None)
        .user_data_dir(profile)
        .build()
        .unwrap();
    let (browser, mut events) = Browser::launch(config).await.unwrap();
    let handler = tokio::spawn(async move { while events.next().await.is_some() {} });
    let page = browser.new_page(url).await.unwrap();
    (browser, handler, page)
}

async fn eval<T: serde::de::DeserializeOwned>(page: &Page, js: &str) -> T {
    page.evaluate(js).await.unwrap().into_value().unwrap()
}

/// Like `eval`, but an evaluation error is `None`.
async fn try_eval<T: serde::de::DeserializeOwned>(page: &Page, js: &str) -> Option<T> {
    page.evaluate(js).await.ok()?.into_value().ok()
}

/// Polls `js` until it is true. Evaluation errors count as "not yet": while a reload swaps
/// execution contexts, CDP answers -32000 "Cannot find context with specified id".
async fn wait_for(page: &Page, js: &str) {
    let deadline = Instant::now() + Duration::from_secs(20);
    while try_eval::<bool>(page, js).await != Some(true) {
        assert!(Instant::now() < deadline, "timed out waiting for {js}");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

/// The scene's pixels only: the player's own controls (focus rings and the like) are not
/// part of what must be order independent.
async fn shot(page: &Page) -> Vec<u8> {
    page.find_element("#viewport")
        .await
        .unwrap()
        .screenshot(CaptureScreenshotFormat::Png)
        .await
        .unwrap()
}

/// Seeks the player to `scene` at `ms` and returns a screenshot of the scene.
async fn seek_shot(page: &Page, scene: &str, ms: u32) -> Vec<u8> {
    let js = format!("window.__preview.seek('{scene}', {ms}).then(() => true)");
    assert!(eval::<bool>(page, &js).await);
    // One more frame so the compositor has painted what __seek set.
    eval::<bool>(
        page,
        "new Promise(r => requestAnimationFrame(() => r(true)))",
    )
    .await;
    shot(page).await
}

#[test]
fn preview_scrubbing_is_order_independent_and_an_edit_reloads_the_page() {
    let Some(browser_path) = browser_path() else {
        return;
    };
    let tmp = tempfile::tempdir().unwrap();
    let dir = init(tmp.path());
    let p = preview(&dir);
    let profile = tempfile::tempdir().unwrap();
    tokio::runtime::Runtime::new().unwrap().block_on(async {
        let (mut browser, handler, page) = open(&browser_path, profile.path(), &p.url).await;
        wait_for(&page, "!!window.__preview && window.__preview.state().loaded === 'intro'").await;

        // Criterion: the picture at A is the same before and after visiting B.
        let a1 = seek_shot(&page, "intro", 2400).await;
        let b = seek_shot(&page, "intro", 300).await;
        let c = seek_shot(&page, "kit", 1500).await;
        let a2 = seek_shot(&page, "intro", 2400).await;
        assert!(a1 == a2, "intro at 2400 ms differs after visiting other times");
        assert!(a1 != b && a1 != c, "different times should look different");

        // An edit to a scene reloads the page, back at the same scene and time.
        eval::<bool>(&page, "window.__marker = 1; true").await;
        let scene = dir.join("scenes/intro/scene.ts");
        let src = std::fs::read_to_string(&scene).unwrap();
        assert!(src.contains("A sample esker"));
        std::fs::write(&scene, src.replace("A sample esker", "An edited title")).unwrap();
        wait_for(&page, "window.__marker === undefined && window.__preview && window.__preview.state().loaded === 'intro'").await;
        wait_for(&page, "window.__preview.state().t === 2400").await;
        let shows_edit = r#"(() => {
            const doc = document.getElementById('frame').contentDocument;
            return [...doc.querySelectorAll('*')].some(e => e.shadowRoot && e.shadowRoot.textContent.includes('An edited title'));
        })()"#;
        wait_for(&page, shows_edit).await;

        let _ = browser.close().await;
        handler.abort();
    });
}

fn comments_on_disk(dir: &Path) -> serde_json::Value {
    let text = std::fs::read_to_string(dir.join("comments.json")).unwrap();
    serde_json::from_str(&text).unwrap()
}

const MARKER_STATUS: &str =
    "document.querySelector('.marker') && document.querySelector('.marker').dataset.status";

#[test]
fn preview_adds_resolves_and_reopens_a_comment_through_the_page() {
    let Some(browser_path) = browser_path() else {
        return;
    };
    let tmp = tempfile::tempdir().unwrap();
    let dir = init(tmp.path());
    let p = preview(&dir);
    let profile = tempfile::tempdir().unwrap();
    tokio::runtime::Runtime::new().unwrap().block_on(async {
        let (mut browser, handler, page) = open(&browser_path, profile.path(), &p.url).await;
        wait_for(
            &page,
            "!!window.__preview && window.__preview.state().loaded === 'intro'",
        )
        .await;
        // A reload would clear this; comments must not cause one.
        eval::<bool>(&page, "window.__marker = 1; true").await;

        let js = "window.__preview.seek('intro', 1500).then(() => true)";
        assert!(eval::<bool>(&page, js).await);
        page.find_element("#comment-add")
            .await
            .unwrap()
            .click()
            .await
            .unwrap();
        page.find_element("#comment-text")
            .await
            .unwrap()
            .click()
            .await
            .unwrap()
            .type_str("title is too small")
            .await
            .unwrap();
        page.find_element("#comment-save")
            .await
            .unwrap()
            .click()
            .await
            .unwrap();
        wait_for(&page, &format!("{MARKER_STATUS} === 'open'")).await;
        let c = comments_on_disk(&dir);
        assert_eq!(c[0]["scene"], "intro");
        assert_eq!(c[0]["time_ms"], 1500);
        assert_eq!(c[0]["text"], "title is too small");
        assert_eq!(c[0]["status"], "open");

        // Click the marker, resolve with a note.
        page.find_element(".marker")
            .await
            .unwrap()
            .click()
            .await
            .unwrap();
        page.find_element("#marker-note-input")
            .await
            .unwrap()
            .click()
            .await
            .unwrap()
            .type_str("made it bigger")
            .await
            .unwrap();
        page.find_element("#marker-action")
            .await
            .unwrap()
            .click()
            .await
            .unwrap();
        wait_for(&page, &format!("{MARKER_STATUS} === 'addressed'")).await;
        let c = comments_on_disk(&dir);
        assert_eq!(c[0]["status"], "addressed");
        assert_eq!(c[0]["note"], "made it bigger");

        // The detail stays open on the same comment; the button now reopens it.
        wait_for(
            &page,
            "document.getElementById('marker-action').textContent === 'Reopen'",
        )
        .await;
        page.find_element("#marker-action")
            .await
            .unwrap()
            .click()
            .await
            .unwrap();
        wait_for(&page, &format!("{MARKER_STATUS} === 'reopened'")).await;
        assert_eq!(comments_on_disk(&dir)[0]["status"], "reopened");

        assert!(
            eval::<bool>(&page, "window.__marker === 1").await,
            "saving comments must not reload the page"
        );
        let _ = browser.close().await;
        handler.abort();
    });
}

/// A silent 16 bit mono PCM WAV of `ms` milliseconds.
fn silent_wav(ms: u32) -> Vec<u8> {
    let rate = 8000u32;
    let data = rate * ms / 1000 * 2;
    let mut b = Vec::new();
    b.extend(b"RIFF");
    b.extend((36 + data).to_le_bytes());
    b.extend(b"WAVEfmt ");
    b.extend(16u32.to_le_bytes());
    b.extend(1u16.to_le_bytes());
    b.extend(1u16.to_le_bytes());
    b.extend(rate.to_le_bytes());
    b.extend((rate * 2).to_le_bytes());
    b.extend(2u16.to_le_bytes());
    b.extend(16u16.to_le_bytes());
    b.extend(b"data");
    b.extend(data.to_le_bytes());
    b.extend(vec![0u8; data as usize]);
    b
}

/// What the player did between a click on Play and the end of the scene.
#[derive(Debug, serde::Deserialize)]
struct Playback {
    /// The scene time of every animation frame.
    samples: Vec<u32>,
    /// How many times the take started to sound.
    playing: u32,
}

/// Seeks to `from`, clicks Play (a real click: audio needs the user gesture) and waits for the
/// player to stop at the end of the scene.
async fn play_from(page: &Page, from: u32, duration: u32) -> Playback {
    let js = format!("window.__preview.seek('intro', {from}).then(() => true)");
    assert!(eval::<bool>(page, &js).await);
    let record = r#"(() => {
        const log = window.__log = { samples: [], playing: 0 };
        document.getElementById('audio').onplaying = () => log.playing++;
        const sample = () => {
            if (window.__log !== log) return;
            log.samples.push(window.__preview.state().t);
            requestAnimationFrame(sample);
        };
        sample();
        return true;
    })()"#;
    assert!(eval::<bool>(page, record).await);
    page.find_element("#play")
        .await
        .unwrap()
        .click()
        .await
        .unwrap();
    let done = format!(
        "window.__preview.state().t === {duration} && document.getElementById('play').textContent === 'Play'"
    );
    wait_for(page, &done).await;
    eval(page, "window.__log").await
}

#[test]
fn preview_plays_the_tail_past_the_end_of_the_take_on_the_wall_clock() {
    let Some(browser_path) = browser_path() else {
        return;
    };
    let tmp = tempfile::tempdir().unwrap();
    let dir = init(tmp.path());
    std::fs::create_dir_all(dir.join("takes")).unwrap();
    std::fs::write(dir.join("takes/intro.wav"), silent_wav(1000)).unwrap();
    let toml = dir.join("video.toml");
    let text = std::fs::read_to_string(&toml).unwrap();
    assert!(text.contains("id = \"intro\""));
    let text = text.replace("id = \"intro\"", "id = \"intro\"\ntail_ms = 3000");
    std::fs::write(&toml, text).unwrap();
    let p = preview(&dir);
    let profile = tempfile::tempdir().unwrap();
    tokio::runtime::Runtime::new().unwrap().block_on(async {
        let (mut browser, handler, page) = open(&browser_path, profile.path(), &p.url).await;
        wait_for(
            &page,
            "!!window.__preview && window.__preview.state().loaded === 'intro' && document.getElementById('audio').duration > 0",
        )
        .await;
        let duration: u32 = eval(&page, "Number(document.getElementById('scrub').max)").await;
        assert!(duration >= 4000, "the take plus its tail: {duration}");

        // Past the take's end the rest of the scene plays silently from where the scrubber is.
        let tail = play_from(&page, 2000, duration).await;
        assert!(tail.samples.iter().all(|&t| t >= 2000), "{tail:?}");
        assert!(tail.samples.is_sorted(), "{tail:?}");
        assert_eq!(tail.playing, 0, "{tail:?}");

        // Inside the take the audio plays, and the picture runs on past its end.
        let whole = play_from(&page, 500, duration).await;
        assert!(whole.samples.iter().all(|&t| t >= 500), "{whole:?}");
        assert!(whole.samples.is_sorted(), "{whole:?}");
        assert_eq!(whole.playing, 1, "{whole:?}");

        let _ = browser.close().await;
        handler.abort();
    });
}

/// A 16 bit mono PCM WAV of a 440 Hz tone of `ms` milliseconds.
fn tone_wav(ms: u32) -> Vec<u8> {
    let rate = 8000u32;
    let data = rate * ms / 1000 * 2;
    let mut b = Vec::new();
    b.extend(b"RIFF");
    b.extend((36 + data).to_le_bytes());
    b.extend(b"WAVEfmt ");
    b.extend(16u32.to_le_bytes());
    b.extend(1u16.to_le_bytes());
    b.extend(1u16.to_le_bytes());
    b.extend(rate.to_le_bytes());
    b.extend((rate * 2).to_le_bytes());
    b.extend(2u16.to_le_bytes());
    b.extend(16u16.to_le_bytes());
    b.extend(b"data");
    b.extend(data.to_le_bytes());
    for n in 0..data / 2 {
        let s = (f64::from(n) * 440.0 * std::f64::consts::TAU / f64::from(rate)).sin() * 8000.0;
        b.extend((s as i16).to_le_bytes());
    }
    b
}

/// The sample project with a 2 s take per scene, a music bed and an effect in `kit` (the scene
/// after the crossfade).
fn music_project(tmp: &Path) -> PathBuf {
    let dir = init(tmp);
    for id in ["intro", "kit", "outro"] {
        std::fs::write(dir.join(format!("takes/{id}.wav")), tone_wav(2000)).unwrap();
    }
    std::fs::write(dir.join("music.wav"), tone_wav(3000)).unwrap();
    std::fs::write(dir.join("tick.wav"), tone_wav(200)).unwrap();
    let toml = dir.join("video.toml");
    let text = std::fs::read_to_string(&toml).unwrap();
    std::fs::write(
        &toml,
        format!(
            "{text}\n[[music]]\nfile = \"music.wav\"\ngain_db = -12\n\n[[effect]]\nfile = \"tick.wav\"\nat = \"kit:500ms\"\n"
        ),
    )
    .unwrap();
    dir
}

fn ffmpeg_works() -> bool {
    Command::new("ffmpeg")
        .arg("-version")
        .output()
        .is_ok_and(|o| o.status.success())
}

#[test]
fn preview_plays_the_mix_in_step_with_the_picture_from_any_start_point() {
    let Some(browser_path) = browser_path() else {
        return;
    };
    if !ffmpeg_works() {
        eprintln!("ffmpeg missing: skipping preview mix browser test");
        return;
    }
    let tmp = tempfile::tempdir().unwrap();
    let dir = music_project(tmp.path());
    let p = preview(&dir);
    let profile = tempfile::tempdir().unwrap();
    tokio::runtime::Runtime::new().unwrap().block_on(async {
        let (mut browser, handler, page) = open(&browser_path, profile.path(), &p.url).await;
        wait_for(
            &page,
            "!!window.__preview && window.__preview.state().loaded === 'intro' && window.__preview.mix() !== null",
        )
        .await;
        let starts: serde_json::Value = eval(&page, "window.__preview.mix().starts").await;
        assert!(starts["kit"].as_u64().unwrap() > 0, "{starts}");

        // Start points in every scene, including the start of `kit`, which follows a crossfade:
        // the offset is how far the mix is from scene start + scene time, right after Play and
        // again after half a second of playing.
        let mut measured = Vec::new();
        for (scene, from) in [
            ("intro", 0),
            ("intro", 1500),
            ("kit", 0),
            ("kit", 900),
            ("outro", 0),
            ("outro", 1200),
        ] {
            let js = format!("window.__preview.seek('{scene}', {from}).then(() => true)");
            assert!(eval::<bool>(&page, &js).await);
            page.find_element("#play").await.unwrap().click().await.unwrap();
            wait_for(&page, "window.__preview.audio().playing").await;
            let first: serde_json::Value = eval(&page, "window.__preview.audio()").await;
            tokio::time::sleep(Duration::from_millis(500)).await;
            let later: serde_json::Value = eval(&page, "window.__preview.audio()").await;
            page.find_element("#play").await.unwrap().click().await.unwrap();
            assert_eq!(first["source"], "mix", "{scene}@{from}: {first}");
            let (a, b) = (first["offsetMs"].as_f64().unwrap(), later["offsetMs"].as_f64().unwrap());
            assert!(a.abs() < 100.0 && b.abs() < 100.0, "{scene}@{from}: {a} then {b} ms");
            measured.push(format!("{scene}@{from}ms: {a:.1} ms, then {b:.1} ms"));
        }
        eprintln!("MIX OFFSETS (mix minus picture): {measured:#?}");

        // Editing the music (not a watched file) replaces the mix: the old one is dropped.
        let old: u64 = eval(&page, "window.__preview.mix().version").await;
        std::fs::write(dir.join("music.wav"), tone_wav(3500)).unwrap();
        wait_for(
            &page,
            &format!("window.__preview.mix() !== null && window.__preview.mix().version > {old}"),
        )
        .await;

        let _ = browser.close().await;
        handler.abort();
    });
}

#[test]
fn preview_says_so_and_plays_the_take_when_there_is_no_ffmpeg() {
    let Some(browser_path) = browser_path() else {
        return;
    };
    let tmp = tempfile::tempdir().unwrap();
    let dir = music_project(tmp.path());
    let empty = tmp.path().join("empty-path");
    std::fs::create_dir_all(&empty).unwrap();
    let mut cmd = bin();
    cmd.env("PATH", &empty);
    let p = preview_with(&dir, cmd);
    let profile = tempfile::tempdir().unwrap();
    tokio::runtime::Runtime::new().unwrap().block_on(async {
        let (mut browser, handler, page) = open(&browser_path, profile.path(), &p.url).await;
        wait_for(
            &page,
            "!!window.__preview && window.__preview.state().loaded === 'intro' && !document.getElementById('mix-status').hidden",
        )
        .await;
        let note: String = eval(&page, "document.getElementById('mix-status').textContent").await;
        assert!(note.contains("ffmpeg not found") && note.contains("narration"), "{note}");
        page.find_element("#play").await.unwrap().click().await.unwrap();
        wait_for(&page, "window.__preview.audio().playing").await;
        let a: serde_json::Value = eval(&page, "window.__preview.audio()").await;
        assert_eq!(a["source"], "take", "{a}");
        let _ = browser.close().await;
        handler.abort();
    });
}

#[test]
fn preview_starts_a_mix_that_becomes_ready_during_playback() {
    let Some(browser_path) = browser_path() else {
        return;
    };
    if !ffmpeg_works() {
        eprintln!("ffmpeg missing: skipping preview mix browser test");
        return;
    }
    let tmp = tempfile::tempdir().unwrap();
    let dir = music_project(tmp.path());
    let toml = dir.join("video.toml");
    let text = std::fs::read_to_string(&toml).unwrap();
    // A long tail keeps the scene playing until the mix arrives.
    assert!(text.contains("id = \"intro\""));
    let text = text.replace("id = \"intro\"", "id = \"intro\"\ntail_ms = 8000");
    std::fs::write(&toml, text).unwrap();

    // An `ffmpeg` that holds the mix build until the gate file exists (30 s at most, so that a
    // failed test leaves no process behind).
    let path = std::env::var_os("PATH").unwrap();
    let real = std::env::split_paths(&path)
        .map(|d| d.join("ffmpeg"))
        .find(|p| p.is_file())
        .unwrap();
    let held = tmp.path().join("held-ffmpeg");
    let gate = held.join("gate");
    std::fs::create_dir_all(&held).unwrap();
    let script = held.join("ffmpeg");
    std::fs::write(
        &script,
        format!(
            "#!/bin/sh\nn=0\nwhile [ ! -e '{}' ] && [ $n -lt 600 ]; do sleep 0.05; n=$((n+1)); done\nexec '{}' \"$@\"\n",
            gate.display(),
            real.display()
        ),
    )
    .unwrap();
    std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
    let mut cmd = bin();
    cmd.env(
        "PATH",
        std::env::join_paths(std::iter::once(held).chain(std::env::split_paths(&path))).unwrap(),
    );
    let p = preview_with(&dir, cmd);
    let profile = tempfile::tempdir().unwrap();
    tokio::runtime::Runtime::new().unwrap().block_on(async {
        let (mut browser, handler, page) = open(&browser_path, profile.path(), &p.url).await;
        wait_for(
            &page,
            "!!window.__preview && window.__preview.state().loaded === 'intro' && !document.getElementById('mix-status').hidden",
        )
        .await;
        assert!(eval::<bool>(&page, "window.__preview.mix() === null").await);
        page.find_element("#play").await.unwrap().click().await.unwrap();
        wait_for(
            &page,
            "window.__preview.audio().playing && window.__preview.audio().source === 'take'",
        )
        .await;

        std::fs::write(&gate, "").unwrap();
        wait_for(
            &page,
            "window.__preview.audio().source === 'mix' && !document.getElementById('mix').paused && document.getElementById('mix').readyState >= 3",
        )
        .await;
        let read = "({ offset: window.__preview.audio().offsetMs, t: window.__preview.state().t, \
                    takePaused: document.getElementById('audio').paused })";
        let first: serde_json::Value = eval(&page, read).await;
        tokio::time::sleep(Duration::from_millis(500)).await;
        let later: serde_json::Value = eval(&page, read).await;
        for r in [&first, &later] {
            assert!(r["offset"].as_f64().unwrap().abs() < 100.0, "{first} then {later}");
            assert_eq!(r["takePaused"], true, "{first} then {later}");
        }
        assert!(later["t"].as_u64() > first["t"].as_u64(), "{first} then {later}");

        let _ = browser.close().await;
        handler.abort();
    });
}
