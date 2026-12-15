//! The built binary against belay's contract, and the generated skill and completions.

mod common;

use std::path::Path;

use belay_core::ToolInfo;
use belay_test::{Binary, check_binary};

const TOOL: ToolInfo = ToolInfo {
    name: "esker",
    env_prefix: "ESKER",
    human_role: None,
    version: env!("CARGO_PKG_VERSION"),
};

#[test]
fn binary_follows_the_contract() {
    check_binary(Binary {
        path: Path::new(env!("CARGO_BIN_EXE_esker")),
        tool: &TOOL,
        ok: &["schema"],
        bad: &["--nope"],
    });
}

#[test]
fn skill_check_reports_a_freshly_generated_file_current() {
    let generated = common::esker().arg("skill").output().unwrap();
    assert!(generated.status.success(), "{generated:?}");
    let dir = tempfile::tempdir().unwrap();
    let skill = dir.path().join("SKILL.md");
    std::fs::write(&skill, generated.stdout).unwrap();
    let output = common::esker()
        .args(["skill", "--check"])
        .arg(&skill)
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    assert!(String::from_utf8_lossy(&output.stdout).contains("current"));
}

#[test]
fn completions_fish_prints_a_script() {
    let output = common::esker()
        .args(["completions", "fish"])
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    assert!(String::from_utf8_lossy(&output.stdout).contains("complete -c esker"));
}
