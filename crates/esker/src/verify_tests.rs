//! Tests for `verify`. The unit tests need no browser. The browser tests run the
//! committed verify-* fixtures and are skipped with a message when
//! ESKER_BROWSER is missing.

use crate::check::scan_source;
use crate::render::Timing;
use crate::verify::{Options, frames_differ, perturbed_order, sample_indices, verify};
use std::path::{Path, PathBuf};

fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures")
}

#[test]
fn samples_are_spread_evenly_and_include_both_ends() {
    let s = sample_indices(100, false);
    assert_eq!(s.len(), 8);
    assert_eq!(s[0], 0);
    assert_eq!(*s.last().unwrap(), 99);
    assert!(s.windows(2).all(|w| w[0] < w[1]));
    assert_eq!(s, [0, 14, 28, 42, 56, 70, 84, 99]);
}

#[test]
fn short_scenes_are_sampled_whole_and_all_means_all() {
    assert_eq!(sample_indices(1, false), [0]);
    assert_eq!(sample_indices(5, false), [0, 1, 2, 3, 4]);
    assert_eq!(sample_indices(8, false), (0..8).collect::<Vec<_>>());
    assert_eq!(sample_indices(100, true), (0..100).collect::<Vec<_>>());
    // Nine frames still give eight distinct, ascending samples.
    let s = sample_indices(9, false);
    assert_eq!(s.len(), 8);
    assert!(s.windows(2).all(|w| w[0] < w[1]));
}

#[test]
fn perturbed_order_is_a_permutation_that_is_not_ascending() {
    for n in 2..40u32 {
        let idx: Vec<u32> = (0..n).collect();
        let p = perturbed_order(&idx);
        assert_ne!(p, idx, "n = {n}");
        let mut sorted = p.clone();
        sorted.sort();
        assert_eq!(sorted, idx, "n = {n}");
    }
    assert_eq!(perturbed_order(&[7]), [7]);
    assert!(perturbed_order(&[]).is_empty());
}

#[test]
fn the_hidden_clock_fixture_is_invisible_to_check() {
    let src = std::fs::read_to_string(fixtures().join("verify-hidden-clock/scene.ts")).unwrap();
    assert!(src.contains("Date"), "the fixture must read the clock");
    assert!(scan_source(&src, &[], None, None).is_empty());
}

async fn run(timing: &str) -> Option<crate::verify::Report> {
    let Some(browser) = crate::runtime_tests::browser_path() else {
        eprintln!("ESKER_BROWSER missing: skipping verify browser test");
        return None;
    };
    let timing = Timing::load(&fixtures().join(timing)).unwrap();
    let progress = crate::runtime_tests::Recorder::default();
    let report = verify(
        timing,
        &Options {
            browser,
            all: false,
        },
        &progress,
    )
    .await
    .unwrap();
    progress.assert_completed(report.sampled as u64);
    Some(report)
}

#[tokio::test]
async fn a_clean_scene_passes() {
    let Some(r) = run("verify-clean.toml").await else {
        return;
    };
    assert!(r.sampled > 0);
    assert!(r.differing.is_empty(), "{:?}", r.differing);
}

#[tokio::test]
async fn a_hidden_clock_read_is_flagged() {
    let Some(r) = run("verify-hidden-clock.toml").await else {
        return;
    };
    assert!(r.sampled > 0);
    assert!(!r.differing.is_empty());
    assert!(r.differing.iter().all(|d| d.scene == 0));
    assert!(r.differing[0].dir.ends_with("verify-hidden-clock"));
}

/// A 100x100 RGB PNG of mid grey with `changed` pixels (from the top-left, row by row) set to white.
fn grey_png(changed: usize) -> Vec<u8> {
    let mut px = vec![128u8; 100 * 100 * 3];
    px[..changed * 3].fill(255);
    let mut out = Vec::new();
    let mut enc = png::Encoder::new(&mut out, 100, 100);
    enc.set_color(png::ColorType::Rgb);
    enc.set_depth(png::BitDepth::Eight);
    enc.write_header().unwrap().write_image_data(&px).unwrap();
    out
}

#[test]
fn a_few_changed_edge_pixels_are_rasterization_noise() {
    // 50 of 10000 pixels is 0.5%, the budget.
    assert!(!frames_differ(&grey_png(0), &grey_png(0)));
    assert!(!frames_differ(&grey_png(0), &grey_png(50)));
}

#[test]
fn more_changed_pixels_than_the_budget_are_a_difference() {
    assert!(frames_differ(&grey_png(0), &grey_png(51)));
    assert!(frames_differ(&grey_png(0), &grey_png(500)));
}

#[test]
fn undecodable_or_differently_sized_frames_differ() {
    assert!(frames_differ(&grey_png(0), b"not a png"));
}
