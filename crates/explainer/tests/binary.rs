//! The built binary against belay's contract, and the generated skill and completions.

mod common;

use std::path::Path;

use belay_core::ToolInfo;
use belay_test::{Binary, check_binary};

const TOOL: ToolInfo = ToolInfo {
    name: "explainer",
    env_prefix: "EXPLAINER",
    human_role: None,
    version: env!("CARGO_PKG_VERSION"),
};

#[test]
fn binary_follows_the_contract() {
    check_binary(Binary {
        path: Path::new(env!("CARGO_BIN_EXE_explainer")),
        tool: &TOOL,
        ok: &["schema"],
        bad: &["--nope"],
    });
}

#[test]
fn skill_check_reports_the_committed_file_current() {
    let skill = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../skills/explainer/SKILL.md"
    );
    let output = common::explainer()
        .args(["skill", "--check", skill])
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    assert!(String::from_utf8_lossy(&output.stdout).contains("current"));
}

#[test]
fn completions_fish_prints_a_script() {
    let output = common::explainer()
        .args(["completions", "fish"])
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    assert!(String::from_utf8_lossy(&output.stdout).contains("complete -c explainer"));
}
