//! Stage: a pinned headless browser showing one scene, captured one frame at a time.
//!
//! Everything about the browser (flags, CDP, the local scene server, readiness
//! polling and the frame wait before each capture) is hidden here. The scene page must define
//! `window.__seek(ms)`, a pure function that puts the page in the state for
//! that time. Callers see `Stage::launch`, `Stage::frame`, `Stage::frame_at`, `Stage::eval_string_at` and
//! `Stage::close`.

use crate::profile::{Lap, PhaseTimes};
use base64::Engine;
use chromiumoxide::browser::{Browser, BrowserConfig, LAUNCH_TIMEOUT};
use chromiumoxide::cdp::browser_protocol::emulation::SetDeviceMetricsOverrideParams;
use chromiumoxide::cdp::browser_protocol::page::{
    CaptureScreenshotFormat, CaptureScreenshotParams,
};
use chromiumoxide::page::Page;
use futures::StreamExt;
use std::path::Path;
use std::time::{Duration, Instant};
use tokio::process::Child;
use tokio::task::JoinHandle;

const READY_TIMEOUT: Duration = Duration::from_secs(30);
/// Resolves after the page's next animation frame.
const NEXT_FRAME: &str = "new Promise(r => requestAnimationFrame(() => r(0)))";
const FRAME_TIMEOUT: Duration = Duration::from_secs(30);
const READY_POLL: Duration = Duration::from_millis(50);

#[derive(Debug, thiserror::Error)]
pub enum StageError {
    #[error("scene server: {0}")]
    Server(#[from] std::io::Error),
    #[error("browser: {0}")]
    Browser(String),
    #[error("cannot start the browser: {0} (run `esker doctor` to diagnose)")]
    Launch(String),
    #[error("scene did not define window.__seek within {0:?}")]
    NotReady(Duration),
    #[error("scene failed to load: {0}")]
    Scene(String),
    #[error("the page produced no animation frame within {0:?}")]
    FrameTimeout(Duration),
    #[error("screenshot data was not valid base64: {0}")]
    Decode(#[from] base64::DecodeError),
}

/// A scene that fails or never becomes ready is bad input, a browser that cannot start is
/// unavailable, and anything else that goes wrong while the page runs is a failure.
impl belay_core::Categorize for StageError {
    fn category(&self) -> belay_core::Category {
        use belay_core::Category;
        match self {
            StageError::Scene(_) | StageError::NotReady(_) => Category::Invalid,
            StageError::Launch(_) => Category::Unavailable,
            StageError::Server(_)
            | StageError::Browser(_)
            | StageError::FrameTimeout(_)
            | StageError::Decode(_) => Category::Failure,
        }
    }
}

fn browser_err(e: impl std::fmt::Display) -> StageError {
    StageError::Browser(e.to_string())
}

/// The runtime that pages load as `/__runtime.js`; it owns `window.__seek`.
const RUNTIME_JS: &str = include_str!("runtime.js");

/// The effect kit that scenes import as `/__kit.js`, kept as TypeScript and stripped on request.
const KIT_TS: &str = include_str!("kit.ts");
/// Declarations for the kit, served by `schema kit` and `docs kit`.
pub const KIT_DTS: &str = include_str!("kit.d.ts");

/// Serves `/__runtime.js`, `/__kit.js`, TypeScript files with their types stripped, and
/// every other file from `scene_dir` unchanged.
pub(crate) fn scene_server(scene_dir: &Path) -> axum::Router {
    use axum::http::{StatusCode, Uri, header};
    use axum::response::IntoResponse;
    use tower::ServiceExt;

    const JS: (header::HeaderName, &str) = (header::CONTENT_TYPE, "text/javascript");
    let dir = scene_dir.to_path_buf();
    let files = tower_http::services::ServeDir::new(scene_dir);
    axum::Router::new().fallback(move |uri: Uri, req: axum::extract::Request| {
        let dir = dir.clone();
        let files = files.clone();
        async move {
            let path = uri.path();
            if path == "/__runtime.js" {
                return ([JS], RUNTIME_JS).into_response();
            }
            if path == "/__kit.js" {
                return match crate::strip::strip_types(KIT_TS, "kit.ts") {
                    Ok(js) => ([JS], js).into_response(),
                    Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
                };
            }
            if path == "/__shapes.js" {
                return match crate::shapes::shapes_module(project_of(&dir).as_deref()) {
                    Ok(js) => ([JS], js).into_response(),
                    Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e).into_response(),
                };
            }
            if path == "/__cues.json" {
                return cues_response(&dir).await;
            }
            if path == "/__beats.json" {
                return beats_response(&dir).await;
            }
            if path == "/__style.css" || path == "/__style-fonts.css" {
                return style_css_response(&dir, path == "/__style-fonts.css").await;
            }
            let rel = path.trim_start_matches('/');
            let safe = !rel.split('/').any(|c| c == ".." || c.is_empty());
            if let Some(file) = rel.strip_prefix("__style/").filter(|_| safe) {
                return style_file_response(&dir, file).await;
            }
            // `lib/` is the project's shared code, so `import "../lib/x.ts"` from a scene works.
            // A scene's own `lib/` directory, if it has one, wins.
            if let Some(file) = rel.strip_prefix("lib/").filter(|_| safe)
                && !dir.join("lib").exists()
                && let Some(project) = project_of(&dir)
            {
                return lib_response(&project, file, req).await;
            }
            if rel.ends_with(".ts") && safe {
                return ts_response(&dir, rel).await;
            }
            files.oneshot(req).await.into_response()
        }
    })
}

/// A `.ts` file under `base` with its types stripped. `rel` has no `..` or empty segments.
async fn ts_response(base: &Path, rel: &str) -> axum::response::Response {
    use axum::http::{StatusCode, header};
    use axum::response::IntoResponse;

    match tokio::fs::read_to_string(base.join(rel)).await {
        Err(_) => StatusCode::NOT_FOUND.into_response(),
        Ok(src) => match crate::strip::strip_types(&src, rel) {
            Ok(js) => ([(header::CONTENT_TYPE, "text/javascript")], js).into_response(),
            Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
        },
    }
}

/// `file` (relative to `<project>/lib/`) served the way scene files are: `.ts` stripped, the
/// rest unchanged. 404 for a path that climbs out of `lib/`.
pub(crate) async fn lib_response(
    project: &Path,
    file: &str,
    req: axum::extract::Request,
) -> axum::response::Response {
    use axum::http::StatusCode;
    use axum::response::IntoResponse;
    use tower::ServiceExt;

    if file.split('/').any(|c| c == ".." || c.is_empty()) {
        return StatusCode::NOT_FOUND.into_response();
    }
    let lib = project.join("lib");
    if file.ends_with(".ts") {
        return ts_response(&lib, file).await;
    }
    let (mut parts, body) = req.into_parts();
    let Ok(uri) = format!("/{file}").parse() else {
        return StatusCode::NOT_FOUND.into_response();
    };
    parts.uri = uri;
    tower_http::services::ServeDir::new(lib)
        .oneshot(axum::extract::Request::from_parts(parts, body))
        .await
        .into_response()
}

/// The project directory for a scene directory laid out as `<project>/scenes/<id>`, or `None`
/// for a standalone scene.
fn project_of(scene_dir: &Path) -> Option<std::path::PathBuf> {
    scene_dir
        .parent()
        .filter(|scenes| scenes.file_name().is_some_and(|n| n == "scenes"))
        .and_then(Path::parent)
        .filter(|p| p.join("video.toml").is_file())
        .map(Path::to_path_buf)
}

/// `/__cues.json` for a scene directory laid out as `<project>/scenes/<id>`: the scene's cue
/// names and their scene-local times, from `Video::load` (the one place cues are resolved).
/// 404 when the directory is not part of a project, so standalone scene fixtures see no cues; a
/// project that fails to load answers 500 with the error, which the page reports only if the
/// scene actually names a cue.
async fn cues_response(scene_dir: &Path) -> axum::response::Response {
    use axum::http::{StatusCode, header};
    use axum::response::IntoResponse;

    let (Some(project), Some(id)) = (
        project_of(scene_dir),
        scene_dir.file_name().and_then(|n| n.to_str()),
    ) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let id = id.to_string();
    let loaded = tokio::task::spawn_blocking(move || {
        crate::project::Video::load(&project)
            .map(|v| v.scenes.into_iter().find(|s| s.id == id).map(|s| s.cues))
    })
    .await;
    match loaded {
        Ok(Ok(Some(cues))) => (
            [(header::CONTENT_TYPE, "application/json")],
            serde_json::to_string(&cues).expect("cues serialize"),
        )
            .into_response(),
        Ok(Ok(None)) => StatusCode::NOT_FOUND.into_response(),
        Ok(Err(e)) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
    }
}

/// The `[beats]` grid as this scene sees it, for the pages `at` (`BeatGrid`, scene-local and
/// exact). 404 for a standalone scene or a project with no `[beats]`; a project that fails to
/// load answers 500, which the page reports only if the scene uses `beat:` or `bar:`.
async fn beats_response(scene_dir: &Path) -> axum::response::Response {
    use axum::http::{StatusCode, header};
    use axum::response::IntoResponse;

    let Some(project) = project_of(scene_dir) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let Some(id) = scene_dir.file_name().and_then(|n| n.to_str()) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let id = id.to_string();
    match tokio::task::spawn_blocking(move || scene_grid(&project, &id)).await {
        Ok(Ok(Some(grid))) => (
            [(header::CONTENT_TYPE, "application/json")],
            serde_json::to_string(&grid).expect("grid serializes"),
        )
            .into_response(),
        Ok(Ok(None)) => StatusCode::NOT_FOUND.into_response(),
        Ok(Err(e)) => (StatusCode::INTERNAL_SERVER_ERROR, e).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
    }
}

/// Scene `id`'s beat grid in project `project`, from the same durations and starts render uses
/// (placeholder takes allowed). `None` without `[beats]` or for an unknown scene.
fn scene_grid(project: &Path, id: &str) -> Result<Option<crate::project::BeatGrid>, String> {
    let video = crate::project::Video::load(project).map_err(|e| e.to_string())?;
    grid_in(project, &video, id)
}

/// `scene_grid` for a `video` already loaded from `project`.
fn grid_in(
    project: &Path,
    video: &crate::project::Video,
    id: &str,
) -> Result<Option<crate::project::BeatGrid>, String> {
    if video.beats.is_none() {
        return Ok(None);
    }
    let Some(idx) = video.scenes.iter().position(|s| s.id == id) else {
        return Ok(None);
    };
    let d = crate::mix::scene_durations(project, video).map_err(|e| e.to_string())?;
    let starts = crate::mix::scene_starts(&d.ms, &crate::mix::overlaps_ms(video));
    Ok(crate::mix::scene_grids(video, &starts)[idx])
}

/// The project's style name, resolved through `Video::load` so a bad style is reported the
/// same way everywhere. `Ok(None)` for a standalone scene or a project with no `style` key.
async fn project_style(
    scene_dir: &Path,
) -> Result<Option<(std::path::PathBuf, crate::style::Style)>, String> {
    let Some(project) = project_of(scene_dir) else {
        return Ok(None);
    };
    let loaded = tokio::task::spawn_blocking(move || {
        crate::project::Video::load_style(&project).map(|style| style.map(|s| (project, s)))
    })
    .await;
    match loaded {
        Ok(Ok(style)) => Ok(style),
        Ok(Err(e)) => Err(e.to_string()),
        Err(e) => Err(e.to_string()),
    }
}

/// `/__style.css` (the tokens as `:host` rules) or, with `fonts`, `/__style-fonts.css` (the
/// style's `@font-face` blocks, which only work in the document head). 404 when the project
/// names no style; see `style::page_css`.
async fn style_css_response(scene_dir: &Path, fonts: bool) -> axum::response::Response {
    use axum::http::{StatusCode, header};
    use axum::response::IntoResponse;

    match project_style(scene_dir).await {
        Ok(None) => StatusCode::NOT_FOUND.into_response(),
        Ok(Some((_, style))) => {
            let (host, font_css) = crate::style::page_css(style.tokens_css());
            (
                [(header::CONTENT_TYPE, "text/css")],
                if fonts { font_css } else { host },
            )
                .into_response()
        }
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e).into_response(),
    }
}

/// `/__style/<file>`: a file from the project's `styles/<name>/` directory (a font, say).
async fn style_file_response(scene_dir: &Path, file: &str) -> axum::response::Response {
    use axum::http::StatusCode;
    use axum::response::IntoResponse;
    use tower::ServiceExt;

    match project_style(scene_dir).await {
        Ok(Some((project, style))) => {
            let dir = project.join("styles").join(&style.name);
            if !dir.is_dir() {
                return match crate::style::built_in_file(&style.name, file) {
                    Some(bytes) => {
                        ([(axum::http::header::CONTENT_TYPE, "font/woff2")], bytes).into_response()
                    }
                    None => StatusCode::NOT_FOUND.into_response(),
                };
            }
            let req = axum::extract::Request::builder()
                .uri(format!("/{file}"))
                .body(axum::body::Body::empty())
                .expect("static request");
            tower_http::services::ServeDir::new(dir)
                .oneshot(req)
                .await
                .into_response()
        }
        Ok(None) => StatusCode::NOT_FOUND.into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e).into_response(),
    }
}

/// A hash of everything the scene server can serve for `scene_dir`: every file under it, the
/// runtime, kit and shape definitions (built-in and the project's `shapes/`), and for a project scene its cues and its style (tokens, page CSS and the
/// style directory or built-in files). Two scenes with equal fingerprints render equal frames
/// at equal (size, fps, time). `Err` when the project cannot be loaded; callers then skip
/// caching rather than guess. `fingerprint_covers_everything_the_server_serves` guards new routes.
pub(crate) fn scene_fingerprint(scene_dir: &Path) -> Result<[u8; 32], String> {
    use sha2::{Digest, Sha256};

    fn part(h: &mut Sha256, label: &str, bytes: &[u8]) {
        h.update((label.len() as u64).to_le_bytes());
        h.update(label.as_bytes());
        h.update((bytes.len() as u64).to_le_bytes());
        h.update(bytes);
    }
    fn tree(
        h: &mut Sha256,
        prefix: &str,
        root: &Path,
        rel: &Path,
        depth: u32,
    ) -> Result<(), String> {
        let dir = root.join(rel);
        let mut entries: Vec<_> = std::fs::read_dir(&dir)
            .map_err(|e| format!("{}: {e}", dir.display()))?
            .collect::<Result<_, _>>()
            .map_err(|e| format!("{}: {e}", dir.display()))?;
        entries.sort_by_key(|e| e.file_name());
        for e in entries {
            let rel = rel.join(e.file_name());
            let path = root.join(&rel);
            // Follow symlinks the way the file server does.
            let meta = std::fs::metadata(&path).map_err(|e| format!("{}: {e}", path.display()))?;
            if meta.is_dir() {
                if depth < 32 {
                    tree(h, prefix, root, &rel, depth + 1)?;
                }
            } else {
                let bytes = std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
                part(h, &format!("{prefix}{}", rel.display()), &bytes);
            }
        }
        Ok(())
    }

    let mut h = Sha256::new();
    part(&mut h, "runtime", RUNTIME_JS.as_bytes());
    part(&mut h, "kit", KIT_TS.as_bytes());
    // The shape definitions `shape()` reads (built-ins plus the project's `shapes/`); adding,
    // editing or deleting one must invalidate renders.
    part(
        &mut h,
        "shapes",
        crate::shapes::shapes_module(project_of(scene_dir).as_deref())?.as_bytes(),
    );
    tree(&mut h, "scene/", scene_dir, Path::new(""), 0)?;
    if let Some(project) = project_of(scene_dir) {
        let lib = project.join("lib");
        if lib.is_dir() {
            tree(&mut h, "lib/", &lib, Path::new(""), 0)?;
        }
        let id = scene_dir
            .file_name()
            .and_then(|n| n.to_str())
            .ok_or("scene directory has no name")?;
        // Loaded once: a load reads every scene, and grid, cues and style all come from it.
        let video = crate::project::Video::load(&project).map_err(|e| e.to_string())?;
        // Only with `[beats]`, so a project without it keeps the keys it had.
        if let Some(grid) = grid_in(&project, &video, id)? {
            part(
                &mut h,
                "beats",
                serde_json::to_string(&grid)
                    .expect("grid serializes")
                    .as_bytes(),
            );
        }
        let cues = video
            .scenes
            .into_iter()
            .find(|s| s.id == id)
            .map(|s| s.cues);
        part(
            &mut h,
            "cues",
            serde_json::to_string(&cues)
                .expect("cues serialize")
                .as_bytes(),
        );
        match video.style {
            None => part(&mut h, "style", b"none"),
            Some(style) => {
                let (host, fonts) = crate::style::page_css(style.tokens_css());
                part(&mut h, "style-name", style.name.as_bytes());
                part(&mut h, "style-host", host.as_bytes());
                part(&mut h, "style-fonts", fonts.as_bytes());
                let dir = project.join("styles").join(&style.name);
                if dir.is_dir() {
                    tree(&mut h, "style/", &dir, Path::new(""), 0)?;
                } else if let Some(files) = crate::style::built_in_tree(&style.name) {
                    for (path, bytes) in files {
                        part(&mut h, &format!("style/{path}"), &bytes);
                    }
                }
            }
        }
    }
    Ok(h.finalize().into())
}

/// A spawned task that is aborted when dropped, so a failed `launch` (or a
/// dropped `Stage`) leaves no server or event-handler task behind.
struct Task(JoinHandle<()>);

impl Drop for Task {
    fn drop(&mut self) {
        self.0.abort();
    }
}

pub struct Stage {
    browser: Browser,
    page: Page,
    _handler: Task,
    _server: Task,
    shot: CaptureScreenshotParams,
    // Killed when dropped. Declared before `_profile`, so it dies before its profile is removed.
    child: Child,
    // Held so the profile directory outlives the browser process.
    _profile: tempfile::TempDir,
}

/// Start the browser on `profile`, giving up after `timeout`.
async fn launch_browser(
    browser_path: &Path,
    profile: &Path,
    (width, height): (u32, u32),
    timeout: Duration,
) -> Result<(Browser, chromiumoxide::Handler, Child), StageError> {
    // chromiumoxide prepends "--" to each arg itself.
    let builder = BrowserConfig::builder()
        .arg("disable-partial-raster")
        .arg("hide-scrollbars")
        // WebGL without a GPU: newer Chrome no longer falls back to SwiftShader unless asked.
        .arg("enable-unsafe-swiftshader")
        .window_size(width, height)
        .user_data_dir(profile);
    crate::launch::launch(builder, browser_path, timeout)
        .await
        .map_err(StageError::Launch)
}

/// Start the browser, load `about:blank`, evaluate `1+1` and close it again: the smallest run
/// that proves the browser can serve pages here. Bounded, so a hung browser cannot hang doctor.
pub async fn smoke(browser_path: &Path) -> Result<(), StageError> {
    const BUDGET: Duration = Duration::from_secs(10);
    let profile = tempfile::tempdir()?;
    let (mut browser, mut events, mut child) =
        launch_browser(browser_path, profile.path(), (800, 600), BUDGET).await?;
    let _handler = Task(tokio::spawn(async move {
        while events.next().await.is_some() {}
    }));
    let probe = async {
        let page = browser.new_page("about:blank").await.map_err(browser_err)?;
        let v = page
            .evaluate("1 + 1")
            .await
            .map_err(browser_err)?
            .into_value::<i64>()
            .map_err(browser_err)?;
        if v == 2 {
            Ok(())
        } else {
            Err(StageError::Browser(format!("1 + 1 evaluated to {v}")))
        }
    };
    let result = match tokio::time::timeout(BUDGET, probe).await {
        Ok(r) => r,
        Err(_) => Err(StageError::Browser(format!(
            "the browser started but did not answer within {BUDGET:?}"
        ))),
    };
    let _ = browser.close().await;
    let _ = child.wait().await;
    result
}

impl Stage {
    /// Serve `scene_dir`, launch the browser at `width` x `height` and wait
    /// until the scene's `__seek` exists.
    pub async fn launch(
        browser_path: &Path,
        scene_dir: &Path,
        (width, height): (u32, u32),
    ) -> Result<Stage, StageError> {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
        let url = format!("http://{}/index.html", listener.local_addr()?);
        let app = scene_server(scene_dir);
        let server = Task(tokio::spawn(async move {
            let _ = axum::serve(listener, app).await;
        }));

        let profile = tempfile::tempdir()?;
        let (browser, mut events, child) = launch_browser(
            browser_path,
            profile.path(),
            (width, height),
            Duration::from_millis(LAUNCH_TIMEOUT),
        )
        .await?;
        let handler = Task(tokio::spawn(async move {
            while events.next().await.is_some() {}
        }));

        let page = browser.new_page("about:blank").await.map_err(browser_err)?;
        page.execute(SetDeviceMetricsOverrideParams::new(
            width as i64,
            height as i64,
            1.0,
            false,
        ))
        .await
        .map_err(browser_err)?;
        page.goto(url.as_str()).await.map_err(browser_err)?;

        let deadline = Instant::now() + READY_TIMEOUT;
        loop {
            let ready = page
                .evaluate("typeof window.__seek === 'function'")
                .await
                .map_err(browser_err)?
                .into_value::<bool>()
                .map_err(browser_err)?;
            if ready {
                break;
            }
            let failure = page
                .evaluate("window.__sceneError || ''")
                .await
                .map_err(browser_err)?
                .into_value::<String>()
                .map_err(browser_err)?;
            if !failure.is_empty() {
                return Err(StageError::Scene(failure));
            }
            if Instant::now() >= deadline {
                return Err(StageError::NotReady(READY_TIMEOUT));
            }
            tokio::time::sleep(READY_POLL).await;
        }

        let shot = CaptureScreenshotParams::builder()
            .format(CaptureScreenshotFormat::Png)
            .optimize_for_speed(true)
            .build();
        Ok(Stage {
            browser,
            page,
            _handler: handler,
            _server: server,
            shot,
            child,
            _profile: profile,
        })
    }

    /// Evaluates `expr` in the page and returns its string value. Tests use it to
    /// read computed styles after a seek.
    #[cfg(test)]
    pub async fn eval_string(&self, expr: &str) -> Result<String, StageError> {
        self.page
            .evaluate(expr)
            .await
            .map_err(browser_err)?
            .into_value::<String>()
            .map_err(browser_err)
    }

    /// Seeks to `ms` and waits for the scene's seek to settle, without a screenshot.
    #[cfg(test)]
    pub async fn seek(&self, ms: f64) -> Result<(), StageError> {
        self.page
            .evaluate(format!("__seek({ms})"))
            .await
            .map_err(browser_err)?;
        Ok(())
    }

    /// PNG bytes of frame `i` at `fps`. The time is computed from the integer
    /// index so no rounding error accumulates.
    pub async fn frame(&self, i: u32, fps: u32) -> Result<Vec<u8>, StageError> {
        self.frame_at(i as f64 * 1000.0 / fps as f64).await
    }

    /// PNG bytes of the page seeked to `ms`. After the seek the page waits for
    /// one animation frame before the screenshot. Capturing right after a seek
    /// gave frames that differed between runs (27 of 750 in a shuffled 7-worker
    /// pilot render); waiting a frame, or capturing twice and keeping the
    /// second, gave 0 of 750 on every run, and the frame wait is the cheaper of
    /// the two. [checked on the pilot scene; the reason is not understood]
    pub async fn frame_at(&self, ms: f64) -> Result<Vec<u8>, StageError> {
        self.frame_at_timed(ms, None).await
    }

    /// `frame` that adds the time of each phase to `times` when given. Same awaits in the same
    /// order either way; the clock is only read when `times` is `Some`.
    pub async fn frame_timed(
        &self,
        i: u32,
        fps: u32,
        times: Option<&mut PhaseTimes>,
    ) -> Result<Vec<u8>, StageError> {
        self.frame_at_timed(i as f64 * 1000.0 / fps as f64, times)
            .await
    }

    async fn frame_at_timed(
        &self,
        ms: f64,
        mut times: Option<&mut PhaseTimes>,
    ) -> Result<Vec<u8>, StageError> {
        let mut lap = Lap::start(times.is_some());
        let (seek, settle) = self.settle_timed(ms, &mut lap).await?;
        let r = self
            .page
            .execute(self.shot.clone())
            .await
            .map_err(browser_err)?;
        let capture = lap.lap();
        let data: &[u8] = r.result.data.as_ref();
        let png = base64::engine::general_purpose::STANDARD.decode(data)?;
        if let Some(t) = times.as_mut() {
            t.seek += seek;
            t.settle += settle;
            t.capture += capture;
            t.decode += lap.lap();
        }
        Ok(png)
    }

    /// Seeks to `ms`, waits one animation frame, then evaluates `expr` and returns its string
    /// value. Same seek and frame wait as `frame_at`, for measuring the page instead of drawing it.
    pub async fn eval_string_at(&self, ms: f64, expr: &str) -> Result<String, StageError> {
        self.settle_at(ms).await?;
        self.page
            .evaluate(expr)
            .await
            .map_err(browser_err)?
            .into_value::<String>()
            .map_err(browser_err)
    }

    /// Seeks to `ms` and waits for the page's next animation frame.
    async fn settle_at(&self, ms: f64) -> Result<(), StageError> {
        self.settle_timed(ms, &mut Lap::start(false)).await?;
        Ok(())
    }

    /// The one seek-and-frame-wait every capture path uses; returns the time of the seek and of
    /// the wait (zero when `lap` is off).
    async fn settle_timed(
        &self,
        ms: f64,
        lap: &mut Lap,
    ) -> Result<(Duration, Duration), StageError> {
        self.page
            .evaluate(format!("__seek({ms})"))
            .await
            .map_err(browser_err)?;
        let seek = lap.lap();
        tokio::time::timeout(FRAME_TIMEOUT, self.page.evaluate(NEXT_FRAME))
            .await
            .map_err(|_| StageError::FrameTimeout(FRAME_TIMEOUT))?
            .map_err(browser_err)?;
        Ok((seek, lap.lap()))
    }

    pub async fn close(mut self) -> Result<(), StageError> {
        self.browser.close().await.map_err(browser_err)?;
        self.child.wait().await.map_err(browser_err)?;
        Ok(())
    }
}

#[cfg(test)]
#[allow(
    clippy::disallowed_methods,
    clippy::disallowed_macros,
    reason = "tests gate on ESKER_BROWSER/ffmpeg from the environment and report skips on stderr; there is no adapter in test code"
)]
mod tests {
    use super::*;
    use sha2::{Digest, Sha256};
    use std::path::PathBuf;

    const FPS: u32 = 30;
    const N: u32 = 12;

    fn browser() -> Option<PathBuf> {
        match std::env::var_os("ESKER_BROWSER") {
            Some(p) => Some(PathBuf::from(p)),
            None => {
                eprintln!("ESKER_BROWSER not set: skipping stage browser test");
                None
            }
        }
    }

    fn fixture() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/stage-scene")
    }

    async fn stage(path: &Path) -> Stage {
        Stage::launch(path, &fixture(), (640, 360)).await.unwrap()
    }

    async fn hash(stage: &Stage, i: u32) -> String {
        let png = stage.frame(i, FPS).await.unwrap();
        hex::encode(Sha256::digest(&png))
    }

    #[tokio::test]
    async fn reruns_and_shuffled_order_give_identical_frames() {
        let Some(path) = browser() else { return };
        let a = stage(&path).await;
        let mut first = Vec::new();
        for i in 0..N {
            first.push(hash(&a, i).await);
        }
        a.close().await.unwrap();

        // Fresh browser, frames in a fixed shuffled order.
        let b = stage(&path).await;
        let order = [7, 0, 11, 3, 3, 9, 1, 10, 5, 2, 8, 6, 4];
        for i in order {
            assert_eq!(hash(&b, i).await, first[i as usize], "frame {i}");
        }
        b.close().await.unwrap();
    }

    #[tokio::test]
    async fn different_times_give_different_frames() {
        let Some(path) = browser() else { return };
        let s = stage(&path).await;
        let mut seen = std::collections::HashSet::new();
        for i in 0..N {
            assert!(
                seen.insert(hash(&s, i).await),
                "frame {i} repeated an earlier frame"
            );
        }
        s.close().await.unwrap();
    }

    fn style_scene(name: &str) -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures")
            .join(name)
            .join("scenes/main")
    }

    /// RGB of the pixel at (x, y) in a PNG.
    fn pixel(png_bytes: &[u8], x: usize, y: usize) -> [u8; 3] {
        let mut reader = png::Decoder::new(std::io::Cursor::new(png_bytes))
            .read_info()
            .unwrap();
        let mut buf = vec![0; reader.output_buffer_size().unwrap()];
        let info = reader.next_frame(&mut buf).unwrap();
        let n = info.color_type.samples();
        let at = (y * info.width as usize + x) * n;
        [buf[at], buf[at + 1], buf[at + 2]]
    }

    #[tokio::test]
    async fn a_projects_style_tokens_reach_html_and_svg_in_the_shadow_root() {
        let Some(path) = browser() else { return };
        let s = Stage::launch(&path, &style_scene("style-basic"), (400, 300))
            .await
            .unwrap();
        let png = s.frame_at(0.0).await.unwrap();
        assert_eq!(
            pixel(&png, 380, 280),
            [255, 0, 0],
            "var(--color-bg) on HTML"
        );
        assert_eq!(pixel(&png, 70, 70), [0, 0, 255], "var(--fill-blue) on HTML");
        assert_eq!(
            pixel(&png, 250, 100),
            [0, 0, 255],
            "var(--fill-blue) on SVG fill"
        );
        // The stroke is 20px wide and centred on x=200, so x=192 is stroke, x=180 is not.
        assert_eq!(
            pixel(&png, 192, 100),
            [0, 255, 0],
            "var(--stroke) on stroke-width"
        );
        assert_eq!(pixel(&png, 180, 100), [255, 0, 0]);
        let computed = s
            .eval_string(
                "(() => { const r = document.getElementById('scene-root').shadowRoot; \
                 const c = (id, p) => getComputedStyle(r.getElementById(id))[p]; \
                 return [c('bg','backgroundColor'), c('r','fill'), c('r','strokeWidth')].join('|') })()",
            )
            .await
            .unwrap();
        assert_eq!(computed, "rgb(255, 0, 0)|rgb(0, 0, 255)|20px");
        s.close().await.unwrap();
    }

    #[tokio::test]
    async fn an_svg_box_at_the_svg_edge_keeps_its_whole_stroke_unless_the_scene_clips() {
        let Some(path) = browser() else { return };
        // The rect sits at x=0 of an svg placed at left:100px; its 20px stroke covers x 90..110,
        // so x=95 is outside the svg's own box.
        let s = Stage::launch(&path, &style_scene("svg-overflow"), (400, 300))
            .await
            .unwrap();
        let png = s.frame_at(0.0).await.unwrap();
        assert_eq!(pixel(&png, 95, 150), [0, 255, 0], "stroke outside the svg");
        assert_eq!(pixel(&png, 105, 150), [0, 255, 0], "stroke inside the svg");
        s.close().await.unwrap();

        let s = Stage::launch(&path, &style_scene("svg-overflow-hidden"), (400, 300))
            .await
            .unwrap();
        let png = s.frame_at(0.0).await.unwrap();
        assert_eq!(
            pixel(&png, 95, 150),
            [0x12, 0x26, 0x3a],
            "a scene's own svg overflow: hidden still clips"
        );
        assert_eq!(pixel(&png, 105, 150), [0, 255, 0]);
        s.close().await.unwrap();
    }

    #[tokio::test]
    async fn the_built_in_paper_style_renders_its_bundled_fonts_identically_twice() {
        let Some(path) = browser() else { return };
        let s = Stage::launch(&path, &style_scene("style-paper"), (640, 360))
            .await
            .unwrap();
        let first = s.frame_at(0.0).await.unwrap();
        let loaded = s
            .eval_string(
                "(async () => { await document.fonts.ready; \
                 return [document.fonts.check('700 40px Caveat'), \
                 document.fonts.check('400 40px Nunito'), \
                 [...document.fonts].filter(f => f.status === 'loaded').length].join('|') })()",
            )
            .await
            .unwrap();
        assert_eq!(
            loaded, "true|true|2",
            "both bundled fonts load from the binary"
        );
        assert_eq!(
            pixel(&first, 600, 340),
            [0xfa, 0xf6, 0xec],
            "paper background"
        );
        assert_eq!(s.frame_at(0.0).await.unwrap(), first, "same frame twice");
        s.close().await.unwrap();
    }

    #[tokio::test]
    async fn compact_density_shrinks_the_paper_type_of_a_dense_scene() {
        let Some(path) = browser() else { return };
        let fixture =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/style-paper-dense");
        let tmp = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(tmp.path().join("scenes/main")).unwrap();
        for rel in [
            "video.toml",
            "scenes/main/index.html",
            "scenes/main/scene.ts",
        ] {
            std::fs::copy(fixture.join(rel), tmp.path().join(rel)).unwrap();
        }
        let toml = std::fs::read_to_string(tmp.path().join("video.toml")).unwrap();
        let compact = toml.replace(
            "style = \"paper\"\n",
            "style = \"paper\"\ndensity = \"compact\"\n",
        );
        assert_ne!(compact, toml);
        // title, heading, body, label
        for (toml, sizes) in [
            (toml, "120px|72px|36px|32px"),
            (compact, "80px|48px|28px|24px"),
        ] {
            std::fs::write(tmp.path().join("video.toml"), toml).unwrap();
            let s = Stage::launch(&path, &tmp.path().join("scenes/main"), (1280, 720))
                .await
                .unwrap();
            let computed = s
                .eval_string(
                    "(() => { const r = document.getElementById('scene-root').shadowRoot; \
                     return ['title', 'heading', 'body', 'label']\
                     .map(id => getComputedStyle(r.getElementById(id)).fontSize).join('|') })()",
                )
                .await
                .unwrap();
            assert_eq!(computed, sizes);
            s.close().await.unwrap();
        }
    }

    #[tokio::test]
    async fn a_project_without_a_style_renders_with_var_unresolved() {
        let Some(path) = browser() else { return };
        let s = Stage::launch(&path, &style_scene("style-none"), (400, 300))
            .await
            .unwrap();
        let png = s.frame_at(0.0).await.unwrap();
        // The page background (#12263a) shows through: var(--color-bg) resolved to nothing.
        assert_eq!(pixel(&png, 380, 280), [0x12, 0x26, 0x3a]);
        s.close().await.unwrap();
    }

    async fn get(app: axum::Router, uri: &str) -> (axum::http::StatusCode, String) {
        use tower::ServiceExt;
        let req = axum::extract::Request::builder()
            .uri(uri)
            .body(axum::body::Body::empty())
            .unwrap();
        let res = app.oneshot(req).await.unwrap();
        let status = res.status();
        let body = axum::body::to_bytes(res.into_body(), usize::MAX)
            .await
            .unwrap();
        (status, String::from_utf8_lossy(&body).into_owned())
    }

    #[tokio::test]
    async fn the_scene_server_serves_style_css_fonts_and_style_files() {
        let tmp = tempfile::tempdir().unwrap();
        let proj = tmp.path();
        let write = |rel: &str, text: &str| {
            let p = proj.join(rel);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, text).unwrap();
        };
        write(
            "video.toml",
            "schema = 1\ntitle = \"t\"\nsize = [100, 100]\nfps = 30\nvoice = \"narrator\"\nstyle = \"fx\"\n[[scene]]\nid = \"main\"\n",
        );
        write(
            "styles/fx/tokens.css",
            "@font-face { font-family: F; src: url(f.woff2); }\n:root { --a: 1; }",
        );
        write("styles/fx/STYLE.md", "x");
        write("styles/fx/f.woff2", "FONT");
        write("scenes/main/scene.ts", "export default {}");
        let app = || scene_server(&proj.join("scenes/main"));

        let (st, css) = get(app(), "/__style.css").await;
        assert!(st.is_success());
        assert!(
            css.contains(":host { --a: 1; }") && !css.contains("@font-face"),
            "{css}"
        );
        let (_, fonts) = get(app(), "/__style-fonts.css").await;
        assert!(fonts.contains("url(__style/f.woff2)"), "{fonts}");
        assert_eq!(get(app(), "/__style/f.woff2").await.1, "FONT");
        assert_eq!(
            get(app(), "/__style/..%2Fx").await.0,
            axum::http::StatusCode::NOT_FOUND
        );
    }

    #[tokio::test]
    async fn the_scene_server_has_no_style_css_without_a_style_key() {
        let dir = style_scene("style-none");
        assert_eq!(
            get(scene_server(&dir), "/__style.css").await.0,
            axum::http::StatusCode::NOT_FOUND
        );
    }

    /// Per-phase timing for the 1-process speed gap. Run with
    /// `ESKER_BROWSER=... cargo test --release stage_profile -- --ignored --nocapture`.
    #[tokio::test]
    #[ignore]
    async fn stage_profile() {
        let Some(path) = browser() else { return };
        // ESKER_PROFILE_SCENE: dir with index.html rendered at 1920x1080.
        let s = match std::env::var_os("ESKER_PROFILE_SCENE") {
            Some(dir) => Stage::launch(&path, Path::new(&dir), (1920, 1080))
                .await
                .unwrap(),
            None => stage(&path).await,
        };
        let n = 300u32;
        let (mut seek, mut s1, mut s2, mut dec, mut sha) = (
            Duration::ZERO,
            Duration::ZERO,
            Duration::ZERO,
            Duration::ZERO,
            Duration::ZERO,
        );
        let t0 = Instant::now();
        for i in 0..n {
            let ms = i as f64 * 1000.0 / 60.0;
            let t = Instant::now();
            s.page.evaluate(format!("__seek({ms})")).await.unwrap();
            seek += t.elapsed();
            let t = Instant::now();
            s.page.evaluate(NEXT_FRAME).await.unwrap();
            s1 += t.elapsed();
            let t = Instant::now();
            let r = s.page.execute(s.shot.clone()).await.unwrap();
            s2 += t.elapsed();
            let t = Instant::now();
            let data: &[u8] = r.result.data.as_ref();
            let png = base64::engine::general_purpose::STANDARD
                .decode(data)
                .unwrap();
            dec += t.elapsed();
            let t = Instant::now();
            let _ = Sha256::digest(&png);
            sha += t.elapsed();
        }
        let per = |d: Duration| d.as_secs_f64() * 1000.0 / n as f64;
        eprintln!(
            "{n} frames {:.1} fps | ms/frame seek {:.2} shot1 {:.2} shot2 {:.2} b64 {:.3} sha {:.3}",
            n as f64 / t0.elapsed().as_secs_f64(),
            per(seek),
            per(s1),
            per(s2),
            per(dec),
            per(sha)
        );
        s.close().await.unwrap();
    }
}
