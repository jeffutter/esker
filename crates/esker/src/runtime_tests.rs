//! Browser tests for the in-page runtime. Each fixture under tests/fixtures is a
//! scene with a TypeScript `scene.ts`, served through the same path the CLI uses.
//! They live in the crate (not tests/) because the crate is a binary.
//!
//! For every fixture, frames at 0, 500, 1000 and 1500 ms are captured in order in
//! one browser, then again in a shuffled order with repeats in a fresh browser.
//! The hashes must match, and the animated times must differ from one another.
//! Skipped with a message when ESKER_BROWSER is unset.

use crate::stage::Stage;
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};

pub(crate) const SIZE: (u32, u32) = (900, 300);
/// fps 2 makes frame i land on i * 500 ms.
const FPS: u32 = 2;
const IN_ORDER: [u32; 4] = [0, 1, 2, 3];
const SHUFFLED: [u32; 8] = [3, 0, 2, 2, 1, 3, 0, 1];

pub(crate) fn browser() -> Option<PathBuf> {
    let p = std::env::var_os("ESKER_BROWSER").map(PathBuf::from);
    if p.is_none() {
        eprintln!("ESKER_BROWSER not set: skipping runtime browser test");
    }
    p
}

/// A `Progress` that keeps every report, for tests of what a command reports.
#[derive(Default)]
pub(crate) struct Recorder(std::sync::Mutex<Vec<(u64, Option<u64>)>>);

impl belay_core::Progress for Recorder {
    fn report(&self, done: u64, total: Option<u64>, _message: &str) {
        self.0.lock().unwrap().push((done, total));
    }
}

impl Recorder {
    pub(crate) fn assert_silent(&self) {
        let got = self.0.lock().unwrap();
        assert!(got.is_empty(), "{got:?}");
    }

    /// Panics unless the counts never decrease and the last report is `total` of `total`.
    pub(crate) fn assert_completed(&self, total: u64) {
        let got = self.0.lock().unwrap();
        assert!(got.windows(2).all(|w| w[0].0 <= w[1].0), "{got:?}");
        assert_eq!(got.last(), Some(&(total, Some(total))), "{got:?}");
    }
}

/// The process environment as belay's `Env`, for tests that look for real tools.
pub(crate) fn process_env() -> belay_core::Env {
    belay_cli::env_from_process()
}

/// The browser a real run would use: `ESKER_BROWSER`, else the installed one.
pub(crate) fn browser_path() -> Option<PathBuf> {
    let env = process_env();
    let cache = belay_core::cache_dir(&crate::TOOL, &env).ok();
    crate::doctor::browser_path(
        env.get_os("ESKER_BROWSER").map(PathBuf::from),
        cache.as_deref(),
    )
}

pub(crate) fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name)
}

async fn hash(stage: &Stage, i: u32) -> String {
    format!("{:x}", Sha256::digest(stage.frame(i, FPS).await.unwrap()))
}

/// Returns the in-order hashes after checking order independence and reruns.
pub(crate) async fn check_seek_is_order_independent(
    dir: &Path,
    min_distinct: usize,
) -> Vec<String> {
    let Some(path) = browser() else {
        return Vec::new();
    };
    let a = Stage::launch(&path, dir, SIZE).await.unwrap();
    let mut first = Vec::new();
    for i in IN_ORDER {
        first.push(hash(&a, i).await);
    }
    a.close().await.unwrap();

    let b = Stage::launch(&path, dir, SIZE).await.unwrap();
    for i in SHUFFLED {
        assert_eq!(hash(&b, i).await, first[i as usize], "frame {i} in {dir:?}");
    }
    b.close().await.unwrap();

    let distinct: std::collections::HashSet<_> = first.iter().collect();
    assert!(
        distinct.len() >= min_distinct,
        "{dir:?}: only {} distinct frames of {}",
        distinct.len(),
        first.len()
    );
    first
}

macro_rules! row {
    ($test:ident, $dir:literal, $distinct:expr) => {
        #[tokio::test]
        async fn $test() {
            check_seek_is_order_independent(&fixture($dir), $distinct).await;
        }
    };
}

// Browser features that must follow a seek. The infinite animation repeats every 800 ms,
// so 0 and 1600 would match but 0, 500, 1000, 1500 are all different phases.
row!(typed_scene_with_every_surface, "runtime-ts", 4);
row!(css_animation, "rt-css-animation", 4);
row!(css_animation_infinite, "rt-css-animation-infinite", 4);
row!(css_transition_started_in_mount, "rt-css-transition", 4);
row!(web_animation, "rt-waapi", 4);
row!(shadow_dom_css_animation, "rt-shadow-dom", 4);
row!(smil_set_current_time, "rt-smil", 4);
row!(canvas_drawn_from_seek, "rt-canvas", 4);
row!(rich_canvas_drawn_from_seek, "canvas-rich", 4);
row!(rich_webgl_drawn_from_seek, "webgl-rich", 4);
// Negative control: the animation has a scroll timeline, so the runtime must skip it
// without throwing, and the scene's own seek moves the scroll position instead.
row!(
    scroll_driven_skipped_then_scrolled_by_seek,
    "rt-scroll-driven",
    3
);

#[tokio::test]
async fn video_seeked_in_async_hook() {
    if browser().is_none() {
        return;
    }
    // The webm is generated here so no binary is committed.
    let tmp = tempfile::tempdir().unwrap();
    for f in ["index.html", "scene.ts"] {
        std::fs::copy(fixture("rt-video").join(f), tmp.path().join(f)).unwrap();
    }
    let made = std::process::Command::new("ffmpeg")
        .args(["-v", "error", "-y", "-f", "lavfi", "-i"])
        .arg("testsrc=size=320x240:rate=10:duration=2")
        .args(["-c:v", "libvpx-vp9", "-g", "20"])
        .arg(tmp.path().join("a.webm"))
        .status();
    if !made.is_ok_and(|s| s.success()) {
        eprintln!("ffmpeg unavailable: skipping video fixture");
        return;
    }
    check_seek_is_order_independent(tmp.path(), 3).await;
}

#[tokio::test]
async fn a_scene_that_fails_to_load_reports_why() {
    let Some(path) = browser() else { return };
    let tmp = tempfile::tempdir().unwrap();
    std::fs::copy(
        fixture("rt-css-animation").join("index.html"),
        tmp.path().join("index.html"),
    )
    .unwrap();
    std::fs::write(tmp.path().join("scene.ts"), "const x: = 1;\n").unwrap();
    let err = Stage::launch(&path, tmp.path(), SIZE).await.err().unwrap();
    assert!(
        matches!(err, crate::stage::StageError::Scene(_)),
        "unexpected error: {err}"
    );
}

/// Frame at 100 ms after seeking far past the end (2000 ms) must equal the frame
/// from a fresh stage. Short transitions and no-fill animations finish by 2000 ms
/// and leave the live animation list, so only retained animations get reset.
async fn check_seek_back_after_finish(name: &str) {
    let Some(path) = browser() else { return };
    let dir = fixture(name);
    let fresh = Stage::launch(&path, &dir, SIZE).await.unwrap();
    let want = format!("{:x}", Sha256::digest(fresh.frame(1, 10).await.unwrap()));
    fresh.close().await.unwrap();

    let s = Stage::launch(&path, &dir, SIZE).await.unwrap();
    s.frame(20, 10).await.unwrap();
    let got = format!("{:x}", Sha256::digest(s.frame(1, 10).await.unwrap()));
    s.close().await.unwrap();
    assert_eq!(got, want, "100 ms frame after seeking to 2000 ms in {name}");
}

#[tokio::test]
async fn short_css_transition_resets_after_finishing() {
    check_seek_back_after_finish("rt-css-transition-short").await;
}

#[tokio::test]
async fn short_no_fill_css_animation_resets_after_finishing() {
    check_seek_back_after_finish("rt-css-animation-nofill").await;
}

/// A project whose scenes `b` and `c` are the same page, one naming its start by cue and the
/// other by the number the cue resolves to, and `d` naming a cue that does not exist. In every
/// scene the word "world" (cue `go`) starts at 500 ms.
fn cue_project(root: &Path) {
    let page = std::fs::read_to_string(fixture("rt-waapi").join("index.html")).unwrap();
    std::fs::write(
        root.join("video.toml"),
        "schema = 1\ntitle = \"Cues\"\nsize = [900, 300]\nfps = 10\n\n[[scene]]\nid = \"b\"\n\n[[scene]]\nid = \"c\"\n\n[[scene]]\nid = \"d\"\n",
    )
    .unwrap();
    for (id, at) in [("b", "\"go+0.2s\""), ("c", "700"), ("d", "\"nope\"")] {
        let scene = root.join("scenes").join(id);
        std::fs::create_dir_all(&scene).unwrap();
        std::fs::write(scene.join("index.html"), &page).unwrap();
        std::fs::write(
            scene.join("narration.xml"),
            "<speak>Hello <mark name=\"go\"/>world</speak>",
        )
        .unwrap();
        std::fs::write(
            scene.join("scene.ts"),
            format!(
                "export default {{ mount(root: ShadowRoot, scene: any) {{
  root.innerHTML = `<div id=\"b\" style=\"width:80px;height:80px;background:#c00\"></div>`;
  scene.animate(root.getElementById(\"b\"), [{{ transform: \"none\" }}, {{ transform: \"translateX(600px)\" }}], {{ at: {at}, duration: 1000 }});
}} }};\n"
            ),
        )
        .unwrap();
        std::fs::create_dir_all(root.join("takes")).unwrap();
        std::fs::write(
            root.join("takes").join(format!("{id}.words.json")),
            r#"{"text_hash":"t","voice_hash":"v","words":[{"word":"Hello","start_ms":100,"end_ms":300},{"word":"world","start_ms":500,"end_ms":900}]}"#,
        )
        .unwrap();
    }
}

#[tokio::test]
async fn a_cue_name_in_scene_code_starts_the_animation_at_the_word() {
    let Some(path) = browser() else { return };
    let tmp = tempfile::tempdir().unwrap();
    cue_project(tmp.path());
    let by_cue = Stage::launch(&path, &tmp.path().join("scenes/b"), SIZE)
        .await
        .unwrap();
    let by_number = Stage::launch(&path, &tmp.path().join("scenes/c"), SIZE)
        .await
        .unwrap();
    // fps 10: frame i is i * 100 ms. "go" is 500 ms and the offset 200 ms, so the move starts
    // at 700 ms: frames up to 7 show the start pose, later ones differ.
    let mut cue_hashes = Vec::new();
    for i in [0, 6, 7, 12, 17] {
        let a = format!("{:x}", Sha256::digest(by_cue.frame(i, 10).await.unwrap()));
        let b = format!(
            "{:x}",
            Sha256::digest(by_number.frame(i, 10).await.unwrap())
        );
        assert_eq!(a, b, "frame {i}: cue and its number must agree");
        cue_hashes.push(a);
    }
    assert_eq!(
        cue_hashes[0], cue_hashes[1],
        "still at the start before the cue"
    );
    assert_eq!(cue_hashes[0], cue_hashes[2], "700 ms is where it starts");
    assert_ne!(cue_hashes[0], cue_hashes[3], "moving after the cue");
    assert_ne!(cue_hashes[3], cue_hashes[4]);
    by_cue.close().await.unwrap();
    by_number.close().await.unwrap();
}

#[tokio::test]
async fn an_unknown_cue_in_scene_code_names_the_known_ones() {
    let Some(path) = browser() else { return };
    let tmp = tempfile::tempdir().unwrap();
    cue_project(tmp.path());
    let err = Stage::launch(&path, &tmp.path().join("scenes/d"), SIZE)
        .await
        .err()
        .unwrap()
        .to_string();
    assert!(err.contains("unknown cue \"nope\" (known: go)"), "{err}");
}

/// A project whose scene imports `../lib/<file>`; lib/ui.ts exists, lib/nope.ts does not.
fn lib_project(root: &Path, import: &str) {
    let page = std::fs::read_to_string(fixture("rt-waapi").join("index.html")).unwrap();
    std::fs::write(
        root.join("video.toml"),
        "schema = 1\ntitle = \"Lib\"\nsize = [900, 300]\nfps = 10\n\n[[scene]]\nid = \"a\"\n",
    )
    .unwrap();
    let scene = root.join("scenes/a");
    std::fs::create_dir_all(&scene).unwrap();
    std::fs::create_dir_all(root.join("lib")).unwrap();
    std::fs::write(
        root.join("lib/ui.ts"),
        "export const label: string = \"hi\";\n",
    )
    .unwrap();
    std::fs::write(scene.join("index.html"), page).unwrap();
    std::fs::write(
        scene.join("scene.ts"),
        format!(
            "import {{ label }} from \"{import}\";\nexport default {{ mount(root: ShadowRoot) {{ root.innerHTML = `<p>${{label}}</p>`; }} }};\n"
        ),
    )
    .unwrap();
}

#[tokio::test]
async fn a_scene_can_import_shared_code_from_the_project_lib() {
    let Some(path) = browser() else { return };
    let tmp = tempfile::tempdir().unwrap();
    lib_project(tmp.path(), "../lib/ui.ts");
    let stage = Stage::launch(&path, &tmp.path().join("scenes/a"), SIZE)
        .await
        .unwrap();
    stage.close().await.unwrap();
}

#[tokio::test]
async fn a_failed_scene_import_names_the_specifier() {
    let Some(path) = browser() else { return };
    let tmp = tempfile::tempdir().unwrap();
    lib_project(tmp.path(), "../lib/nope.ts");
    let err = Stage::launch(&path, &tmp.path().join("scenes/a"), SIZE)
        .await
        .err()
        .unwrap()
        .to_string();
    assert!(err.contains("../lib/nope.ts"), "{err}");
}
