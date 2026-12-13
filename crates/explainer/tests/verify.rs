#![allow(
    clippy::disallowed_methods,
    clippy::disallowed_macros,
    reason = "tests gate on EXPLAINER_BROWSER/ffmpeg from the environment and report skips on stderr; there is no adapter in test code"
)]
//! Integration tests run `explainer verify` on timing files written for the
//! purpose. Skipped with a message when EXPLAINER_BROWSER is not set.
mod common;

use std::path::{Path, PathBuf};
use std::process::Output;

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name)
}

fn verify(timing: &str) -> Option<Output> {
    let browser = std::env::var_os("EXPLAINER_BROWSER").filter(|v| !v.is_empty());
    if browser.is_none() {
        eprintln!("EXPLAINER_BROWSER missing: skipping verify CLI test");
        return None;
    }
    Some(
        common::explainer()
            .arg("verify")
            .arg(fixture(timing))
            .output()
            .unwrap(),
    )
}

#[test]
fn clean_scene_exits_zero() {
    let Some(out) = verify("verify-clean.toml") else {
        return;
    };
    assert_eq!(out.status.code(), Some(0), "{out:?}");
    assert!(
        String::from_utf8_lossy(&out.stdout).starts_with("verify: ok"),
        "{out:?}"
    );
}

#[test]
fn hidden_clock_exits_one_and_names_a_frame() {
    let Some(out) = verify("verify-hidden-clock.toml") else {
        return;
    };
    assert_eq!(out.status.code(), Some(1), "{out:?}");
    let text = String::from_utf8(out.stdout).unwrap();
    assert!(text.contains("scene 0 ("), "{text}");
    assert!(text.contains(" frame "), "{text}");
    assert!(
        text.contains("differs between in-order and perturbed rendering"),
        "{text}"
    );
}

#[test]
fn json_output_lists_sampled_and_differing() {
    let Some(out) = common::explainer()
        .args(["--json", "verify"])
        .arg(fixture("verify-hidden-clock.toml"))
        .output()
        .ok()
        .filter(|_| std::env::var_os("EXPLAINER_BROWSER").is_some_and(|v| !v.is_empty()))
    else {
        eprintln!("EXPLAINER_BROWSER missing: skipping verify CLI test");
        return;
    };
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert!(v["sampled"].as_u64().unwrap() > 0);
    assert!(!v["differing"].as_array().unwrap().is_empty());
}
