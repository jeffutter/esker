//! Tests for the frame cache. The fingerprint and prune tests need no browser; the render tests
//! are skipped with a message when ESKER_BROWSER or ffmpeg is missing.

use crate::cache::{PRUNE_AFTER, prune};
use crate::render::{Options, Output, Summary, Timing, render};
use crate::stage::scene_fingerprint;
use crate::{doctor, runtime_tests};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, SystemTime};

fn fixtures(name: &str) -> PathBuf {
    runtime_tests::fixture(name)
}

fn copy_dir(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for e in std::fs::read_dir(from).unwrap() {
        let e = e.unwrap();
        let dest = to.join(e.file_name());
        if e.path().is_dir() {
            copy_dir(&e.path(), &dest);
        } else {
            std::fs::copy(e.path(), dest).unwrap();
        }
    }
}

/// A scratch copy of fixture `name`, to edit.
fn scratch(name: &str) -> tempfile::TempDir {
    let tmp = tempfile::tempdir().unwrap();
    copy_dir(&fixtures(name), tmp.path());
    tmp
}

const WORDS: &str = r#"{"text_hash":"t","voice_hash":"v","words":[{"word":"Hello","start_ms":100,"end_ms":300},{"word":"world","start_ms":500,"end_ms":900}]}"#;

/// The style fixture as a project that loads: its scene gets a narration and word timings.
fn style_project() -> tempfile::TempDir {
    let tmp = scratch("style-basic");
    std::fs::write(
        tmp.path().join("scenes/main/narration.xml"),
        "<speak>Hello <mark name=\"go\"/>world</speak>",
    )
    .unwrap();
    std::fs::create_dir_all(tmp.path().join("takes")).unwrap();
    std::fs::write(tmp.path().join("takes/main.words.json"), WORDS).unwrap();
    tmp
}

// ---- fingerprint: no browser ----

fn print(dir: &Path) -> [u8; 32] {
    scene_fingerprint(dir).unwrap()
}

type Edit = (&'static str, Box<dyn Fn(&Path)>);

/// Everything the scene server can serve is hashed: a change to any input changes the
/// fingerprint, and an unrelated rewrite of the same bytes does not.
#[test]
fn fingerprint_covers_everything_the_server_serves() {
    let tmp = style_project();
    let scene = tmp.path().join("scenes/main");
    let base = print(&scene);
    assert_eq!(base, print(&scene), "stable for unchanged inputs");

    let edits: Vec<Edit> = vec![
        (
            "scene index.html",
            Box::new(|p| {
                let f = p.join("scenes/main/index.html");
                let t = std::fs::read_to_string(&f).unwrap();
                std::fs::write(f, t + "<!-- x -->").unwrap();
            }),
        ),
        (
            "scene.ts",
            Box::new(|p| {
                let f = p.join("scenes/main/scene.ts");
                let t = std::fs::read_to_string(&f).unwrap();
                std::fs::write(f, t + "\n// x\n").unwrap();
            }),
        ),
        (
            "an extra scene asset",
            Box::new(|p| std::fs::write(p.join("scenes/main/a.bin"), [1, 2, 3]).unwrap()),
        ),
        (
            "a shared lib file",
            Box::new(|p| {
                std::fs::create_dir_all(p.join("lib")).unwrap();
                std::fs::write(p.join("lib/ui.ts"), "export const x = 1;").unwrap();
            }),
        ),
        (
            "a style token",
            Box::new(|p| {
                let f = p.join("styles/fx/tokens.css");
                let t = std::fs::read_to_string(&f).unwrap();
                std::fs::write(f, t.replace("20px", "21px")).unwrap();
            }),
        ),
        (
            "a style font file",
            Box::new(|p| {
                std::fs::create_dir_all(p.join("styles/fx/fonts")).unwrap();
                std::fs::write(p.join("styles/fx/fonts/a.woff2"), [9]).unwrap();
            }),
        ),
        (
            "the style name",
            Box::new(|p| {
                copy_dir(&p.join("styles/fx"), &p.join("styles/other"));
                let f = p.join("video.toml");
                let t = std::fs::read_to_string(&f).unwrap();
                std::fs::write(f, t.replace("\"fx\"", "\"other\"")).unwrap();
            }),
        ),
        (
            "a new project shape file",
            Box::new(|p| {
                std::fs::create_dir_all(p.join("shapes")).unwrap();
                std::fs::write(p.join("shapes/x.svg"), "<!-- params: --><g/>").unwrap();
            }),
        ),
        (
            "a project shape overriding a built-in",
            Box::new(|p| {
                std::fs::create_dir_all(p.join("shapes")).unwrap();
                std::fs::write(p.join("shapes/arrow.svg"), "<!-- params: --><g/>").unwrap();
            }),
        ),
        (
            "a take",
            Box::new(|p| {
                let f = p.join("takes/main.words.json");
                std::fs::write(f, WORDS.replace("500", "600")).unwrap();
            }),
        ),
    ];
    for (what, edit) in edits {
        let t = style_project();
        edit(t.path());
        assert_ne!(
            base,
            print(&t.path().join("scenes/main")),
            "changing {what} must change the fingerprint"
        );
    }
}

#[test]
fn fingerprint_of_a_standalone_scene_follows_its_files_and_ignores_the_path() {
    let a = scratch("render-basic");
    let b = scratch("render-basic");
    assert_eq!(
        print(&a.path().join("scene-a")),
        print(&b.path().join("scene-a")),
        "the same files in another directory"
    );
    assert_ne!(
        print(&a.path().join("scene-a")),
        print(&a.path().join("scene-b"))
    );
}

#[test]
fn prune_deletes_only_key_directories_unused_for_the_limit() {
    let root = tempfile::tempdir().unwrap();
    for name in ["old", "fresh"] {
        std::fs::create_dir(root.path().join(name)).unwrap();
        std::fs::write(root.path().join(name).join("0.png"), b"x").unwrap();
        std::fs::write(root.path().join(name).join(".used"), b"").unwrap();
    }
    let future = SystemTime::now() + PRUNE_AFTER + Duration::from_secs(3600);
    // Pretend the old one was last used long ago by moving "now" forward and re-touching fresh.
    let fresh = std::fs::File::options()
        .write(true)
        .open(root.path().join("fresh/.used"))
        .unwrap();
    fresh.set_modified(future).unwrap();
    prune(root.path(), future, PRUNE_AFTER);
    assert!(!root.path().join("old").exists());
    assert!(root.path().join("fresh/0.png").exists());
}

// ---- renders: need a browser ----

struct Env {
    browser: PathBuf,
    ffmpeg: PathBuf,
}

fn env() -> Option<Env> {
    match (
        runtime_tests::browser_path(),
        doctor::find_on_path("ffmpeg", &runtime_tests::process_env()),
    ) {
        (Some(browser), Some(ffmpeg)) => Some(Env { browser, ffmpeg }),
        _ => {
            eprintln!("ESKER_BROWSER or ffmpeg missing: skipping cache browser test");
            None
        }
    }
}

struct Run {
    summary: Summary,
    hashes: Vec<String>,
}

async fn run_with(
    env: &Env,
    timing: &Path,
    cache: Option<&Path>,
    workers: usize,
    seed: Option<u64>,
) -> Run {
    let out = tempfile::tempdir().unwrap();
    let opts = Options {
        browser: env.browser.clone(),
        ffmpeg: env.ffmpeg.clone(),
        workers,
        output: Output::Frames(out.path().into()),
        shuffle_seed: seed,
        chunk_frames: 4,
        captions: None,
        profile: false,
        cache: cache.map(Path::to_path_buf),
    };
    let t = Timing::resolve(timing).unwrap();
    let total = t.total_frames();
    let summary = render(t, &opts, &belay_core::NoProgress).await.unwrap();
    let hashes = (0..total)
        .map(|i| {
            let png = std::fs::read(out.path().join(format!("{i:06}.png"))).unwrap();
            format!("{:x}", Sha256::digest(png))
        })
        .collect();
    Run { summary, hashes }
}

async fn run(env: &Env, timing: &Path, cache: Option<&Path>) -> Run {
    run_with(env, timing, cache, 2, None).await
}

fn stats(r: &Run) -> (usize, usize) {
    let c = r.summary.cache.expect("cache was on");
    (c.hits, c.misses)
}

fn append(path: &Path, text: &str) {
    let t = std::fs::read_to_string(path).unwrap();
    std::fs::write(path, t + text).unwrap();
}

#[tokio::test]
async fn cached_cold_and_warm_renders_match_a_fresh_one_frame_for_frame() {
    let Some(env) = env() else { return };
    let fx = scratch("render-basic");
    let timing = fx.path().join("small.toml");
    let cache = tempfile::tempdir().unwrap();

    let fresh = run(&env, &timing, None).await;
    assert!(fresh.summary.cache.is_none());
    let cold = run(&env, &timing, Some(cache.path())).await;
    assert_eq!(stats(&cold), (0, 30));
    let warm = run(&env, &timing, Some(cache.path())).await;
    assert_eq!(stats(&warm), (30, 0), "an unchanged project is all hits");
    assert_eq!(fresh.hashes, cold.hashes);
    assert_eq!(fresh.hashes, warm.hashes);
}

#[tokio::test]
async fn warm_mp4_has_the_same_video_stream_as_a_fresh_mp4() {
    let Some(env) = env() else { return };
    let fx = scratch("render-basic");
    let timing = fx.path().join("small.toml");
    let cache = tempfile::tempdir().unwrap();
    let out = tempfile::tempdir().unwrap();
    let mp4 = |name: &str, cache: Option<&Path>| {
        let opts = Options {
            browser: env.browser.clone(),
            ffmpeg: env.ffmpeg.clone(),
            workers: 2,
            output: Output::Mp4(out.path().join(name)),
            shuffle_seed: None,
            chunk_frames: 4,
            captions: None,
            profile: false,
            cache: cache.map(Path::to_path_buf),
        };
        let t = Timing::resolve(&timing).unwrap();
        async move { render(t, &opts, &belay_core::NoProgress).await.unwrap() }
    };
    mp4("fresh.mp4", None).await;
    mp4("cold.mp4", Some(cache.path())).await;
    let warm = mp4("warm.mp4", Some(cache.path())).await;
    assert_eq!(warm.cache.unwrap().misses, 0);
    let hash = |name: &str| {
        let o = Command::new(&env.ffmpeg)
            .args(["-v", "error", "-i"])
            .arg(out.path().join(name))
            .args(["-map", "0:v", "-f", "hash", "-hash", "sha256", "-"])
            .output()
            .unwrap();
        String::from_utf8(o.stdout).unwrap()
    };
    assert_eq!(hash("fresh.mp4"), hash("warm.mp4"));
    assert_eq!(hash("fresh.mp4"), hash("cold.mp4"));
}

#[tokio::test]
async fn editing_one_scene_file_misses_only_that_scene() {
    let Some(env) = env() else { return };
    let fx = scratch("render-basic");
    let timing = fx.path().join("small.toml");
    let cache = tempfile::tempdir().unwrap();
    let before = run(&env, &timing, Some(cache.path())).await;
    append(&fx.path().join("scene-b/index.html"), "<!-- edit -->");
    let after = run(&env, &timing, Some(cache.path())).await;
    assert_eq!(stats(&after), (15, 15), "scene-a hits, scene-b misses");
    assert_eq!(before.hashes[..15], after.hashes[..15]);
}

#[tokio::test]
async fn fps_and_size_are_part_of_the_key() {
    let Some(env) = env() else { return };
    let fx = scratch("render-basic");
    let timing = fx.path().join("small.toml");
    let cache = tempfile::tempdir().unwrap();
    run(&env, &timing, Some(cache.path())).await;
    let text = std::fs::read_to_string(&timing).unwrap();
    std::fs::write(&timing, text.replace("fps = 10", "fps = 20")).unwrap();
    let r = run(&env, &timing, Some(cache.path())).await;
    assert_eq!(r.summary.cache.unwrap().hits, 0, "fps change");
    std::fs::write(&timing, text.replace("[320, 180]", "[324, 180]")).unwrap();
    let r = run(&env, &timing, Some(cache.path())).await;
    assert_eq!(r.summary.cache.unwrap().hits, 0, "size change");
}

#[tokio::test]
async fn a_style_token_edit_invalidates_a_project_scene() {
    let Some(env) = env() else { return };
    let fx = style_project();
    let cache = tempfile::tempdir().unwrap();
    let first = run(&env, fx.path(), Some(cache.path())).await;
    assert_eq!(first.summary.cache.unwrap().hits, 0);
    let again = run(&env, fx.path(), Some(cache.path())).await;
    assert_eq!(again.summary.cache.unwrap().misses, 0);
    let tokens = fx.path().join("styles/fx/tokens.css");
    let t = std::fs::read_to_string(&tokens).unwrap();
    std::fs::write(&tokens, t.replace("rgb(255, 0, 0)", "rgb(0, 255, 0)")).unwrap();
    let edited = run(&env, fx.path(), Some(cache.path())).await;
    assert_eq!(edited.summary.cache.unwrap().hits, 0);
    // Also guards against stale pixels: the edited render equals a fresh one.
    let fresh = run(&env, fx.path(), None).await;
    assert_eq!(edited.hashes, fresh.hashes);
}

#[tokio::test]
async fn a_transition_depends_on_both_scenes_but_plain_frames_only_on_their_own() {
    let Some(env) = env() else { return };
    let fx = scratch("render-transition");
    let timing = fx.path().join("wipe.toml");
    let cache = tempfile::tempdir().unwrap();
    let first = run(&env, &timing, Some(cache.path())).await;
    assert_eq!(stats(&first), (0, 30));

    // Outgoing scene: its own 10 plain frames and scene-b's 10 transition frames miss; scene-b's
    // 10 plain frames hit.
    append(&fx.path().join("scene-a/index.html"), "<!-- a -->");
    let r = run(&env, &timing, Some(cache.path())).await;
    assert_eq!(stats(&r), (10, 20));
    let fresh = run(&env, &timing, None).await;
    assert_eq!(r.hashes, fresh.hashes);

    // Incoming scene: all 20 of its frames miss.
    append(&fx.path().join("scene-b/index.html"), "<!-- b -->");
    let r = run(&env, &timing, Some(cache.path())).await;
    assert_eq!(stats(&r), (10, 20));
}

#[tokio::test]
async fn a_truncated_cached_frame_is_a_miss_and_is_rewritten() {
    let Some(env) = env() else { return };
    let fx = scratch("render-basic");
    let timing = fx.path().join("small.toml");
    let cache = tempfile::tempdir().unwrap();
    let first = run(&env, &timing, Some(cache.path())).await;
    let victim = std::fs::read_dir(cache.path())
        .unwrap()
        .flatten()
        .flat_map(|d| std::fs::read_dir(d.path()).unwrap().flatten())
        .find(|f| f.path().extension().is_some_and(|e| e == "png"))
        .unwrap()
        .path();
    let bytes = std::fs::read(&victim).unwrap();
    std::fs::write(&victim, &bytes[..bytes.len() / 2]).unwrap();
    let r = run(&env, &timing, Some(cache.path())).await;
    assert_eq!(stats(&r), (29, 1));
    assert_eq!(r.hashes, first.hashes);
    assert_eq!(std::fs::read(&victim).unwrap(), bytes, "rewritten");
}

#[tokio::test]
async fn a_warm_cache_gives_the_same_frames_for_any_worker_count_and_order() {
    let Some(env) = env() else { return };
    let fx = scratch("render-transition");
    let timing = fx.path().join("wipe.toml");
    let cache = tempfile::tempdir().unwrap();
    let reference = run(&env, &timing, None).await;
    run(&env, &timing, Some(cache.path())).await;
    for (workers, seed) in [(1, None), (4, None), (4, Some(1)), (3, Some(2))] {
        let r = run_with(&env, &timing, Some(cache.path()), workers, seed).await;
        assert_eq!(r.summary.cache.unwrap().misses, 0);
        assert_eq!(
            r.hashes, reference.hashes,
            "{workers} workers, seed {seed:?}"
        );
    }
}

#[tokio::test]
async fn shortening_a_scene_keeps_the_earlier_frames_cached() {
    let Some(env) = env() else { return };
    let fx = scratch("render-basic");
    let timing = fx.path().join("small.toml");
    let cache = tempfile::tempdir().unwrap();
    run(&env, &timing, Some(cache.path())).await;
    let text = std::fs::read_to_string(&timing).unwrap();
    // scene-b goes from 15 to 10 frames; scene-a is untouched, and scene-b's first 10 frames are
    // the same pure function of (page, time).
    let at = text.rfind("duration_ms = 1500").unwrap();
    let mut shorter = text.clone();
    shorter.replace_range(at..at + "duration_ms = 1500".len(), "duration_ms = 1000");
    std::fs::write(&timing, shorter).unwrap();
    let r = run(&env, &timing, Some(cache.path())).await;
    assert_eq!(stats(&r), (25, 0));
}

#[test]
fn editing_or_deleting_a_project_shape_changes_the_fingerprint() {
    let fx = scratch("shape-project");
    let a = fx.path().join("scenes/a");
    let b = fx.path().join("scenes/b");
    let (fa, fb) = (print(&a), print(&b));
    let file = fx.path().join("shapes/mine.svg");
    let src = std::fs::read_to_string(&file).unwrap();
    std::fs::write(&file, src.replace("#cc2222", "#2222cc")).unwrap();
    assert_ne!(fa, print(&a));
    assert_ne!(fb, print(&b));
    std::fs::remove_file(&file).unwrap();
    assert_ne!(fa, print(&a), "deleting a shape file");
}

/// Editing a project shape once changes every use of it in every scene, and the frame cache
/// does not serve the old frames.
#[tokio::test]
async fn editing_a_project_shape_changes_every_scene_that_uses_it_despite_the_cache() {
    let Some(env) = env() else { return };
    let fx = scratch("shape-project");
    let cache = tempfile::tempdir().unwrap();
    let before = run(&env, fx.path(), Some(cache.path())).await;
    let warm = run(&env, fx.path(), Some(cache.path())).await;
    assert_eq!(warm.summary.cache.unwrap().misses, 0);
    let file = fx.path().join("shapes/mine.svg");
    let src = std::fs::read_to_string(&file).unwrap();
    std::fs::write(&file, src.replace("#cc2222", "#2222cc")).unwrap();
    let after = run(&env, fx.path(), Some(cache.path())).await;
    assert_eq!(after.summary.cache.unwrap().hits, 0, "no stale frames");
    // Two scenes, equal length: the first half of the frames is scene a, the second scene b.
    let half = before.hashes.len() / 2;
    assert!(half > 0);
    for range in [0..half, half..before.hashes.len()] {
        assert_ne!(
            before.hashes[range.clone()],
            after.hashes[range],
            "every scene using the shape re-renders"
        );
    }
}
