//! Server tests for `preview`: the server runs in-process on a free port in its own runtime
//! thread, and the tests talk to it with blocking HTTP, so none of them needs a browser.
use crate::init;
use crate::preview;
use crate::project_timing_tests::tone_wav;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::time::Duration;

struct Server {
    url: String,
    dir: PathBuf,
    _tmp: tempfile::TempDir,
}

/// A server for tests that never wait for a reload. It polls instead of using the OS watcher,
/// because registering one (FSEvents) takes tens of seconds when `fseventsd` is busy.
fn server() -> Server {
    server_with(preview::WatchBackend::ForceFallback).0
}

/// A server on the OS watcher, for tests of which file changes reload.
fn watched_server() -> Server {
    server_with(preview::WatchBackend::Auto).0
}

/// Also returns whether the preview fell back to polling.
fn server_with(backend: preview::WatchBackend) -> (Server, bool) {
    server_with_ffmpeg(backend, find_ffmpeg())
}

fn find_ffmpeg() -> Option<PathBuf> {
    crate::doctor::find_on_path("ffmpeg", &crate::runtime_tests::process_env())
}

/// `find_ffmpeg`, or a message on stderr and `None` for a test that cannot run without it.
fn ffmpeg_or_skip() -> Option<PathBuf> {
    let f = find_ffmpeg();
    if f.is_none() {
        #[expect(clippy::disallowed_macros, reason = "a skip notice a person reads")]
        {
            eprintln!("ffmpeg missing: skipping preview mix test");
        }
    }
    f
}

fn server_with_ffmpeg(backend: preview::WatchBackend, ffmpeg: Option<PathBuf>) -> (Server, bool) {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("proj");
    init::run(&dir, false).unwrap();
    let (tx, rx) = mpsc::channel();
    let d = dir.clone();
    // The thread (and with it the server and watcher) lives until the test process exits.
    std::thread::spawn(move || {
        let rt = tokio::runtime::Runtime::new().unwrap();
        rt.block_on(async move {
            let p = preview::start_with(&d, 0, backend, ffmpeg).await.unwrap();
            tx.send((p.url.clone(), p.watch_fallback.is_some()))
                .unwrap();
            let _ = p.serve().await;
        });
    });
    // A guard against a hung start, not a performance assertion: OS watcher registration has
    // been measured at 43s on a loaded machine. A failed start drops `tx` and fails at once.
    let (url, fell_back) = rx.recv_timeout(Duration::from_secs(60)).unwrap();
    let s = Server {
        url: url.trim_end_matches('/').to_string(),
        dir,
        _tmp: tmp,
    };
    (s, fell_back)
}

/// Server with no ffmpeg at all, as on a machine without it.
fn server_without_ffmpeg() -> Server {
    server_with_ffmpeg(preview::WatchBackend::ForceFallback, None).0
}

fn get(url: &str) -> reqwest::blocking::Response {
    reqwest::blocking::get(url).unwrap()
}

/// Lines of the `/events` stream, read on a thread. `ready` has arrived when this returns.
fn subscribe(s: &Server) -> mpsc::Receiver<String> {
    let (tx, rx) = mpsc::channel();
    let res = reqwest::blocking::get(format!("{}/events", s.url)).unwrap();
    std::thread::spawn(move || {
        for line in BufReader::new(res).lines() {
            match line {
                Ok(l) => {
                    if tx.send(l).is_err() {
                        break;
                    }
                }
                Err(_) => break,
            }
        }
    });
    loop {
        let l = rx.recv_timeout(Duration::from_secs(5)).unwrap();
        if l == "event: ready" {
            return rx;
        }
    }
}

fn reloads(rx: &mpsc::Receiver<String>, wait: Duration) -> usize {
    let deadline = std::time::Instant::now() + wait;
    let mut n = 0;
    while let Some(left) = deadline.checked_duration_since(std::time::Instant::now()) {
        match rx.recv_timeout(left) {
            Ok(l) if l == "event: reload" => n += 1,
            Ok(_) => {}
            Err(_) => break,
        }
    }
    n
}

/// Appends in one write. Rewriting the file would truncate it first, and a runner that stalls
/// there for longer than the quiet period sends a reload for the empty file and another after.
fn touch(path: &Path) {
    use std::io::Write;
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let mut file = std::fs::OpenOptions::new()
        .append(true)
        .create(true)
        .open(path)
        .unwrap();
    file.write_all(b"\n// edit\n").unwrap();
}

#[test]
fn preview_project_lists_scenes_with_durations_cues_and_takes() {
    let s = server();
    let v: serde_json::Value = get(&format!("{}/api/project", s.url)).json().unwrap();
    assert_eq!(v["title"], "Sample esker");
    assert_eq!(v["size"], serde_json::json!([1280, 720]));
    let ids: Vec<_> = v["scenes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|x| x["id"].as_str().unwrap().to_string())
        .collect();
    assert_eq!(ids, ["intro", "kit", "outro"]);
    let intro = &v["scenes"][0];
    assert!(intro["duration_ms"].as_u64().unwrap() > 1000);
    assert!(!intro["cues"].as_object().unwrap().is_empty());
    assert_eq!(intro["take"], false);
    std::fs::write(s.dir.join("takes/intro.wav"), tone_wav(2000)).unwrap();
    let v: serde_json::Value = get(&format!("{}/api/project", s.url)).json().unwrap();
    assert_eq!(v["scenes"][0]["take"], true);
}

#[test]
fn preview_scene_durations_are_the_ones_render_uses() {
    let s = server();
    std::fs::write(s.dir.join("takes/intro.wav"), tone_wav(2000)).unwrap();
    let toml = std::fs::read_to_string(s.dir.join("video.toml")).unwrap();
    let with_tail = toml.replacen("id = \"intro\"\n", "id = \"intro\"\ntail_ms = 500\n", 1);
    assert_ne!(with_tail, toml);
    std::fs::write(s.dir.join("video.toml"), with_tail).unwrap();

    let v: serde_json::Value = get(&format!("{}/api/project", s.url)).json().unwrap();
    let shown: Vec<u64> = v["scenes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|x| x["duration_ms"].as_u64().unwrap())
        .collect();
    let video = crate::project::Video::load(&s.dir).unwrap();
    let rendered = crate::mix::scene_durations(&s.dir, &video).unwrap();
    assert_eq!(shown, rendered.ms);
    // 2000 ms take + 500 ms tail, plus the 700 ms crossfade into `kit`.
    assert_eq!(shown[0], 3200);
}

#[test]
fn preview_project_reports_an_unreadable_take_in_the_body() {
    let s = server();
    std::fs::write(s.dir.join("takes/intro.wav"), b"RIFF").unwrap();
    let res = get(&format!("{}/api/project", s.url));
    assert_eq!(res.status(), 200);
    let v: serde_json::Value = res.json().unwrap();
    assert!(v["error"].as_str().unwrap().contains("intro.wav"), "{v}");
}

#[test]
fn preview_project_error_is_reported_in_the_body() {
    let s = server();
    std::fs::write(s.dir.join("video.toml"), "not = [valid").unwrap();
    let res = get(&format!("{}/api/project", s.url));
    assert_eq!(res.status(), 200);
    let v: serde_json::Value = res.json().unwrap();
    assert!(v["error"].as_str().unwrap().contains("video.toml"), "{v}");
}

#[test]
fn preview_serves_the_player_scene_files_and_takes() {
    let s = server();
    let page = get(&format!("{}/", s.url));
    assert_eq!(page.status(), 200);
    assert!(page.text().unwrap().contains("/ui/player.js"));
    assert_eq!(get(&format!("{}/ui/player.js", s.url)).status(), 200);
    assert_eq!(get(&format!("{}/ui/nope.js", s.url)).status(), 404);
    assert!(
        get(&format!("{}/scene/intro/index.html", s.url))
            .text()
            .unwrap()
            .contains("/__runtime.js")
    );
    let js = get(&format!("{}/scene/intro/scene.ts", s.url));
    assert_eq!(js.status(), 200);
    assert!(
        !js.text().unwrap().contains("SceneModule"),
        "types stripped"
    );
    assert_eq!(get(&format!("{}/__runtime.js", s.url)).status(), 200);
    assert_eq!(get(&format!("{}/__kit.js", s.url)).status(), 200);
    assert_eq!(
        get(&format!("{}/scene/nope/index.html", s.url)).status(),
        404
    );
    std::fs::write(s.dir.join("takes/intro.wav"), b"RIFFdata").unwrap();
    assert_eq!(
        get(&format!("{}/takes/intro.wav", s.url)).bytes().unwrap(),
        &b"RIFFdata"[..]
    );
}

#[test]
fn preview_refuses_path_traversal() {
    let s = server();
    std::fs::write(s.dir.join("secret.txt"), "secret").unwrap();
    // reqwest normalizes dot segments, so send them raw over a socket.
    let addr = s.url.trim_start_matches("http://").to_string();
    for path in [
        "/scene/intro/../../secret.txt",
        "/scene/../secret.txt",
        "/scene/intro/%2e%2e/%2e%2e/secret.txt",
        "/takes/../secret.txt",
        "/takes/%2e%2e/secret.txt",
        "/ui/../Cargo.toml",
    ] {
        use std::io::{Read, Write};
        let mut c = std::net::TcpStream::connect(&addr).unwrap();
        write!(
            c,
            "GET {path} HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n"
        )
        .unwrap();
        let mut out = String::new();
        c.read_to_string(&mut out).unwrap();
        assert!(!out.contains("\r\n\r\nsecret"), "{path}: {out}");
        assert!(!out.starts_with("HTTP/1.1 200"), "{path}: {out}");
    }
}

#[test]
fn preview_editing_a_scene_sends_exactly_one_reload() {
    let s = watched_server();
    let rx = subscribe(&s);
    touch(&s.dir.join("scenes/intro/scene.ts"));
    assert_eq!(reloads(&rx, Duration::from_secs(3)), 1);
}

#[cfg(unix)]
#[test]
fn preview_a_metadata_only_change_sends_no_reload() {
    use std::os::unix::fs::PermissionsExt;
    let s = watched_server();
    let rx = subscribe(&s);
    let scene = s.dir.join("scenes/intro/scene.ts");
    std::fs::set_permissions(&scene, std::fs::Permissions::from_mode(0o600)).unwrap();
    assert_eq!(reloads(&rx, Duration::from_secs(2)), 0);
}

#[test]
fn preview_falls_back_to_polling_and_still_reloads_on_edit() {
    let (s, fell_back) = server_with(preview::WatchBackend::ForceFallback);
    assert!(fell_back);
    let rx = subscribe(&s);
    touch(&s.dir.join("scenes/intro/scene.ts"));
    assert_eq!(reloads(&rx, Duration::from_secs(5)), 1);
    assert!(!server_with(preview::WatchBackend::Auto).1);
}

/// On a paused clock, so the gaps between the changes are exact on any machine.
#[tokio::test(start_paused = true)]
async fn preview_a_burst_of_edits_is_one_reload() {
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
    tokio::spawn(async move {
        for _ in 0..5 {
            tx.send(()).unwrap();
            tokio::time::sleep(Duration::from_millis(60)).await;
        }
    });
    assert_eq!(preview::next_burst(&mut rx).await, Some(()));
    assert_eq!(preview::next_burst(&mut rx).await, None);
}

#[test]
fn preview_video_toml_and_takes_reload_but_out_does_not() {
    let s = watched_server();
    let rx = subscribe(&s);
    std::fs::create_dir_all(s.dir.join("out")).unwrap();
    touch(&s.dir.join("out/intro-0ms.png"));
    touch(&s.dir.join("out/nested/x.txt"));
    assert_eq!(reloads(&rx, Duration::from_secs(1)), 0);
    touch(&s.dir.join("video.toml"));
    assert_eq!(reloads(&rx, Duration::from_secs(2)), 1);
    std::fs::write(s.dir.join("takes/intro.wav"), b"RIFF").unwrap();
    assert_eq!(reloads(&rx, Duration::from_secs(2)), 1);
}

fn post(url: &str, body: serde_json::Value) -> reqwest::blocking::Response {
    reqwest::blocking::Client::new()
        .post(url)
        .json(&body)
        .send()
        .unwrap()
}

fn post_empty(url: &str) -> reqwest::blocking::Response {
    reqwest::blocking::Client::new().post(url).send().unwrap()
}

#[test]
fn preview_comments_start_empty() {
    let s = server();
    let v: serde_json::Value = get(&format!("{}/api/comments", s.url)).json().unwrap();
    assert_eq!(v, serde_json::json!({ "comments": [] }));
}

#[test]
fn preview_comment_is_added_listed_and_written_to_disk() {
    let s = server();
    let url = format!("{}/api/comments", s.url);
    let res = post(
        &url,
        serde_json::json!({ "scene": "intro", "time_ms": 1200, "text": "  too fast  " }),
    );
    assert_eq!(res.status(), 200);
    let c: serde_json::Value = res.json().unwrap();
    assert_eq!(c["id"], 1);
    assert_eq!(c["status"], "open");
    assert_eq!(c["text"], "too fast");
    let on_disk = crate::comments::load(&s.dir).unwrap();
    assert_eq!(on_disk.len(), 1);
    assert_eq!(on_disk[0].scene, "intro");
    assert_eq!(on_disk[0].time_ms, 1200);
    let v: serde_json::Value = get(&url).json().unwrap();
    assert_eq!(v["comments"][0]["id"], 1);
}

#[test]
fn preview_comment_errors_map_to_http_statuses() {
    let s = server();
    let url = format!("{}/api/comments", s.url);
    let res = post(
        &url,
        serde_json::json!({ "scene": "nope", "time_ms": 0, "text": "x" }),
    );
    assert_eq!(res.status(), 404);
    let v: serde_json::Value = res.json().unwrap();
    assert!(
        v["error"].as_str().unwrap().contains("unknown scene"),
        "{v}"
    );
    let res = post(
        &url,
        serde_json::json!({ "scene": "intro", "time_ms": 0, "text": "   " }),
    );
    assert_eq!(res.status(), 400);
    assert_eq!(
        post_empty(&format!("{url}/9/resolve")).status(),
        404,
        "unknown id on resolve"
    );
    assert_eq!(
        post_empty(&format!("{url}/9/reopen")).status(),
        404,
        "unknown id on reopen"
    );
    std::fs::write(s.dir.join("comments.json"), "not json").unwrap();
    assert_eq!(get(&url).status(), 422);
}

#[test]
fn preview_comment_resolves_with_a_note_and_reopens() {
    let s = server();
    let url = format!("{}/api/comments", s.url);
    post(
        &url,
        serde_json::json!({ "scene": "kit", "time_ms": 10, "text": "typo" }),
    );
    let res = post(
        &format!("{url}/1/resolve"),
        serde_json::json!({ "note": "fixed" }),
    );
    assert_eq!(res.status(), 200);
    let c: serde_json::Value = res.json().unwrap();
    assert_eq!(c["status"], "addressed");
    assert_eq!(c["note"], "fixed");
    assert_eq!(
        crate::comments::load(&s.dir).unwrap()[0].status,
        crate::comments::Status::Addressed
    );
    let c: serde_json::Value = post_empty(&format!("{url}/1/reopen")).json().unwrap();
    assert_eq!(c["status"], "reopened");
    // Resolving without any body is allowed.
    let c: serde_json::Value = post_empty(&format!("{url}/1/resolve")).json().unwrap();
    assert_eq!(c["status"], "addressed");
}

#[test]
fn preview_writing_comments_sends_no_reload() {
    let s = watched_server();
    let rx = subscribe(&s);
    #[expect(clippy::disallowed_macros, reason = "diagnostics for a failing test")]
    {
        eprintln!("subscribed at {:?}", std::time::SystemTime::now());
    }
    let url = format!("{}/api/comments", s.url);
    post(
        &url,
        serde_json::json!({ "scene": "intro", "time_ms": 0, "text": "a" }),
    );
    post_empty(&format!("{url}/1/resolve"));
    assert_eq!(reloads(&rx, Duration::from_secs(2)), 0);
}

#[test]
fn shapes_js_includes_project_shapes_and_reports_malformed_ones() {
    let s = server();
    let shapes = s.dir.join("shapes");
    std::fs::create_dir_all(&shapes).unwrap();
    std::fs::write(shapes.join("mine.svg"), "<!-- params: --><g/>").unwrap();
    let body = get(&format!("{}/__shapes.js", s.url)).text().unwrap();
    assert!(body.contains("\"mine\""), "{body}");
    assert!(body.contains("\"card\""), "built-ins remain");
    std::fs::write(shapes.join("bad.svg"), "<g/>").unwrap();
    let res = get(&format!("{}/__shapes.js", s.url));
    assert_eq!(res.status(), 500);
    assert!(res.text().unwrap().contains("shapes/bad.svg"));
}

#[test]
fn preview_serves_the_project_lib_and_refuses_to_climb_out_of_it() {
    let s = server();
    std::fs::create_dir_all(s.dir.join("lib")).unwrap();
    std::fs::write(s.dir.join("lib/ui.ts"), "export const ui: number = 1;\n").unwrap();
    std::fs::write(s.dir.join("lib/data.json"), "{}").unwrap();
    let js = get(&format!("{}/scene/lib/ui.ts", s.url));
    assert_eq!(js.status(), 200);
    let text = js.text().unwrap();
    assert!(text.contains("const ui"), "{text}");
    assert!(!text.contains(": number"), "types stripped: {text}");
    assert_eq!(get(&format!("{}/scene/lib/data.json", s.url)).status(), 200);
    assert_eq!(get(&format!("{}/scene/lib/nope.ts", s.url)).status(), 404);
    // Raw socket: reqwest would fold the dot segments away.
    use std::io::{Read, Write};
    let mut c = std::net::TcpStream::connect(s.url.trim_start_matches("http://")).unwrap();
    write!(
        c,
        "GET /scene/lib/../video.toml HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n"
    )
    .unwrap();
    let mut out = String::new();
    c.read_to_string(&mut out).unwrap();
    assert!(!out.starts_with("HTTP/1.1 200"), "{out}");
}

#[test]
fn the_scene_server_serves_lib_for_a_project_scene_but_not_a_standalone_one() {
    use tower::ServiceExt;
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("proj");
    init::run(&dir, false).unwrap();
    std::fs::create_dir_all(dir.join("lib")).unwrap();
    std::fs::write(dir.join("lib/x.ts"), "export const x: string = \"a\";\n").unwrap();
    let rt = tokio::runtime::Runtime::new().unwrap();
    let status_of = |scene: &Path, path: &str| {
        let app = crate::stage::scene_server(scene);
        let req = axum::http::Request::builder()
            .uri(path)
            .body(axum::body::Body::empty())
            .unwrap();
        rt.block_on(async move {
            let res = app.oneshot(req).await.unwrap();
            let status = res.status();
            let body = axum::body::to_bytes(res.into_body(), usize::MAX)
                .await
                .unwrap();
            (status.as_u16(), String::from_utf8_lossy(&body).to_string())
        })
    };
    let (status, body) = status_of(&dir.join("scenes/intro"), "/lib/x.ts");
    assert_eq!(status, 200);
    assert!(
        body.contains("const x") && !body.contains(": string"),
        "{body}"
    );
    assert_eq!(
        status_of(&dir.join("scenes/intro"), "/lib/../video.toml").0,
        404
    );
    // A standalone scene directory has no project lib.
    assert_eq!(status_of(&dir.join("scenes/intro/.."), "/lib/x.ts").0, 404);
}

#[test]
fn a_scene_id_of_lib_is_rejected() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("proj");
    init::run(&dir, false).unwrap();
    let toml = std::fs::read_to_string(dir.join("video.toml")).unwrap();
    std::fs::write(
        dir.join("video.toml"),
        toml.replacen("\"intro\"", "\"lib\"", 1),
    )
    .unwrap();
    let err = crate::project::Video::load(&dir).err().unwrap().to_string();
    assert!(err.contains("\"lib\" is reserved"), "{err}");
}

// ---- the mix of music and effects ----

/// The sample project with a take for each scene, a music bed from the start and an effect in
/// `kit`, the scene that follows a crossfade. Returns the video.toml text before the additions.
fn add_music(dir: &Path, take_ms: u32) -> String {
    for id in ["intro", "kit", "outro"] {
        std::fs::write(dir.join(format!("takes/{id}.wav")), tone_wav(take_ms)).unwrap();
    }
    std::fs::write(dir.join("music.wav"), tone_wav(take_ms)).unwrap();
    std::fs::write(dir.join("tick.wav"), tone_wav(200)).unwrap();
    let before = std::fs::read_to_string(dir.join("video.toml")).unwrap();
    std::fs::write(
        dir.join("video.toml"),
        format!(
            "{before}\n[[music]]\nfile = \"music.wav\"\ngain_db = -12\n\n[[effect]]\nfile = \"tick.wav\"\nat = \"kit:500ms\"\n"
        ),
    )
    .unwrap();
    before
}

fn mix_status(s: &Server) -> serde_json::Value {
    get(&format!("{}/api/mix", s.url)).json().unwrap()
}

/// Polls `/api/mix` until the state is not `building`.
fn mix_settled(s: &Server) -> serde_json::Value {
    let deadline = std::time::Instant::now() + Duration::from_secs(120);
    loop {
        let v = mix_status(s);
        if v["state"] != "building" {
            return v;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "mix never finished: {v}"
        );
        std::thread::sleep(Duration::from_millis(100));
    }
}

#[test]
fn preview_mix_is_built_with_render_scene_starts_and_served() {
    let Some(_) = ffmpeg_or_skip() else { return };
    let s = server();
    add_music(&s.dir, 2000);
    let first = mix_status(&s);
    assert_eq!(first["state"], "building", "{first}");
    let v = mix_settled(&s);
    assert_eq!(v["state"], "ready", "{v}");

    // Starts are `mix::scene_starts`: `kit` follows a crossfade, so it starts earlier than the
    // end of `intro` by the transition.
    let video = crate::project::Video::load(&s.dir).unwrap();
    let durations = crate::mix::scene_durations(&s.dir, &video).unwrap();
    let starts = crate::mix::scene_starts(&durations.ms, &crate::mix::overlaps_ms(&video));
    for (scene, start) in video.scenes.iter().zip(&starts) {
        assert_eq!(v["starts"][&scene.id], *start, "{v}");
    }
    assert!(starts[1] < durations.ms[0], "kit overlaps the end of intro");

    // The WAV is as long as the video, and a Range request (what seeking sends) is honoured.
    let version = v["version"].as_u64().unwrap();
    let url = format!("{}/mix/{version}", s.url);
    let body = get(&url).bytes().unwrap();
    let out = s._tmp.path().join("served.wav");
    std::fs::write(&out, &body).unwrap();
    let len_ms = crate::voice::wav_info(&out).unwrap().2;
    let total = v["total_ms"].as_u64().unwrap();
    assert!(len_ms.abs_diff(total) <= 25, "{len_ms} ms vs {total} ms");
    let part = reqwest::blocking::Client::new()
        .get(&url)
        .header("range", "bytes=100-199")
        .send()
        .unwrap();
    assert_eq!(part.status(), 206);
    assert_eq!(part.bytes().unwrap().len(), 100);

    // Any other version is not served.
    assert_eq!(get(&format!("{}/mix/{}", s.url, version + 1)).status(), 404);
    // With nothing changed a second look is the same mix, not a new build.
    assert_eq!(mix_status(&s)["version"], v["version"]);
}

#[test]
fn preview_mix_follows_edits_and_never_reports_an_old_one_as_ready() {
    let Some(_) = ffmpeg_or_skip() else { return };
    let s = server();
    let before = add_music(&s.dir, 2000);
    let v1 = mix_settled(&s);
    assert_eq!(v1["state"], "ready", "{v1}");
    let version1 = v1["version"].as_u64().unwrap();

    // The audio file is not watched; its bytes changing is still noticed.
    std::fs::write(s.dir.join("music.wav"), tone_wav(2500)).unwrap();
    let during = mix_status(&s);
    assert_ne!(during["version"], v1["version"], "{during}");
    assert_ne!(
        during["state"], "ready",
        "the old mix must not stand in: {during}"
    );
    assert_eq!(
        get(&format!("{}/mix/{version1}", s.url)).status(),
        404,
        "the old mix is gone"
    );
    let v2 = mix_settled(&s);
    assert_eq!(v2["state"], "ready", "{v2}");

    // A change to video.toml (here the music gain) is a new mix too.
    let toml = std::fs::read_to_string(s.dir.join("video.toml")).unwrap();
    std::fs::write(
        s.dir.join("video.toml"),
        toml.replace("gain_db = -12", "gain_db = -6"),
    )
    .unwrap();
    let during = mix_status(&s);
    assert_ne!(during["version"], v2["version"], "{during}");
    assert_ne!(during["state"], "ready", "{during}");
    assert_eq!(mix_settled(&s)["state"], "ready");

    // Removing the music and the effect leaves nothing to mix.
    std::fs::write(s.dir.join("video.toml"), before).unwrap();
    assert_eq!(mix_status(&s)["state"], "none");
}

#[test]
fn preview_without_music_or_effects_makes_no_mix() {
    let Some(ffmpeg) = ffmpeg_or_skip() else {
        return;
    };
    let s = server();
    for id in ["intro", "kit", "outro"] {
        std::fs::write(s.dir.join(format!("takes/{id}.wav")), tone_wav(2000)).unwrap();
    }
    let v = mix_status(&s);
    assert_eq!(v["state"], "none", "{v}");
    assert_eq!(v["starts"].as_object().unwrap().len(), 3);
    // The host itself: no build, no file.
    let host = crate::preview_mix::MixHost::new(&s.dir, Some(ffmpeg)).unwrap();
    assert_eq!(host.status().state, crate::preview_mix::MixState::None);
    assert_eq!(std::fs::read_dir(host.dir()).unwrap().count(), 0);
}

#[test]
fn preview_mix_says_so_without_ffmpeg_or_when_it_fails() {
    let s = server_without_ffmpeg();
    add_music(&s.dir, 2000);
    let v = mix_status(&s);
    assert_eq!(v["state"], "unavailable", "{v}");
    assert!(v["message"].as_str().unwrap().contains("ffmpeg"), "{v}");
    assert_eq!(get(&format!("{}/api/project", s.url)).status(), 200);

    // A music file that is not there fails the plan; the project itself still loads.
    let Some(_) = ffmpeg_or_skip() else { return };
    let s = server();
    add_music(&s.dir, 2000);
    std::fs::remove_file(s.dir.join("music.wav")).unwrap();
    let v = mix_status(&s);
    assert_eq!(v["state"], "failed", "{v}");
    assert!(v["message"].as_str().unwrap().contains("music.wav"), "{v}");
    let project: serde_json::Value = get(&format!("{}/api/project", s.url)).json().unwrap();
    assert_eq!(project["scenes"].as_array().unwrap().len(), 3);

    // A file ffmpeg cannot read fails the build, with its message.
    std::fs::write(s.dir.join("music.wav"), b"not audio").unwrap();
    let v = mix_settled(&s);
    assert_eq!(v["state"], "failed", "{v}");
    assert!(!v["message"].as_str().unwrap().is_empty(), "{v}");
}

/// Measures how long the mix of a video of 2 minutes or more takes, and that the server keeps
/// answering while it is made. Run with `--ignored --nocapture`; the number is the point.
#[test]
#[ignore = "measurement: prints the time to mix a 2.5 minute project"]
fn preview_mix_time_for_a_two_minute_project() {
    let Some(_) = ffmpeg_or_skip() else { return };
    let s = server();
    // Six scenes of 24 s narration each: 144 s plus tails.
    let mut toml = String::from("schema = 1\ntitle = \"Long\"\nsize = [640, 360]\nfps = 30\n");
    for i in 0..6 {
        toml.push_str(&format!("\n[[scene]]\nid = \"s{i}\"\n"));
        if i > 0 {
            toml.push_str("transition = \"crossfade\"\n");
        }
        std::fs::create_dir_all(s.dir.join(format!("scenes/s{i}"))).unwrap();
        std::fs::copy(
            s.dir.join("scenes/intro/index.html"),
            s.dir.join(format!("scenes/s{i}/index.html")),
        )
        .unwrap();
        for file in ["scene.ts", "narration.xml"] {
            std::fs::copy(
                s.dir.join("scenes/intro").join(file),
                s.dir.join(format!("scenes/s{i}")).join(file),
            )
            .unwrap();
        }
        std::fs::write(s.dir.join(format!("takes/s{i}.wav")), tone_wav(24_000)).unwrap();
        std::fs::copy(
            s.dir.join("takes/intro.words.json"),
            s.dir.join(format!("takes/s{i}.words.json")),
        )
        .unwrap();
    }
    std::fs::write(s.dir.join("music.wav"), tone_wav(30_000)).unwrap();
    std::fs::write(s.dir.join("tick.wav"), tone_wav(200)).unwrap();
    toml.push_str("\n[[music]]\nfile = \"music.wav\"\ngain_db = -12\n");
    for i in 0..6 {
        toml.push_str(&format!(
            "\n[[effect]]\nfile = \"tick.wav\"\nat = \"s{i}:1s\"\n"
        ));
    }
    std::fs::write(s.dir.join("video.toml"), toml).unwrap();

    let began = std::time::Instant::now();
    let mut slowest = Duration::ZERO;
    let ready = loop {
        let asked = std::time::Instant::now();
        let v = mix_status(&s);
        let project = std::time::Instant::now();
        get(&format!("{}/api/project", s.url));
        slowest = slowest.max(asked.elapsed()).max(project.elapsed());
        if v["state"] != "building" {
            break v;
        }
        std::thread::sleep(Duration::from_millis(250));
    };
    let took = began.elapsed();
    #[expect(clippy::disallowed_macros, reason = "a measurement a person reads")]
    {
        eprintln!(
            "MIX TIME: {:.1} s for {:.1} s of video; slowest /api/mix or /api/project answer while building: {} ms",
            took.as_secs_f64(),
            ready["total_ms"].as_f64().unwrap() / 1000.0,
            slowest.as_millis()
        );
    }
    assert_eq!(ready["state"], "ready", "{ready}");
    assert!(ready["total_ms"].as_u64().unwrap() >= 120_000);
    assert!(slowest < Duration::from_secs(2), "{slowest:?}");
}
