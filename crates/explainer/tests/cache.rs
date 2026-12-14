#![allow(
    clippy::disallowed_methods,
    clippy::disallowed_macros,
    reason = "tests gate on EXPLAINER_BROWSER/ffmpeg from the environment and report skips on stderr; there is no adapter in test code"
)]
//! `explainer render` and its frame cache through the binary. The render cases need a browser
//! and are skipped with a message when EXPLAINER_BROWSER is not set.
mod common;

use std::path::Path;

fn timing() -> String {
    format!(
        "{}/tests/fixtures/render-basic/small.toml",
        env!("CARGO_MANIFEST_DIR")
    )
}

fn render(cache: &Path, out: &Path, extra: &[&str]) -> String {
    let o = common::explainer()
        .env("EXPLAINER_CACHE", cache)
        .args(["render", &timing(), "--frames"])
        .arg(out)
        .args(extra)
        .output()
        .unwrap();
    assert_eq!(o.status.code(), Some(0), "{o:?}");
    String::from_utf8_lossy(&o.stdout).into_owned()
}

fn files_under(dir: &Path) -> usize {
    std::fs::read_dir(dir).map_or(0, |d| {
        d.flatten()
            .map(|e| {
                if e.path().is_dir() {
                    files_under(&e.path())
                } else {
                    1
                }
            })
            .sum()
    })
}

#[test]
fn help_documents_no_cache() {
    let o = common::explainer()
        .args(["render", "--help"])
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&o.stdout);
    assert!(text.contains("--no-cache"), "{text}");
    assert!(text.contains("frame cache"), "{text}");
}

#[test]
fn no_cache_reuses_nothing_and_writes_nothing() {
    if std::env::var_os("EXPLAINER_BROWSER").is_none_or(|v| v.is_empty()) {
        eprintln!("EXPLAINER_BROWSER missing: skipping cache render test");
        return;
    }
    let tmp = tempfile::tempdir().unwrap();
    let cache = tmp.path().join("cache");
    let out = tmp.path().join("out");

    let cold = render(&cache, &out, &[]);
    assert!(cold.contains("cache: 0 of 30 frames reused"), "{cold}");
    let warm = render(&cache, &out, &[]);
    assert!(warm.contains("cache: 30 of 30 frames reused"), "{warm}");
    let written = files_under(&cache);
    assert!(written >= 30, "{written} files cached");

    let fresh = render(&cache, &out, &["--no-cache"]);
    assert!(!fresh.contains("cache:"), "{fresh}");
    assert_eq!(files_under(&cache), written, "--no-cache wrote nothing");

    let other = tmp.path().join("cache2");
    render(&other, &out, &["--no-cache"]);
    assert_eq!(files_under(&other), 0, "--no-cache creates no cache");
}
