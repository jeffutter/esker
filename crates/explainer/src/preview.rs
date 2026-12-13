//! Preview: a local server that plays a project's scenes in the user's own browser and tells
//! the page to reload when a scene, a take or `video.toml` changes.
//!
//! Callers see `run`. The routes, the embedded player, the file watcher and its coalescing are
//! hidden here. Everything is served on 127.0.0.1 only.
//!
//! The page drives each scene by calling its `window.__seek(ms)` inside an iframe; scene pages
//! are the interim `scenes/<id>/index.html` layout (the same one `still` and `render` use).
//! The scene server in `stage` serves each scene directory; `/__runtime.js` and `/__kit.js` are
//! also served at the root because the interim `index.html` loads the runtime by absolute path.

use crate::project::{Ms, Video, take_audio_path};
use axum::Router;
use axum::extract::{Path as UrlPath, Request, State};
use axum::http::{StatusCode, Uri, header};
use axum::response::sse::{Event, KeepAlive, Sse};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use notify::{RecommendedWatcher, RecursiveMode, Watcher};
use rust_embed::RustEmbed;
use serde::Serialize;
use std::collections::BTreeMap;
use std::convert::Infallible;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::broadcast;
use tokio_stream::StreamExt;
use tokio_stream::wrappers::BroadcastStream;
use tower::ServiceExt;

/// Edits that arrive less than this long after the previous one produce one reload.
const COALESCE: Duration = Duration::from_millis(100);
/// Length shown for a scene that has no narration timing at all.
const DEFAULT_SCENE_MS: Ms = 5000;
/// Room left after the last narrated word, so the end of a scene can be looked at.
const TAIL_MS: Ms = 1000;

#[derive(RustEmbed)]
#[folder = "ui/"]
struct Ui;

#[derive(Debug, thiserror::Error)]
pub enum PreviewError {
    #[error("cannot listen on 127.0.0.1:{port}: {source}")]
    Bind { port: u16, source: std::io::Error },
    #[error("cannot watch {}: {source}", path.display())]
    Watch {
        path: PathBuf,
        source: notify::Error,
    },
    #[error("server: {0}")]
    Serve(#[from] std::io::Error),
}

/// A bound server whose watcher is running. Dropping it stops the watcher.
pub struct Preview {
    pub url: String,
    listener: tokio::net::TcpListener,
    app: Router,
    _watcher: RecommendedWatcher,
}

impl Preview {
    /// Serves until the process ends or the future is dropped.
    pub async fn serve(self) -> Result<(), PreviewError> {
        axum::serve(self.listener, self.app).await?;
        Ok(())
    }
}

/// Binds `127.0.0.1:port` (0 picks a free port) and starts watching `dir`; nothing is served
/// until `Preview::serve` runs.
pub async fn start(dir: &Path, port: u16) -> Result<Preview, PreviewError> {
    // Event paths are canonical (on macOS /tmp is /private/tmp), so compare against that form.
    let dir = std::fs::canonicalize(dir).unwrap_or_else(|_| dir.to_path_buf());
    let (reload, _) = broadcast::channel::<()>(16);
    let watcher = watch(&dir, reload.clone())?;
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", port))
        .await
        .map_err(|source| PreviewError::Bind { port, source })?;
    let url = format!("http://{}/", listener.local_addr()?);

    let state = Arc::new(AppState { dir, reload });
    let scenes = state.dir.join("scenes");
    let app = Router::new()
        .route("/", get(|| async { ui_file("index.html") }))
        .route(
            "/ui/{*path}",
            get(|UrlPath(p): UrlPath<String>| async move { ui_file(&p) }),
        )
        .route("/api/project", get(project_json))
        .route("/events", get(events))
        .route("/scene/{id}/{*rest}", get(scene_file))
        .route_service("/__runtime.js", crate::stage::scene_server(&scenes))
        .route_service("/__kit.js", crate::stage::scene_server(&scenes))
        .nest_service(
            "/takes",
            tower_http::services::ServeDir::new(state.dir.join("takes")),
        )
        .with_state(state);
    Ok(Preview {
        url,
        listener,
        app,
        _watcher: watcher,
    })
}

/// Serves `dir` until the process is stopped. `announce` gets the URL once it is listening.
pub async fn run(dir: &Path, port: u16, announce: impl FnOnce(&str)) -> Result<(), PreviewError> {
    let preview = start(dir, port).await?;
    announce(&preview.url);
    preview.serve().await
}

/// Opens `url` in the default browser, best effort.
pub fn open_in_browser(url: &str) {
    let program = if cfg!(target_os = "macos") {
        "open"
    } else {
        "xdg-open"
    };
    let _ = std::process::Command::new(program).arg(url).spawn();
}

struct AppState {
    dir: PathBuf,
    reload: broadcast::Sender<()>,
}
type Shared = State<Arc<AppState>>;

fn ui_file(path: &str) -> Response {
    match Ui::get(path) {
        Some(f) => {
            let kind = match path.rsplit('.').next() {
                Some("html") => "text/html; charset=utf-8",
                Some("js") => "text/javascript",
                Some("css") => "text/css",
                _ => "application/octet-stream",
            };
            ([(header::CONTENT_TYPE, kind)], f.data.into_owned()).into_response()
        }
        None => StatusCode::NOT_FOUND.into_response(),
    }
}

#[derive(Serialize)]
struct SceneInfo {
    id: String,
    duration_ms: Ms,
    cues: BTreeMap<String, Ms>,
    /// Whether `takes/<id>.wav` exists.
    take: bool,
}

#[derive(Serialize)]
#[serde(untagged)]
enum ProjectInfo {
    Ok {
        title: String,
        size: [u32; 2],
        scenes: Vec<SceneInfo>,
    },
    Error {
        error: String,
    },
}

/// Loaded on every request so edits to `video.toml` and narration show up without a restart.
/// A project that does not load is reported in the body, not as an HTTP error.
async fn project_json(State(state): Shared) -> axum::Json<ProjectInfo> {
    let dir = state.dir.clone();
    let info = tokio::task::spawn_blocking(move || match Video::load(&dir) {
        Err(e) => ProjectInfo::Error {
            error: e.to_string(),
        },
        Ok(v) => ProjectInfo::Ok {
            title: v.title.clone(),
            size: v.size,
            scenes: v
                .scenes
                .iter()
                .map(|s| {
                    let last_word = s.words.iter().filter_map(|w| w.end_ms).max();
                    let last_cue = s.cues.values().copied().max();
                    let spoken = last_word.max(last_cue);
                    SceneInfo {
                        id: s.id.clone(),
                        duration_ms: spoken.map_or(DEFAULT_SCENE_MS, |m| m + TAIL_MS),
                        cues: s.cues.clone(),
                        take: take_audio_path(&dir, &s.id).is_file(),
                    }
                })
                .collect(),
        },
    })
    .await
    .unwrap_or_else(|e| ProjectInfo::Error {
        error: e.to_string(),
    });
    axum::Json(info)
}

async fn events(
    State(state): Shared,
) -> Sse<impl tokio_stream::Stream<Item = Result<Event, Infallible>>> {
    // Browsers drop an event with empty data, so each carries its name as data.
    // Subscribe before the first event is sent, so a client that has seen "ready" misses nothing.
    let rx = state.reload.subscribe();
    let ready = tokio_stream::once(Ok(Event::default().event("ready").data("ready")));
    let reloads = BroadcastStream::new(rx).filter_map(|r| {
        r.ok()
            .map(|()| Ok(Event::default().event("reload").data("reload")))
    });
    Sse::new(ready.chain(reloads)).keep_alive(KeepAlive::default())
}

/// `/scene/<id>/<rest>`: the scene server for `scenes/<id>`, with the prefix removed.
async fn scene_file(
    State(state): Shared,
    UrlPath((id, rest)): UrlPath<(String, String)>,
    req: Request,
) -> Response {
    let scene_dir = state.dir.join("scenes").join(&id);
    if id.contains(['/', '\\']) || id == ".." || id == "." || !scene_dir.is_dir() {
        return StatusCode::NOT_FOUND.into_response();
    }
    let Ok(uri) = format!("/{rest}").parse::<Uri>() else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let (mut parts, body) = req.into_parts();
    parts.uri = uri;
    crate::stage::scene_server(&scene_dir)
        .oneshot(Request::from_parts(parts, body))
        .await
        .into_response()
}

/// Starts a watcher on the scenes, the takes and `video.toml`; each burst of changes sends one
/// message on `reload`. The returned watcher must be kept alive.
fn watch(dir: &Path, reload: broadcast::Sender<()>) -> Result<RecommendedWatcher, PreviewError> {
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<()>();
    let scenes = dir.join("scenes");
    let takes = dir.join("takes");
    let video = dir.join("video.toml");
    let relevant = {
        let (scenes, takes, video) = (scenes.clone(), takes.clone(), video.clone());
        move |p: &Path| p.starts_with(&scenes) || p.starts_with(&takes) || p == video
    };
    let mut watcher = notify::recommended_watcher(move |res: notify::Result<notify::Event>| {
        let Ok(ev) = res else { return };
        if matches!(ev.kind, notify::EventKind::Access(_)) {
            return;
        }
        if ev.paths.iter().any(|p| relevant(p)) {
            let _ = tx.send(());
        }
    })
    .map_err(|source| PreviewError::Watch {
        path: dir.to_path_buf(),
        source,
    })?;
    // The directory itself (not recursively) catches `video.toml` being replaced by an editor.
    for (path, mode) in [
        (dir.to_path_buf(), RecursiveMode::NonRecursive),
        (scenes, RecursiveMode::Recursive),
        (takes, RecursiveMode::Recursive),
    ] {
        if !path.exists() {
            continue;
        }
        watcher
            .watch(&path, mode)
            .map_err(|source| PreviewError::Watch { path, source })?;
    }
    tokio::spawn(async move {
        while rx.recv().await.is_some() {
            // Wait for a quiet period, so a slow burst of writes is still one reload.
            while let Ok(Some(())) = tokio::time::timeout(COALESCE, rx.recv()).await {}
            let _ = reload.send(());
        }
    });
    Ok(watcher)
}
