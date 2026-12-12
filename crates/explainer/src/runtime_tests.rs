//! Browser tests for the in-page runtime. Each fixture under tests/fixtures is a
//! scene with a TypeScript `scene.ts`, served through the same path the CLI uses.
//! They live in the crate (not tests/) because the crate is a binary.
//!
//! For every fixture, frames at 0, 500, 1000 and 1500 ms are captured in order in
//! one browser, then again in a shuffled order with repeats in a fresh browser.
//! The hashes must match, and the animated times must differ from one another.
//! Skipped with a message when EXPLAINER_BROWSER is unset.

use crate::stage::Stage;
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};

pub(crate) const SIZE: (u32, u32) = (900, 300);
/// fps 2 makes frame i land on i * 500 ms.
const FPS: u32 = 2;
const IN_ORDER: [u32; 4] = [0, 1, 2, 3];
const SHUFFLED: [u32; 8] = [3, 0, 2, 2, 1, 3, 0, 1];

pub(crate) fn browser() -> Option<PathBuf> {
    let p = std::env::var_os("EXPLAINER_BROWSER").map(PathBuf::from);
    if p.is_none() {
        eprintln!("EXPLAINER_BROWSER not set: skipping runtime browser test");
    }
    p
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

// The "ok" rows of probes/mac/deny.mjs. The infinite animation repeats every 800 ms,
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
