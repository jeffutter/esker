//! Tests for `render`. The first group needs no browser. The second renders the
//! committed fixtures under tests/fixtures/render-basic and is skipped with a
//! message when ESKER_BROWSER or ffmpeg is missing.

use crate::doctor;
use crate::render::{
    Chunk, DEFAULT_CHUNK_FRAMES, Options, Output, Reorder, Timing, check_output_size, chunks,
    render, shuffle,
};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use std::process::Command;

fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/render-basic")
}

/// A temp dir holding `index.html` scene directories a, b, ... for parse tests.
fn scene_dirs(names: &[&str]) -> tempfile::TempDir {
    let tmp = tempfile::tempdir().unwrap();
    for n in names {
        std::fs::create_dir(tmp.path().join(n)).unwrap();
        std::fs::write(tmp.path().join(n).join("index.html"), "<html>").unwrap();
    }
    tmp
}

fn parse(text: &str, base: &Path) -> Result<Timing, String> {
    Timing::parse(text, base)
}

const HEAD: &str = "schema = 1\nsize = [640, 360]\nfps = 30\n";

#[tokio::test]
async fn mp4_rejects_odd_size_before_launching_a_browser() {
    let dirs = scene_dirs(&["a"]);
    let text =
        "schema = 1\nsize = [321, 181]\nfps = 30\n\n[[scene]]\ndir = \"a\"\nduration_ms = 1000\n";
    let t = parse(text, dirs.path()).unwrap();
    let opts = Options {
        browser: PathBuf::from("/nonexistent/browser"),
        ffmpeg: PathBuf::from("/nonexistent/ffmpeg"),
        workers: 1,
        output: Output::Mp4(PathBuf::from("/nonexistent/o.mp4")),
        shuffle_seed: None,
        chunk_frames: DEFAULT_CHUNK_FRAMES,
        captions: None,
        profile: false,
        cache: None,
    };
    let err = render(t, &opts, &belay_core::NoProgress).await.unwrap_err();
    assert!(err.message.contains("must both be even"), "{}", err.message);
    assert!(err.message.contains("[321, 181]"), "{}", err.message);
}

#[test]
fn odd_size_is_accepted_for_frames_output_and_even_for_mp4() {
    let dirs = scene_dirs(&["a"]);
    let scene = "\n[[scene]]\ndir = \"a\"\nduration_ms = 1000\n";
    let odd = parse(
        &format!("schema = 1\nsize = [321, 181]\nfps = 30\n{scene}"),
        dirs.path(),
    )
    .unwrap();
    assert!(check_output_size(&odd, &Output::Frames(PathBuf::from("out"))).is_ok());
    assert!(check_output_size(&odd, &Output::Mp4(PathBuf::from("o.mp4"))).is_err());
    let even = parse(&format!("{HEAD}{scene}"), dirs.path()).unwrap();
    assert!(check_output_size(&even, &Output::Mp4(PathBuf::from("o.mp4"))).is_ok());
}

#[test]
fn timing_frame_counts_round_and_scenes_concatenate() {
    let tmp = scene_dirs(&["a", "b"]);
    let t = parse(
        &format!(
            "{HEAD}[[scene]]\ndir = \"a\"\nduration_ms = 1000\n[[scene]]\ndir = \"b\"\nduration_ms = 50\n"
        ),
        tmp.path(),
    )
    .unwrap();
    assert_eq!(t.size, (640, 360));
    // 50 ms at 30 fps is 1.5 frames, which rounds up to 2.
    assert_eq!(
        t.scenes.iter().map(|s| s.frames).collect::<Vec<_>>(),
        [30, 2]
    );
    assert_eq!(t.total_frames(), 32);
    let plan = t.plan_frames();
    assert_eq!(plan.len(), 32);
    assert_eq!(plan[0], (0, 0));
    assert_eq!(plan[29], (0, 29));
    assert_eq!(plan[30], (1, 0));
    assert_eq!(plan[31], (1, 1));
}

#[test]
fn timing_validation_rejects_bad_files() {
    let tmp = scene_dirs(&["a"]);
    let scene = "[[scene]]\ndir = \"a\"\nduration_ms = 1000\n";
    let cases: [(&str, String); 9] = [
        (
            "schema",
            format!("schema = 2\nsize = [1, 1]\nfps = 30\n{scene}"),
        ),
        (
            "fps",
            format!("schema = 1\nsize = [1, 1]\nfps = 0\n{scene}"),
        ),
        (
            "fps",
            format!("schema = 1\nsize = [1, 1]\nfps = 241\n{scene}"),
        ),
        (
            "size",
            format!("schema = 1\nsize = [0, 360]\nfps = 30\n{scene}"),
        ),
        (
            "size",
            format!("schema = 1\nsize = [9000, 360]\nfps = 30\n{scene}"),
        ),
        ("scene", HEAD.to_string()),
        (
            "0 frames",
            format!("{HEAD}[[scene]]\ndir = \"a\"\nduration_ms = 0\n"),
        ),
        (
            "no index.html",
            format!("{HEAD}[[scene]]\ndir = \"missing\"\nduration_ms = 1000\n"),
        ),
        ("unknown field", format!("{HEAD}colour = 1\n{scene}")),
    ];
    for (needle, text) in cases {
        let err = parse(&text, tmp.path()).unwrap_err();
        assert!(err.contains(needle), "expected {needle:?} in {err:?}");
    }
}

#[test]
fn chunks_cover_every_frame_once_and_never_cross_scenes() {
    let tmp = scene_dirs(&["a", "b"]);
    let t = parse(
        &format!(
            "{HEAD}[[scene]]\ndir = \"a\"\nduration_ms = 2000\n[[scene]]\ndir = \"b\"\nduration_ms = 1000\n"
        ),
        tmp.path(),
    )
    .unwrap();
    let cs = chunks(&t, 25);
    assert_eq!(
        cs,
        [
            Chunk {
                start: 0,
                scene: 0,
                local: 0,
                len: 25
            },
            Chunk {
                start: 25,
                scene: 0,
                local: 25,
                len: 25
            },
            Chunk {
                start: 50,
                scene: 0,
                local: 50,
                len: 10
            },
            Chunk {
                start: 60,
                scene: 1,
                local: 0,
                len: 25
            },
            Chunk {
                start: 85,
                scene: 1,
                local: 25,
                len: 5
            },
        ]
    );
    let mut covered: Vec<usize> = cs
        .iter()
        .flat_map(|c| c.start..c.start + c.len as usize)
        .collect();
    covered.sort();
    assert_eq!(covered, (0..t.total_frames()).collect::<Vec<_>>());
    assert_eq!(chunks(&t, DEFAULT_CHUNK_FRAMES).len(), 2 + 1);
}

#[test]
fn reorder_releases_frames_in_index_order() {
    let mut r = Reorder::new();
    assert!(r.push(2, vec![2]).is_empty());
    assert!(r.push(1, vec![1]).is_empty());
    let first = r.push(0, vec![0]);
    assert_eq!(first, [(0, vec![0]), (1, vec![1]), (2, vec![2])]);
    assert!(r.push(4, vec![4]).is_empty());
    assert_eq!(r.push(3, vec![3]), [(3, vec![3]), (4, vec![4])]);
    assert_eq!(r.next, 5);
}

#[test]
fn shuffle_is_a_seeded_permutation() {
    let base: Vec<u32> = (0..50).collect();
    let mut a = base.clone();
    let mut b = base.clone();
    let mut c = base.clone();
    shuffle(&mut a, 7);
    shuffle(&mut b, 7);
    shuffle(&mut c, 8);
    assert_eq!(a, b);
    assert_ne!(a, c);
    assert_ne!(a, base);
    a.sort();
    assert_eq!(a, base);
}

// ---- browser tests ----

struct Env {
    browser: PathBuf,
    ffmpeg: PathBuf,
}

fn env() -> Option<Env> {
    let browser = crate::runtime_tests::browser_path();
    let ffmpeg = doctor::find_on_path("ffmpeg", &crate::runtime_tests::process_env());
    match (browser, ffmpeg) {
        (Some(browser), Some(ffmpeg)) => Some(Env { browser, ffmpeg }),
        _ => {
            eprintln!("ESKER_BROWSER or ffmpeg missing: skipping render browser test");
            None
        }
    }
}

fn options(env: &Env, workers: usize, output: Output, seed: Option<u64>, chunk: u32) -> Options {
    Options {
        browser: env.browser.clone(),
        ffmpeg: env.ffmpeg.clone(),
        workers,
        output,
        shuffle_seed: seed,
        chunk_frames: chunk,
        captions: None,
        profile: false,
        cache: None,
    }
}

/// Render PNGs and return the sha256 of every frame, in index order.
async fn frame_hashes(env: &Env, timing: &Path, workers: usize, seed: Option<u64>) -> Vec<String> {
    let out = tempfile::tempdir().unwrap();
    let opts = options(env, workers, Output::Frames(out.path().into()), seed, 4);
    let t = Timing::load(timing).unwrap();
    let total = t.total_frames();
    let progress = crate::runtime_tests::Recorder::default();
    let summary = render(t, &opts, &progress).await.unwrap();
    assert_eq!(summary.frames, total);
    progress.assert_completed(total as u64);
    (0..total)
        .map(|i| {
            let png = std::fs::read(out.path().join(format!("{i:06}.png"))).unwrap();
            format!("{:x}", Sha256::digest(png))
        })
        .collect()
}

async fn check_zero_differing_frames(timing: &Path) {
    let Some(env) = env() else { return };
    let reference = frame_hashes(&env, timing, 1, None).await;
    let distinct: std::collections::HashSet<_> = reference.iter().collect();
    assert_eq!(distinct.len(), reference.len(), "every frame should differ");
    let runs: [(&str, usize, Option<u64>); 7] = [
        ("4 workers", 4, None),
        // 6 is the CLI default (EXP-31.3); it must give the same frames as 1.
        ("6 workers", 6, None),
        ("6 workers shuffled 3", 6, Some(3)),
        ("7 workers", 7, None),
        ("4 workers rerun", 4, None),
        ("4 workers shuffled 1", 4, Some(1)),
        ("4 workers shuffled 2", 4, Some(2)),
    ];
    for (name, workers, seed) in runs {
        let got = frame_hashes(&env, timing, workers, seed).await;
        let differing = got.iter().zip(&reference).filter(|(a, b)| a != b).count();
        assert_eq!(differing, 0, "{name}: {differing} differing frames");
    }
}

#[tokio::test]
async fn small_fixture_has_zero_differing_frames_across_workers_reruns_and_shuffles() {
    check_zero_differing_frames(&fixtures().join("small.toml")).await;
}

/// The 1080p fixture; slower, so opt in with `--ignored`.
#[tokio::test]
#[ignore]
async fn fixture_1080p_has_zero_differing_frames_across_workers_reruns_and_shuffles() {
    check_zero_differing_frames(&fixtures().join("timing.toml")).await;
}

fn rich_fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures")
}

/// A real-sized canvas 2D scene and a WebGL scene, both drawn only from seek.
#[tokio::test]
async fn rich_canvas_and_webgl_scenes_have_zero_differing_frames() {
    check_zero_differing_frames(&rich_fixtures().join("rich.toml")).await;
}

#[tokio::test]
#[ignore]
async fn rich_canvas_and_webgl_scenes_at_1080p_have_zero_differing_frames() {
    check_zero_differing_frames(&rich_fixtures().join("rich-1080p.toml")).await;
}

/// A video element seeked in an async hook, composited with a CSS bar and an SVG caption.
/// 4 s at 10 fps is 40 frames, two GOPs of `-g 20`, so seeks land between keyframes. The
/// webm is generated here so no binary is committed.
#[tokio::test]
async fn video_element_scene_has_zero_differing_frames() {
    if env().is_none() {
        return;
    }
    let tmp = tempfile::tempdir().unwrap();
    let scene = tmp.path().join("video-rich");
    std::fs::create_dir(&scene).unwrap();
    for f in ["index.html", "scene.ts"] {
        std::fs::copy(rich_fixtures().join("video-rich").join(f), scene.join(f)).unwrap();
    }
    let made = Command::new("ffmpeg")
        .args(["-v", "error", "-y", "-f", "lavfi", "-i"])
        .arg("testsrc=size=320x180:rate=10:duration=5")
        .args(["-c:v", "libvpx-vp9", "-g", "20"])
        .arg(scene.join("a.webm"))
        .status();
    if !made.is_ok_and(|s| s.success()) {
        eprintln!("ffmpeg cannot encode vp9: skipping video render test");
        return;
    }
    let timing = tmp.path().join("video.toml");
    std::fs::write(
        &timing,
        "schema = 1\nsize = [320, 180]\nfps = 10\n\n[[scene]]\ndir = \"video-rich\"\nduration_ms = 4000\n",
    )
    .unwrap();
    check_zero_differing_frames(&timing).await;
}

fn probe(ffprobe_args: &[&str], file: &Path) -> String {
    let out = Command::new("ffprobe")
        .args(["-v", "error"])
        .args(ffprobe_args)
        .arg(file)
        .output()
        .expect("ffprobe runs");
    assert!(out.status.success(), "ffprobe failed: {out:?}");
    String::from_utf8(out.stdout).unwrap().trim().to_owned()
}

/// Per-frame md5s of the decoded video.
fn framehash(ffmpeg: &Path, file: &Path) -> String {
    let out = Command::new(ffmpeg)
        .args(["-v", "error", "-i"])
        .arg(file)
        .args(["-f", "framehash", "-hash", "md5", "-"])
        .output()
        .expect("ffmpeg runs");
    assert!(out.status.success(), "ffmpeg decode failed: {out:?}");
    String::from_utf8(out.stdout)
        .unwrap()
        .lines()
        .filter(|l| !l.starts_with('#'))
        .map(|l| l.rsplit(',').next().unwrap().trim().to_owned())
        .collect::<Vec<_>>()
        .join("\n")
}

#[tokio::test]
async fn mp4_has_the_right_shape_and_identical_pixels_for_any_worker_count() {
    let Some(env) = env() else { return };
    if !Command::new("ffprobe")
        .arg("-version")
        .output()
        .is_ok_and(|o| o.status.success())
    {
        eprintln!("ffprobe missing: skipping mp4 smoke test");
        return;
    }
    let tmp = tempfile::tempdir().unwrap();
    let timing = fixtures().join("small.toml");
    let mut hashes = Vec::new();
    for (workers, seed) in [(1, None), (4, None), (4, Some(3))] {
        let out = tmp.path().join(format!("w{workers}-{seed:?}.mp4"));
        let opts = options(&env, workers, Output::Mp4(out.clone()), seed, 4);
        let s = render(
            Timing::load(&timing).unwrap(),
            &opts,
            &belay_core::NoProgress,
        )
        .await
        .unwrap();
        assert_eq!(s.frames, 30);

        assert_eq!(
            probe(
                &[
                    "-select_streams",
                    "v:0",
                    "-count_frames",
                    "-show_entries",
                    "stream=width,height,r_frame_rate,nb_read_frames,codec_name",
                    "-of",
                    "default=nw=1"
                ],
                &out,
            ),
            "codec_name=h264\nwidth=320\nheight=180\nr_frame_rate=10/1\nnb_read_frames=30"
        );
        hashes.push(framehash(&env.ffmpeg, &out));
    }
    assert_eq!(hashes[0].lines().count(), 30);
    assert_eq!(hashes[0], hashes[1], "1 vs 4 workers");
    assert_eq!(hashes[0], hashes[2], "1 vs 4 shuffled workers");
}

#[tokio::test]
async fn two_renders_to_one_path_at_once_both_succeed_and_leave_a_whole_mp4() {
    let Some(env) = env() else { return };
    let tmp = tempfile::tempdir().unwrap();
    let out = tmp.path().join("video.mp4");
    let timing = fixtures().join("small.toml");
    let opts = options(&env, 2, Output::Mp4(out.clone()), None, 4);
    let one = || {
        render(
            Timing::load(&timing).unwrap(),
            &opts,
            &belay_core::NoProgress,
        )
    };
    let (a, b) = tokio::join!(one(), one());
    a.unwrap();
    b.unwrap();
    assert_eq!(framehash(&env.ffmpeg, &out).lines().count(), 30);
    assert_eq!(names(tmp.path()), ["video.mp4"]);
}

#[tokio::test]
async fn a_failed_render_leaves_the_earlier_output_intact() {
    let Some(ffmpeg) = doctor::find_on_path("ffmpeg", &crate::runtime_tests::process_env()) else {
        eprintln!("ffmpeg missing: skipping failed render test");
        return;
    };
    let tmp = tempfile::tempdir().unwrap();
    let out = tmp.path().join("video.mp4");
    std::fs::write(&out, "earlier render").unwrap();
    let mut opts = mp4_options(out.clone());
    opts.ffmpeg = ffmpeg;
    let t = Timing::load(&fixtures().join("small.toml")).unwrap();
    let err = render(t, &opts, &belay_core::NoProgress).await.unwrap_err();
    assert!(err.message.contains("scene"), "{err}");
    assert_eq!(std::fs::read_to_string(&out).unwrap(), "earlier render");
    assert_eq!(names(tmp.path()), ["video.mp4"]);
}

/// Unlike the test above, this fails after ffmpeg has received frames and started the file.
#[tokio::test]
async fn a_render_that_fails_midway_leaves_the_earlier_output_intact() {
    let Some(env) = env() else { return };
    let tmp = tempfile::tempdir().unwrap();
    std::fs::create_dir(tmp.path().join("scene-a")).unwrap();
    for f in ["index.html", "scene.ts"] {
        let from = fixtures().join("scene-a").join(f);
        std::fs::copy(from, tmp.path().join("scene-a").join(f)).unwrap();
    }
    let throws = tmp.path().join("throws");
    std::fs::create_dir(&throws).unwrap();
    std::fs::copy(
        fixtures().join("scene-a/index.html"),
        throws.join("index.html"),
    )
    .unwrap();
    std::fs::write(
        throws.join("scene.ts"),
        "export default { mount() {}, seek(t: number) { if (t > 0) throw new Error(\"boom\") } };\n",
    )
    .unwrap();
    let timing = tmp.path().join("timing.toml");
    std::fs::write(
        &timing,
        "schema = 1\nsize = [320, 180]\nfps = 10\n\n[[scene]]\ndir = \"scene-a\"\nduration_ms = 6000\n\
         [[scene]]\ndir = \"throws\"\nduration_ms = 1000\n",
    )
    .unwrap();
    let out_dir = tmp.path().join("out");
    std::fs::create_dir(&out_dir).unwrap();
    let out = out_dir.join("video.mp4");
    std::fs::write(&out, "earlier render").unwrap();
    let opts = options(&env, 1, Output::Mp4(out.clone()), None, 4);
    let err = render(
        Timing::load(&timing).unwrap(),
        &opts,
        &belay_core::NoProgress,
    )
    .await
    .unwrap_err();
    assert!(err.message.contains("boom"), "{err}");
    assert_eq!(std::fs::read_to_string(&out).unwrap(), "earlier render");
    assert_eq!(names(&out_dir), ["video.mp4"]);
}

fn names(dir: &Path) -> Vec<std::ffi::OsString> {
    std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect()
}

#[tokio::test]
async fn a_failing_browser_fails_the_render_without_hanging() {
    let Some(env) = env() else { return };
    let tmp = tempfile::tempdir().unwrap();
    let mut opts = options(&env, 3, Output::Mp4(tmp.path().join("x.mp4")), None, 4);
    opts.browser = tmp.path().join("no-such-browser");
    let t = Timing::load(&fixtures().join("small.toml")).unwrap();
    let r = tokio::time::timeout(
        std::time::Duration::from_secs(60),
        render(t, &opts, &belay_core::NoProgress),
    )
    .await
    .expect("render must not hang");
    let err = r.unwrap_err();
    assert!(err.message.contains("scene"), "{err}");
}

/// 1080p throughput on the long fixture (360 frames), 4 workers, MP4 out.
/// `cargo test --release render_throughput -- --ignored --nocapture`.
#[tokio::test]
#[ignore]
async fn render_throughput() {
    let Some(env) = env() else { return };
    let tmp = tempfile::tempdir().unwrap();
    let opts = options(
        &env,
        4,
        Output::Mp4(tmp.path().join("long.mp4")),
        None,
        DEFAULT_CHUNK_FRAMES,
    );
    let t = Timing::load(&fixtures().join("long.toml")).unwrap();
    let s = render(t, &opts, &belay_core::NoProgress).await.unwrap();
    eprintln!(
        "{} frames, {} workers, {:.1}s, {:.1} frames/s",
        s.frames,
        s.workers,
        s.seconds,
        s.frames as f64 / s.seconds
    );
}

#[tokio::test]
async fn burned_in_captions_show_text_only_inside_a_cue() {
    let Some(env) = env() else { return };
    let tmp = tempfile::tempdir().unwrap();
    let timing = fixtures().join("small.toml");
    // 10 fps, 30 frames. Cue A covers frames 5..15, cue B frames 20..30. Lossy encoding makes
    // pixels outside a cue drift a little, so only the frames inside a cue are asserted.
    let write_srt = |name: &str, from: &str, to: &str| {
        let p = tmp.path().join(name);
        std::fs::write(&p, format!("1\n{from} --> {to}\nCAPTION TEST\n\n")).unwrap();
        p
    };
    let a = write_srt("a.srt", "00:00:00,500", "00:00:01,500");
    let b = write_srt("b.srt", "00:00:02,000", "00:00:03,000");
    let mut renders = Vec::new();
    for (name, captions) in [
        ("plain", None),
        ("again", None),
        ("a", Some(a)),
        ("b", Some(b)),
    ] {
        let out = tmp.path().join(format!("{name}.mp4"));
        let mut opts = options(&env, 2, Output::Mp4(out.clone()), None, 8);
        opts.captions = captions;
        render(
            Timing::load(&timing).unwrap(),
            &opts,
            &belay_core::NoProgress,
        )
        .await
        .unwrap();
        let hashes: Vec<String> = framehash(&env.ffmpeg, &out)
            .lines()
            .map(str::to_owned)
            .collect();
        assert_eq!(hashes.len(), 30);
        renders.push((std::fs::read(&out).unwrap(), hashes));
    }
    assert_eq!(
        renders[0].0, renders[1].0,
        "no captions flag: not byte-identical"
    );
    let (plain, a, b) = (&renders[0].1, &renders[2].1, &renders[3].1);
    assert_ne!(a[10], plain[10], "the frame mid-cue shows no caption");
    assert_ne!(a[10], b[10], "the caption is not what changed the frame");
    assert_ne!(b[25], a[25]);
}

#[test]
fn filter_paths_escape_the_characters_ffmpeg_filters_treat_specially() {
    assert_eq!(
        crate::render::filter_path(Path::new(r"/a b/it's:c\d.srt")),
        r"/a b/it\'s\:c\\d.srt"
    );
}

// ---- transitions ----

fn transition_fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/render-transition")
}

#[test]
fn transition_overlap_shortens_the_video_and_chunks_respect_its_edges() {
    let t = Timing::load(&transition_fixtures().join("wipe.toml")).unwrap();
    assert_eq!(t.scenes[1].overlap_frames, 10);
    assert_eq!(t.total_frames(), 30);
    let plan = t.plan_frames();
    // Scene 0 shows its first 10 frames; the next 10 outputs are scene 1's overlap frames.
    assert_eq!(plan[9], (0, 9));
    assert_eq!(plan[10], (1, 0));
    assert_eq!(plan[29], (1, 19));
    let cs = chunks(&t, 4);
    let mut covered: Vec<usize> = cs
        .iter()
        .flat_map(|c| c.start..c.start + c.len as usize)
        .collect();
    covered.sort();
    assert_eq!(covered, (0..30).collect::<Vec<_>>());
    for c in cs.iter().filter(|c| c.scene == 1) {
        // No chunk mixes transition frames (local < 10) with plain ones.
        assert!((c.local < 10) == (c.local + c.len <= 10), "{c:?}");
    }
    // A cut keeps every frame.
    let cut = Timing::load(&transition_fixtures().join("cut.toml")).unwrap();
    assert_eq!(cut.total_frames(), 40);
}

#[test]
fn transition_validation_rejects_bad_files() {
    let tmp = scene_dirs(&["a", "b"]);
    let second = |extra: &str| {
        format!(
            "{HEAD}[[scene]]\ndir = \"a\"\nduration_ms = 2000\n[[scene]]\ndir = \"b\"\nduration_ms = 2000\n{extra}"
        )
    };
    let cases: [(&str, String); 6] = [
        (
            "nothing to transition from",
            format!("{HEAD}[[scene]]\ndir = \"a\"\nduration_ms = 2000\ntransition = \"wipe\"\n"),
        ),
        (
            "\"flash\", \"whip\" or \"zoom\"; leave `transition` out for a hard cut",
            second("transition = \"spin\"\n"),
        ),
        (
            "take",
            // 700 ms is 21 frames at 30 fps; the second scene has 15.
            format!(
                "{HEAD}[[scene]]\ndir = \"a\"\nduration_ms = 2000\n[[scene]]\ndir = \"b\"\nduration_ms = 500\ntransition = \"wipe\"\n"
            ),
        ),
        (
            "take",
            // Each overlap fits its scenes alone, but the middle scene cannot hold both.
            format!(
                "{HEAD}[[scene]]\ndir = \"a\"\nduration_ms = 2000\n[[scene]]\ndir = \"b\"\nduration_ms = 1000\ntransition = \"wipe\"\ntransition_ms = 600\n[[scene]]\ndir = \"a\"\nduration_ms = 2000\ntransition = \"wipe\"\ntransition_ms = 600\n"
            ),
        ),
        ("without a transition", second("transition_ms = 500\n")),
        (
            "0 frames",
            second("transition = \"wipe\"\ntransition_ms = 5\n"),
        ),
    ];
    for (needle, text) in cases {
        let err = parse(&text, tmp.path()).unwrap_err();
        assert!(err.contains(needle), "expected {needle:?} in {err:?}");
    }
}

async fn render_frames(env: &Env, timing: &Path) -> Vec<Vec<u8>> {
    let out = tempfile::tempdir().unwrap();
    let t = Timing::load(timing).unwrap();
    let total = t.total_frames();
    let opts = options(env, 2, Output::Frames(out.path().into()), None, 4);
    render(t, &opts, &belay_core::NoProgress).await.unwrap();
    (0..total)
        .map(|i| std::fs::read(out.path().join(format!("{i:06}.png"))).unwrap())
        .collect()
}

#[tokio::test]
async fn wipe_fixture_has_zero_differing_frames_across_workers_reruns_and_shuffles() {
    check_zero_differing_frames(&transition_fixtures().join("wipe.toml")).await;
}

#[tokio::test]
async fn crossfade_fixture_has_zero_differing_frames_across_workers_reruns_and_shuffles() {
    check_zero_differing_frames(&transition_fixtures().join("crossfade.toml")).await;
}

#[tokio::test]
async fn flash_fixture_has_zero_differing_frames_across_workers_reruns_and_shuffles() {
    check_zero_differing_frames(&transition_fixtures().join("flash.toml")).await;
}

#[tokio::test]
async fn whip_fixture_has_zero_differing_frames_across_workers_reruns_and_shuffles() {
    check_zero_differing_frames(&transition_fixtures().join("whip.toml")).await;
}

#[tokio::test]
async fn zoom_fixture_has_zero_differing_frames_across_workers_reruns_and_shuffles() {
    check_zero_differing_frames(&transition_fixtures().join("zoom.toml")).await;
}

/// The overlap frames are exactly the composite of the cut render's outgoing and incoming
/// frames; the plain frames around them are untouched.
#[tokio::test]
async fn transition_frames_are_the_composite_of_the_cut_frames() {
    use crate::transition::{Kind, composite, decode_rgba, wipe_edge};
    let Some(env) = env() else { return };
    let cut = render_frames(&env, &transition_fixtures().join("cut.toml")).await;
    assert_eq!(cut.len(), 40);
    for (name, kind, _) in Kind::ALL {
        let got = render_frames(&env, &transition_fixtures().join(format!("{name}.toml"))).await;
        assert_eq!(got.len(), 30, "{name}: sum of scenes minus overlap");
        for i in 0..10 {
            assert_eq!(got[i], cut[i], "{name}: plain frame {i}");
            assert_eq!(got[20 + i], cut[30 + i], "{name}: plain frame {}", 20 + i);
        }
        for j in 0..10u32 {
            let want =
                composite(kind, &cut[10 + j as usize], &cut[20 + j as usize], j, 10).unwrap();
            assert_eq!(got[10 + j as usize], want, "{name}: overlap frame {j}");
        }
    }
    // Wipe geometry, read from the pixels: incoming on the left of the edge, outgoing right of it.
    let wipe = render_frames(&env, &transition_fixtures().join("wipe.toml")).await;
    let (w, h, px) = decode_rgba(&wipe[15]).unwrap();
    let (_, _, out_px) = decode_rgba(&cut[15]).unwrap();
    let (_, _, in_px) = decode_rgba(&cut[25]).unwrap();
    let edge = wipe_edge(5, 10, w);
    assert!(edge > 0 && edge < w);
    for y in 0..h {
        for x in 0..w {
            let at = ((y * w + x) * 4) as usize;
            let want = if x < edge { &in_px } else { &out_px };
            assert_eq!(px[at..at + 4], want[at..at + 4], "pixel {x},{y}");
        }
    }
    // First overlap frame is mostly outgoing, last mostly incoming.
    assert!(wipe_edge(0, 10, w) < w / 4);
    assert!(wipe_edge(9, 10, w) > w * 3 / 4);
}

fn mp4_options(out: PathBuf) -> Options {
    Options {
        browser: PathBuf::from("/nonexistent/browser"),
        ffmpeg: PathBuf::from("/nonexistent/ffmpeg"),
        workers: 1,
        output: Output::Mp4(out),
        shuffle_seed: None,
        chunk_frames: DEFAULT_CHUNK_FRAMES,
        captions: None,
        profile: false,
        cache: None,
    }
}

const ONE_SCENE: &str =
    "schema = 1\nsize = [320, 180]\nfps = 30\n\n[[scene]]\ndir = \"a\"\nduration_ms = 1000\n";

#[tokio::test]
async fn mp4_creates_a_missing_output_directory_before_any_frame_renders() {
    let dirs = scene_dirs(&["a"]);
    let out = dirs.path().join("missing/sub/x.mp4");
    let t = parse(ONE_SCENE, dirs.path()).unwrap();
    // The fake ffmpeg and browser fail the render, but only after the sink opened.
    let err = render(t, &mp4_options(out.clone()), &belay_core::NoProgress)
        .await
        .unwrap_err();
    assert!(err.message.contains("cannot run ffmpeg"), "{}", err.message);
    assert!(out.parent().unwrap().is_dir());
}

#[tokio::test]
async fn mp4_fails_with_the_directory_named_when_it_cannot_be_created() {
    let dirs = scene_dirs(&["a"]);
    let file = dirs.path().join("a_file");
    std::fs::write(&file, "x").unwrap();
    let t = parse(ONE_SCENE, dirs.path()).unwrap();
    let err = render(
        t,
        &mp4_options(file.join("sub/x.mp4")),
        &belay_core::NoProgress,
    )
    .await
    .unwrap_err();
    assert!(err.message.contains("cannot create"), "{}", err.message);
    assert_eq!(err.category, belay_core::Category::Storage);
}

/// A project with scene `a`, optionally with a take, and a timing file text.
fn silent_fixture(take: bool, audio: bool) -> Timing {
    let tmp = tempfile::tempdir().unwrap();
    let project = tmp.keep();
    std::fs::create_dir_all(project.join("scenes/a")).unwrap();
    std::fs::write(project.join("scenes/a/index.html"), "<html>").unwrap();
    std::fs::create_dir_all(project.join("takes")).unwrap();
    if take {
        std::fs::write(project.join("takes/a.wav"), "x").unwrap();
    }
    let mut text = "schema = 1\nsize = [320, 180]\nfps = 30\n\n[[scene]]\ndir = \"scenes/a\"\nduration_ms = 1000\n".to_string();
    if audio {
        text.push_str("\n[audio]\n");
    }
    parse(&text, &project).unwrap()
}

#[test]
fn a_timing_with_takes_but_no_audio_table_warns_naming_the_scene() {
    let w = silent_fixture(true, false).silent_audio_warning().unwrap();
    assert!(w.contains("scene(s) a"), "{w}");
    assert!(w.contains("silent"), "{w}");
}

#[tokio::test]
async fn a_bad_audio_file_fails_the_render_and_publishes_nothing() {
    let Some(env) = env() else { return };
    let (_tmp, dir) = crate::project_timing_tests::project();
    let timing = Timing::resolve(&dir).unwrap();
    // The mix runs while the frames render, so a file that only the mix reads breaks it late.
    std::fs::write(dir.join("tick.wav"), b"not audio").unwrap();
    let out = dir.join("out/video.mp4");
    let opts = options(&env, 2, Output::Mp4(out.clone()), None, 8);
    let e = render(timing, &opts, &belay_core::NoProgress)
        .await
        .expect_err("the mix cannot read the cue");
    assert!(!e.to_string().is_empty());
    assert!(!out.exists(), "no output after a failed mix");
}

#[test]
fn no_silent_warning_with_an_audio_table_or_without_takes() {
    assert_eq!(silent_fixture(true, true).silent_audio_warning(), None);
    assert_eq!(silent_fixture(false, false).silent_audio_warning(), None);
}

#[tokio::test]
async fn a_project_renders_to_an_mp4_whose_length_and_audio_follow_its_takes() {
    let Some(env) = env() else { return };
    if !Command::new("ffprobe")
        .arg("-version")
        .output()
        .is_ok_and(|o| o.status.success())
    {
        eprintln!("ffprobe missing: skipping project mp4 test");
        return;
    }
    // Three scenes at 25 fps with a crossfade and a wipe (see project_timing_tests::fixture):
    // 85 + 78 + 50 frames less 18 + 10 overlap frames = 185 frames = 7.4 s.
    let (_tmp, dir) = crate::project_timing_tests::project();
    let out = dir.join("out/video.mp4");
    let opts = options(&env, 2, Output::Mp4(out.clone()), None, 8);
    let s = render(
        Timing::resolve(&dir).unwrap(),
        &opts,
        &belay_core::NoProgress,
    )
    .await
    .unwrap();
    assert_eq!(s.frames, 185);
    assert!(s.audio.is_some(), "the takes make a mix");
    assert_eq!(
        probe(
            &[
                "-select_streams",
                "v:0",
                "-count_frames",
                "-show_entries",
                "stream=nb_read_frames",
                "-of",
                "default=nw=1:nk=1"
            ],
            &out
        ),
        "185"
    );
    assert_eq!(
        probe(
            &[
                "-select_streams",
                "a:0",
                "-show_entries",
                "stream=codec_type",
                "-of",
                "default=nw=1:nk=1"
            ],
            &out
        ),
        "audio"
    );
    let secs: f64 = probe(
        &[
            "-show_entries",
            "format=duration",
            "-of",
            "default=nw=1:nk=1",
        ],
        &out,
    )
    .parse()
    .unwrap();
    assert!((secs - 7.4).abs() < 0.1, "duration {secs}");
}

#[test]
fn profiling_is_off_by_default_in_the_cli_options() {
    // `Options` has no Default; the flag is a plain bool that every caller sets, and the CLI
    // sets it only from --profile or ESKER_PROFILE=1.
    assert!(!mp4_options(PathBuf::from("x.mp4")).profile);
}

/// Profiling reads the clock around awaits that already exist, so the frames are the same.
/// Uses the wipe fixture so the transition path (second stage, composite) is covered too.
#[tokio::test]
async fn frames_are_identical_with_and_without_profiling_and_the_table_is_only_built_when_on() {
    let Some(env) = env() else { return };
    let timing =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/render-transition/wipe.toml");
    let hashes = |profile: bool| {
        let env = &env;
        let timing = &timing;
        async move {
            let out = tempfile::tempdir().unwrap();
            let mut opts = options(env, 2, Output::Frames(out.path().into()), None, 4);
            opts.profile = profile;
            let t = Timing::load(timing).unwrap();
            let total = t.total_frames();
            let summary = render(t, &opts, &belay_core::NoProgress).await.unwrap();
            let hashes: Vec<String> = (0..total)
                .map(|i| {
                    let png = std::fs::read(out.path().join(format!("{i:06}.png"))).unwrap();
                    format!("{:x}", Sha256::digest(png))
                })
                .collect();
            (hashes, summary.profile)
        }
    };
    let (off, off_table) = hashes(false).await;
    let (on, on_table) = hashes(true).await;
    assert_eq!(off, on);
    assert!(off_table.is_none());
    let table = on_table.expect("profile table");
    assert!(table.contains("transition"), "{table}");
    assert!(table.contains("total"), "{table}");
}
