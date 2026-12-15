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
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("proj");
    init::run(&dir, false).unwrap();
    let (tx, rx) = mpsc::channel();
    let d = dir.clone();
    // The thread (and with it the server and watcher) lives until the test process exits.
    std::thread::spawn(move || {
        let rt = tokio::runtime::Runtime::new().unwrap();
        rt.block_on(async move {
            let p = preview::start_with(&d, 0, backend).await.unwrap();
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

fn touch(path: &Path) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let mut text = std::fs::read_to_string(path).unwrap_or_default();
    text.push_str("\n// edit\n");
    std::fs::write(path, text).unwrap();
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

#[test]
fn preview_a_burst_of_edits_is_one_reload() {
    let s = watched_server();
    let rx = subscribe(&s);
    for _ in 0..5 {
        touch(&s.dir.join("scenes/kit/scene.ts"));
    }
    assert_eq!(reloads(&rx, Duration::from_secs(3)), 1);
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
    assert!(body.contains("\"labelled-box\""), "built-ins remain");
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
