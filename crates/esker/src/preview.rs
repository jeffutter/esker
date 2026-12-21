//! Preview: a local server that plays a project's scenes in the user's own browser and tells
//! the page to reload when a scene, a take or `video.toml` changes.
//!
//! "Changes" means a watched file was added or removed, or its modification time or length
//! differs. File events only prompt a look: the OS repeats them, delivers them late and sends
//! them for permission or xattr changes, none of which reloads the page.
//!
//! Callers see `run`. The routes, the embedded player, the file watcher and its coalescing are
//! hidden here. Everything is served on 127.0.0.1 only.
//!
//! The page drives each scene by calling its `window.__seek(ms)` inside an iframe; scene pages
//! are the interim `scenes/<id>/index.html` layout (the same one `still` and `render` use).
//! The scene server in `stage` serves each scene directory; `/__runtime.js` and `/__kit.js` are
//! also served at the root because the interim `index.html` loads the runtime by absolute path.
//! `/__shapes.js` is served here too, from the project (built-ins plus its `shapes/`).
//!
//! The music and effects are mixed in the background by `preview_mix` and served at `/mix/<version>`;
//! `/api/mix` says what is ready. The temp directory holding the mix is not watched.
//!
//! Review comments (`comments.json`, see `comments`) are served under `/api/comments`: list, add,
//! and resolve/reopen by id. `comments.json` is deliberately outside the watcher's relevant set,
//! so saving a comment never reloads the scene iframes; the page refetches on focus instead.

use crate::comments::{self, CommentsError};
use crate::preview_mix::{MixHost, MixStatus};
use crate::project::{Ms, Video};
use axum::Router;
use axum::extract::{Path as UrlPath, Request, State};
use axum::http::{StatusCode, Uri, header};
use axum::response::sse::{Event, KeepAlive, Sse};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use notify::{PathOp, RecursiveMode, Watcher};
use rust_embed::RustEmbed;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::convert::Infallible;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, SystemTime};
use tokio::sync::broadcast;
use tokio_stream::StreamExt;
use tokio_stream::wrappers::BroadcastStream;
use tower::ServiceExt;
use walkdir::WalkDir;

/// Edits that arrive less than this long after the previous one produce one reload.
const COALESCE: Duration = Duration::from_millis(100);

#[derive(RustEmbed)]
#[folder = "ui/"]
struct Ui;

#[derive(Debug, thiserror::Error)]
pub enum PreviewError {
    #[error("cannot listen on 127.0.0.1:{port}")]
    Bind { port: u16, source: std::io::Error },
    #[error("cannot watch {}", path.display())]
    Watch {
        path: PathBuf,
        source: notify::Error,
    },
    #[error("server")]
    Serve(#[from] std::io::Error),
}

impl belay_core::Categorize for PreviewError {
    fn category(&self) -> belay_core::Category {
        // A port that is taken or a watcher the system refuses is an environment problem.
        belay_core::Category::Unavailable
    }
}

/// A bound server whose watcher is running. Dropping it stops the watcher.
pub struct Preview {
    pub url: String,
    listener: tokio::net::TcpListener,
    app: Router,
    _watcher: Box<dyn Watcher + Send>,
    /// Set when the OS file watcher could not start and polling is used instead: the OS error.
    pub watch_fallback: Option<String>,
    /// How often the polling watcher looks, meaningful when `watch_fallback` is set.
    pub poll_interval: Duration,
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
///
/// `ffmpeg` mixes the project's music and effects for playback; without it the page says so.
pub async fn start(
    dir: &Path,
    port: u16,
    ffmpeg: Option<PathBuf>,
) -> Result<Preview, PreviewError> {
    start_with(dir, port, WatchBackend::Auto, ffmpeg).await
}

pub(crate) async fn start_with(
    dir: &Path,
    port: u16,
    backend: WatchBackend,
    ffmpeg: Option<PathBuf>,
) -> Result<Preview, PreviewError> {
    // Event paths are canonical (on macOS /tmp is /private/tmp), so compare against that form.
    let dir = std::fs::canonicalize(dir).unwrap_or_else(|_| dir.to_path_buf());
    let (reload, _) = broadcast::channel::<()>(16);
    let watching = watch(&dir, reload.clone(), backend)?;
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", port))
        .await
        .map_err(|source| PreviewError::Bind { port, source })?;
    let url = format!("http://{}/", listener.local_addr()?);

    let mix = MixHost::new(&dir, ffmpeg)?;
    let state = Arc::new(AppState { dir, reload, mix });
    let scenes = state.dir.join("scenes");
    let app = Router::new()
        .route("/", get(|| async { ui_file("index.html") }))
        .route(
            "/ui/{*path}",
            get(|UrlPath(p): UrlPath<String>| async move { ui_file(&p) }),
        )
        .route("/api/project", get(project_json))
        .route("/api/mix", get(mix_status))
        .route("/mix/{version}", get(mix_file))
        .route("/api/comments", get(comments_list).post(comments_add))
        .route("/api/comments/{id}/resolve", post(comments_resolve))
        .route("/api/comments/{id}/reopen", post(comments_reopen))
        .route("/events", get(events))
        .route("/scene/{id}/{*rest}", get(scene_file))
        .route_service("/__runtime.js", crate::stage::scene_server(&scenes))
        .route_service("/__kit.js", crate::stage::scene_server(&scenes))
        .route("/__shapes.js", get(shapes_js))
        .nest_service(
            "/takes",
            tower_http::services::ServeDir::new(state.dir.join("takes")),
        )
        .with_state(state);
    Ok(Preview {
        url,
        listener,
        app,
        _watcher: watching._watcher,
        watch_fallback: watching.fallback,
        poll_interval: POLL_INTERVAL,
    })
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
    mix: MixHost,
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

/// The project as the player sees it. Scene lengths are render's (`mix::scene_durations`), so
/// every frame render draws for a scene can be scrubbed to and commented on.
fn load_project(dir: &Path) -> Result<ProjectInfo, String> {
    let v = Video::load(dir).map_err(|e| e.to_string())?;
    let durations = crate::mix::scene_durations(dir, &v).map_err(|e| e.to_string())?;
    let scenes = v
        .scenes
        .iter()
        .zip(durations.ms)
        .map(|(s, duration_ms)| SceneInfo {
            id: s.id.clone(),
            duration_ms,
            cues: s.cues.clone(),
            take: !durations.missing_takes.contains(&s.id),
        })
        .collect();
    Ok(ProjectInfo::Ok {
        title: v.title.clone(),
        size: v.size,
        scenes,
    })
}

/// Loaded on every request so edits to `video.toml` and narration show up without a restart.
/// A project that does not load is reported in the body, not as an HTTP error.
async fn project_json(State(state): Shared) -> axum::Json<ProjectInfo> {
    let dir = state.dir.clone();
    let info = tokio::task::spawn_blocking(move || {
        load_project(&dir).unwrap_or_else(|error| ProjectInfo::Error { error })
    })
    .await
    .unwrap_or_else(|e| ProjectInfo::Error {
        error: e.to_string(),
    });
    axum::Json(info)
}

/// The mix of the project's music and effects, see `preview_mix`. Read on every call, so edits to
/// audio files (which are not watched) are noticed by the page's polling.
async fn mix_status(State(state): Shared) -> axum::Json<MixStatus> {
    let state = state.clone();
    let status = tokio::task::spawn_blocking(move || state.mix.status())
        .await
        .unwrap_or_else(|e| MixStatus::failed(e.to_string()));
    axum::Json(status)
}

/// The finished mix of `version`; 404 for any other.
async fn mix_file(State(state): Shared, UrlPath(version): UrlPath<u64>, req: Request) -> Response {
    match state.mix.ready_file(version) {
        Some(path) => tower_http::services::ServeFile::new(path)
            .oneshot(req)
            .await
            .into_response(),
        None => StatusCode::NOT_FOUND.into_response(),
    }
}

type ApiResult<T> = Result<axum::Json<T>, (StatusCode, axum::Json<serde_json::Value>)>;

fn comments_error(e: CommentsError) -> (StatusCode, axum::Json<serde_json::Value>) {
    let status = match &e {
        CommentsError::UnknownScene { .. } | CommentsError::UnknownComment { .. } => {
            StatusCode::NOT_FOUND
        }
        CommentsError::EmptyText => StatusCode::BAD_REQUEST,
        CommentsError::Malformed { .. } => StatusCode::UNPROCESSABLE_ENTITY,
        CommentsError::Read { .. } | CommentsError::Write { .. } => {
            StatusCode::INTERNAL_SERVER_ERROR
        }
    };
    (
        status,
        axum::Json(serde_json::json!({ "error": e.to_string() })),
    )
}

/// Runs blocking comment file work off the async threads and maps its error to HTTP.
async fn comments_blocking<T: Send + 'static>(
    f: impl FnOnce() -> Result<T, CommentsError> + Send + 'static,
) -> ApiResult<T> {
    match tokio::task::spawn_blocking(f).await {
        Ok(Ok(v)) => Ok(axum::Json(v)),
        Ok(Err(e)) => Err(comments_error(e)),
        Err(e) => Err((
            StatusCode::INTERNAL_SERVER_ERROR,
            axum::Json(serde_json::json!({ "error": e.to_string() })),
        )),
    }
}

async fn comments_list(State(state): Shared) -> ApiResult<comments::CommentsOutput> {
    let dir = state.dir.clone();
    comments_blocking(move || {
        Ok(comments::CommentsOutput {
            comments: comments::load(&dir)?,
        })
    })
    .await
}

#[derive(Deserialize)]
struct NewComment {
    scene: String,
    time_ms: u64,
    text: String,
}

async fn comments_add(
    State(state): Shared,
    axum::Json(body): axum::Json<NewComment>,
) -> ApiResult<comments::Comment> {
    let dir = state.dir.clone();
    comments_blocking(move || {
        // A project that does not load cannot validate the scene; report it as malformed input.
        let video = Video::load(&dir).map_err(|e| CommentsError::Malformed {
            path: dir.join("video.toml"),
            message: e.to_string(),
        })?;
        comments::add(&dir, &video, &body.scene, body.time_ms, &body.text)
    })
    .await
}

#[derive(Deserialize, Default)]
struct ResolveBody {
    note: Option<String>,
}

async fn comments_resolve(
    State(state): Shared,
    UrlPath(id): UrlPath<u32>,
    body: Option<axum::Json<ResolveBody>>,
) -> ApiResult<comments::Comment> {
    let dir = state.dir.clone();
    let note = body.and_then(|b| b.0.note).filter(|n| !n.trim().is_empty());
    comments_blocking(move || comments::resolve(&dir, id, note)).await
}

async fn comments_reopen(
    State(state): Shared,
    UrlPath(id): UrlPath<u32>,
) -> ApiResult<comments::Comment> {
    let dir = state.dir.clone();
    comments_blocking(move || comments::reopen(&dir, id)).await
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
/// `/__shapes.js` for the whole project: the built-ins plus `shapes/*.svg`.
async fn shapes_js(State(state): Shared) -> Response {
    match crate::shapes::shapes_module(Some(&state.dir)) {
        Ok(js) => ([(header::CONTENT_TYPE, "text/javascript")], js).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e).into_response(),
    }
}

async fn scene_file(
    State(state): Shared,
    UrlPath((id, rest)): UrlPath<(String, String)>,
    req: Request,
) -> Response {
    // `/scene/lib/...` is the project's shared `lib/`: a scene page at `/scene/<id>/` resolves
    // `../lib/x.ts` to it. Scene ids cannot be `lib` (see `project::load`), so nothing is shadowed.
    if id == "lib" {
        return crate::stage::lib_response(&state.dir, &rest, req).await;
    }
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

/// Poll interval of the fallback watcher.
const POLL_INTERVAL: Duration = Duration::from_millis(500);

/// A running watcher of either kind; it only has to stay alive.
struct Watching {
    _watcher: Box<dyn Watcher + Send>,
    /// Why the OS watcher was not used, when polling replaced it.
    fallback: Option<String>,
}

/// Which watcher `start_with` tries first.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum WatchBackend {
    Auto,
    /// Treats the OS watcher as failed, as it is in a sandbox that forbids it. Tests that do
    /// not watch for reloads also use it, to avoid registering with the OS watcher.
    ForceFallback,
}

/// The files the page is built from: everything under `scenes/`, `takes/`, `shapes/` and
/// `lib/`, and `video.toml`.
#[derive(Clone)]
struct WatchedSet {
    trees: [PathBuf; 4],
    video: PathBuf,
}

/// Every file of a `WatchedSet` with its modification time and length.
type Fingerprint = BTreeMap<PathBuf, (Option<SystemTime>, u64)>;

impl WatchedSet {
    fn new(dir: &Path) -> Self {
        Self {
            trees: ["scenes", "takes", "shapes", "lib"].map(|name| dir.join(name)),
            video: dir.join("video.toml"),
        }
    }

    fn contains(&self, path: &Path) -> bool {
        path == self.video || self.trees.iter().any(|tree| path.starts_with(tree))
    }

    /// Blocking. What is missing or cannot be read (including a symlink loop) is left out.
    fn fingerprint(&self) -> Fingerprint {
        self.trees
            .iter()
            .chain([&self.video])
            .flat_map(|root| WalkDir::new(root).follow_links(true))
            .filter_map(Result::ok)
            .filter(|entry| entry.file_type().is_file())
            .filter_map(|entry| {
                let meta = entry.metadata().ok()?;
                Some((entry.into_path(), (meta.modified().ok(), meta.len())))
            })
            .collect()
    }
}

/// Waits for a change, then for `COALESCE` with no further one, so a slow burst of writes is
/// one reload. `None` once the watcher is gone.
pub(crate) async fn next_burst(rx: &mut tokio::sync::mpsc::UnboundedReceiver<()>) -> Option<()> {
    rx.recv().await?;
    while let Ok(Some(())) = tokio::time::timeout(COALESCE, rx.recv()).await {}
    Some(())
}

/// Starts a watcher on the `WatchedSet` of `dir`; each burst of changes to it sends one message
/// on `reload`. The OS watcher is tried first; when it cannot start
/// (a sandbox without inotify or FSEvents) a polling watcher takes over. The returned watcher
/// must be kept alive.
fn watch(
    dir: &Path,
    reload: broadcast::Sender<()>,
    backend: WatchBackend,
) -> Result<Watching, PreviewError> {
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<()>();
    let set = WatchedSet::new(dir);
    let watched = set.clone();
    // One handler for both backends; each gets its own clone.
    let handler: Arc<dyn Fn(notify::Result<notify::Event>) + Send + Sync> = Arc::new(move |res| {
        let Ok(ev) = res else { return };
        if matches!(ev.kind, notify::EventKind::Access(_)) {
            return;
        }
        if ev.paths.iter().any(|p| watched.contains(p)) {
            // Shown by nextest only when a test fails: what made the watcher think of a reload.
            #[cfg(test)]
            #[expect(clippy::disallowed_macros, reason = "diagnostics for a failing test")]
            {
                eprintln!(
                    "watch event at {:?}: {:?} {:?}",
                    std::time::SystemTime::now(),
                    ev.kind,
                    ev.paths
                        .iter()
                        .map(|p| (p, p.metadata().map(|m| (m.len(), m.modified().ok())).ok()))
                        .collect::<Vec<_>>()
                );
            }
            let _ = tx.send(());
        }
    });
    // The directory itself (not recursively) catches `video.toml` being replaced by an editor.
    let targets: Vec<(PathBuf, RecursiveMode)> =
        std::iter::once((dir.to_path_buf(), RecursiveMode::NonRecursive))
            .chain(
                set.trees
                    .iter()
                    .map(|tree| (tree.clone(), RecursiveMode::Recursive)),
            )
            .collect();
    // All paths go in one batch: FSEvents restarts its stream on every change to the list, and
    // five restarts take seconds on a busy machine.
    let register = |w: &mut dyn Watcher| -> Result<(), PreviewError> {
        let ops = targets
            .iter()
            .filter(|(path, _)| path.exists())
            .map(|(path, mode)| match mode {
                RecursiveMode::Recursive => PathOp::watch_recursive(path),
                RecursiveMode::NonRecursive => PathOp::watch_non_recursive(path),
            })
            .collect();
        w.update_paths(ops).map_err(|e| PreviewError::Watch {
            path: e
                .origin
                .map_or_else(|| dir.to_path_buf(), PathOp::into_path),
            source: e.source,
        })
    };
    let os = || -> Result<Box<dyn Watcher + Send>, PreviewError> {
        if backend == WatchBackend::ForceFallback {
            return Err(PreviewError::Watch {
                path: dir.to_path_buf(),
                source: notify::Error::generic("OS watcher disabled"),
            });
        }
        let h = handler.clone();
        let mut w = notify::recommended_watcher(move |res| h(res)).map_err(|source| {
            PreviewError::Watch {
                path: dir.to_path_buf(),
                source,
            }
        })?;
        register(&mut w)?;
        Ok(Box::new(w))
    };
    let watching = match os() {
        Ok(w) => Watching {
            _watcher: w,
            fallback: None,
        },
        Err(os_err) => {
            let h = handler.clone();
            let mut w = notify::PollWatcher::new(
                move |res| h(res),
                notify::Config::default().with_poll_interval(POLL_INTERVAL),
            )
            .map_err(|source| PreviewError::Watch {
                path: dir.to_path_buf(),
                source,
            })?;
            register(&mut w)?;
            let why = match os_err {
                PreviewError::Watch { source, .. } => source.to_string(),
                other => other.to_string(),
            };
            Watching {
                _watcher: Box::new(w),
                fallback: Some(why),
            }
        }
    };
    // Taken after the watcher started, so a change is either in here or still to be reported.
    let mut seen = set.fingerprint();
    tokio::spawn(async move {
        while next_burst(&mut rx).await.is_some() {
            let set = set.clone();
            let Ok(now) = tokio::task::spawn_blocking(move || set.fingerprint()).await else {
                continue;
            };
            if now != seen {
                seen = now;
                let _ = reload.send(());
            }
        }
    });
    Ok(watching)
}
