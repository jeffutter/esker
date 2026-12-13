//! Stage: a pinned headless browser showing one scene, captured one frame at a time.
//!
//! Everything about the browser (flags, CDP, the local scene server, readiness
//! polling and the frame wait before each capture) is hidden here. The scene page must define
//! `window.__seek(ms)`, a pure function that puts the page in the state for
//! that time. Callers see `Stage::launch`, `Stage::frame`, `Stage::frame_at`, `Stage::eval_string_at` and
//! `Stage::close`.

use base64::Engine;
use chromiumoxide::browser::{Browser, BrowserConfig};
use chromiumoxide::cdp::browser_protocol::emulation::SetDeviceMetricsOverrideParams;
use chromiumoxide::cdp::browser_protocol::page::{
    CaptureScreenshotFormat, CaptureScreenshotParams,
};
use chromiumoxide::page::Page;
use futures::StreamExt;
use std::path::Path;
use std::time::{Duration, Instant};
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
    #[error("cannot start the browser: {0}")]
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
            if path == "/__cues.json" {
                return cues_response(&dir).await;
            }
            let rel = path.trim_start_matches('/');
            let safe = !rel.split('/').any(|c| c == ".." || c.is_empty());
            if rel.ends_with(".ts") && safe {
                let file = dir.join(rel);
                return match tokio::fs::read_to_string(&file).await {
                    Err(_) => StatusCode::NOT_FOUND.into_response(),
                    Ok(src) => match crate::strip::strip_types(&src, rel) {
                        Ok(js) => ([JS], js).into_response(),
                        Err(e) => {
                            (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response()
                        }
                    },
                };
            }
            files.oneshot(req).await.into_response()
        }
    })
}

/// `/__cues.json` for a scene directory laid out as `<project>/scenes/<id>`: the scene's cue
/// names and their scene-local times, from `Video::load` (the one place cues are resolved).
/// 404 when the directory is not part of a project, so standalone scene fixtures see no cues; a
/// project that fails to load answers 500 with the error, which the page reports only if the
/// scene actually names a cue.
async fn cues_response(scene_dir: &Path) -> axum::response::Response {
    use axum::http::{StatusCode, header};
    use axum::response::IntoResponse;

    let project = scene_dir
        .parent()
        .filter(|scenes| scenes.file_name().is_some_and(|n| n == "scenes"))
        .and_then(Path::parent)
        .filter(|p| p.join("video.toml").is_file())
        .map(Path::to_path_buf);
    let (Some(project), Some(id)) = (project, scene_dir.file_name().and_then(|n| n.to_str()))
    else {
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
    // Held so the profile directory outlives the browser process.
    _profile: tempfile::TempDir,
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
        // chromiumoxide prepends "--" to each arg itself.
        let config = BrowserConfig::builder()
            .chrome_executable(browser_path)
            .arg("disable-partial-raster")
            .arg("hide-scrollbars")
            .window_size(width, height)
            .viewport(None)
            .user_data_dir(profile.path())
            .build()
            .map_err(StageError::Launch)?;
        let (browser, mut events) = Browser::launch(config)
            .await
            .map_err(|e| StageError::Launch(e.to_string()))?;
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
        self.settle_at(ms).await?;
        let r = self
            .page
            .execute(self.shot.clone())
            .await
            .map_err(browser_err)?;
        let data: &[u8] = r.result.data.as_ref();
        Ok(base64::engine::general_purpose::STANDARD.decode(data)?)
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
        self.page
            .evaluate(format!("__seek({ms})"))
            .await
            .map_err(browser_err)?;
        tokio::time::timeout(FRAME_TIMEOUT, self.page.evaluate(NEXT_FRAME))
            .await
            .map_err(|_| StageError::FrameTimeout(FRAME_TIMEOUT))?
            .map_err(browser_err)?;
        Ok(())
    }

    pub async fn close(mut self) -> Result<(), StageError> {
        self.browser.close().await.map_err(browser_err)?;
        self.browser.wait().await.map_err(browser_err)?;
        Ok(())
    }
}

#[cfg(test)]
#[allow(
    clippy::disallowed_methods,
    clippy::disallowed_macros,
    reason = "tests gate on EXPLAINER_BROWSER/ffmpeg from the environment and report skips on stderr; there is no adapter in test code"
)]
mod tests {
    use super::*;
    use sha2::{Digest, Sha256};
    use std::path::PathBuf;

    const FPS: u32 = 30;
    const N: u32 = 12;

    fn browser() -> Option<PathBuf> {
        match std::env::var_os("EXPLAINER_BROWSER") {
            Some(p) => Some(PathBuf::from(p)),
            None => {
                eprintln!("EXPLAINER_BROWSER not set: skipping stage browser test");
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
        format!("{:x}", Sha256::digest(&png))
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

    /// Per-phase timing for the 1-process speed gap. Run with
    /// `EXPLAINER_BROWSER=... cargo test --release stage_profile -- --ignored --nocapture`.
    #[tokio::test]
    #[ignore]
    async fn stage_profile() {
        let Some(path) = browser() else { return };
        // EXPLAINER_PROFILE_SCENE: dir with index.html rendered at 1920x1080.
        let s = match std::env::var_os("EXPLAINER_PROFILE_SCENE") {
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
