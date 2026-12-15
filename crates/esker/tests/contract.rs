#![allow(
    clippy::disallowed_methods,
    clippy::disallowed_macros,
    reason = "tests gate on ESKER_BROWSER/ffmpeg from the environment and report skips on stderr; there is no adapter in test code"
)]
//! Integration tests for `esker schema` and `esker docs`: the emitted schemas validate
//! the fixture projects, and the emitted declarations type-check the fixture scenes.
mod common;

use serde_json::Value;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name)
}

fn esker(args: &[&str]) -> Output {
    common::esker().args(args).output().unwrap()
}

fn stdout(args: &[&str]) -> String {
    let out = esker(args);
    assert!(out.status.success(), "{args:?}: {out:?}");
    String::from_utf8(out.stdout).unwrap()
}

fn schema(name: &str) -> jsonschema::Validator {
    let v: Value = serde_json::from_str(&stdout(&["schema", name])).unwrap();
    jsonschema::validator_for(&v).unwrap()
}

fn video_toml(dir: &Path) -> Value {
    let text = std::fs::read_to_string(dir.join("video.toml")).unwrap();
    serde_json::to_value(text.parse::<toml::Table>().unwrap()).unwrap()
}

const PROJECTS: &[&str] = &["check-clean", "project-basic", "voice-basic", "types-basic"];

#[test]
fn video_schema_validates_fixture_projects() {
    let video = schema("video");
    for name in PROJECTS {
        let doc = video_toml(&fixture(name));
        let errors: Vec<_> = video.iter_errors(&doc).map(|e| e.to_string()).collect();
        assert!(errors.is_empty(), "{name}: {errors:?}");
    }
}

#[test]
fn video_schema_rejects_bad_documents() {
    let video = schema("video");
    let mut unknown_key = video_toml(&fixture("check-clean"));
    unknown_key["colour"] = Value::from("red");
    assert!(!video.is_valid(&unknown_key));
    let mut wrong_type = video_toml(&fixture("check-clean"));
    wrong_type["fps"] = Value::from("thirty");
    assert!(!video.is_valid(&wrong_type));
    let mut missing = video_toml(&fixture("check-clean"));
    missing.as_object_mut().unwrap().remove("title");
    assert!(!video.is_valid(&missing));
}

#[test]
fn take_schema_validates_fixture_takes() {
    let take = schema("take");
    let mut seen = 0;
    for name in PROJECTS {
        let Ok(entries) = std::fs::read_dir(fixture(name).join("takes")) else {
            continue;
        };
        for e in entries {
            let path = e.unwrap().path();
            if !path.to_string_lossy().ends_with(".words.json") {
                continue;
            }
            let doc: Value =
                serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
            assert!(take.is_valid(&doc), "{}", path.display());
            seen += 1;
        }
    }
    assert!(seen >= 2, "found only {seen} takes");
    assert!(!take.is_valid(&serde_json::json!({ "text_hash": "a", "words": [] })));
}

#[test]
fn check_json_output_matches_its_schema() {
    let check = schema("check");
    for name in ["check-clean", "check-ex-raf", "check-ex-clock"] {
        let out = common::esker()
            .args(["--json", "check"])
            .arg(fixture(name))
            .output()
            .unwrap();
        let doc: Value = serde_json::from_slice(&out.stdout).unwrap();
        assert!(check.is_valid(&doc), "{name}: {doc}");
    }
}

#[test]
fn doctor_json_output_matches_its_schema() {
    let out = esker(&["--json", "doctor"]);
    let doc: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert!(schema("doctor").is_valid(&doc), "{doc}");
}

#[test]
fn doctor_json_with_problems_matches_its_schema() {
    let out = common::esker()
        .args(["--json", "doctor"])
        .env("PATH", "")
        .env_remove("ESKER_BROWSER")
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(1));
    let doc: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert!(doc["problems"].is_array(), "{doc}");
    assert!(schema("doctor").is_valid(&doc), "{doc}");
}

#[test]
fn voice_schema_describes_a_scene_report_list() {
    let voice = schema("voice");
    assert!(voice.is_valid(&serde_json::json!([{ "scene": "intro", "status": "fresh" }])));
    assert!(!voice.is_valid(&serde_json::json!({ "scene": "intro" })));
}

#[test]
fn no_name_lists_names_and_unknown_name_is_a_usage_error() {
    let list = stdout(&["schema"]);
    for n in [
        "video", "take", "check", "voice", "doctor", "render", "verify", "still", "review",
        "scene", "kit",
    ] {
        assert!(list.contains(n), "{n}");
    }
    let out = esker(&["schema", "bogus"]);
    assert_eq!(out.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&out.stderr).contains("video"));
    assert_eq!(esker(&["docs", "bogus"]).status.code(), Some(2));
}

#[test]
fn docs_topics_print_and_json_prints_them_unchanged() {
    assert!(stdout(&["docs"]).contains("scene"));
    let rules = stdout(&["docs", "rules"]);
    assert!(rules.contains("EX-RAF"));
    assert_eq!(
        stdout(&["--json", "docs", "scene"]),
        stdout(&["docs", "scene"])
    );
    assert!(stdout(&["--json", "docs", "rules"]).starts_with("`esker check` reports"));
    let index: Value = serde_json::from_str(&stdout(&["--json", "docs"])).unwrap();
    assert!(
        index
            .as_array()
            .unwrap()
            .iter()
            .any(|e| e["name"] == "scene")
    );
    assert!(stdout(&["docs", "types"]).contains("/__kit.js"));
    assert!(stdout(&["docs", "kit"]).contains("export function fade"));
}

/// A TypeScript checker on PATH, preferring the native one.
fn type_checker() -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    ["tsgo", "tsc"].iter().find_map(|name| {
        std::env::split_paths(&path)
            .map(|d| d.join(name))
            .find(|p| p.is_file())
    })
}

/// Copies the `types-basic` project into a temp dir with the emitted declarations and a
/// tsconfig that checks only `scene`, then runs the checker. Returns (passed, output).
fn typecheck(checker: &Path, scene: &str) -> (bool, String) {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    for rel in ["scenes/x/scene.ts", "scenes/bad/scene.ts"] {
        let to = root.join(rel);
        std::fs::create_dir_all(to.parent().unwrap()).unwrap();
        std::fs::copy(fixture("types-basic").join(rel), to).unwrap();
    }
    std::fs::write(root.join("scene.d.ts"), stdout(&["schema", "scene"])).unwrap();
    std::fs::write(root.join("kit.d.ts"), stdout(&["schema", "kit"])).unwrap();
    let tsconfig = serde_json::json!({
        "compilerOptions": {
            "strict": true,
            "noEmit": true,
            "module": "esnext",
            "moduleResolution": "bundler",
            "target": "es2022",
            "lib": ["es2022", "dom"],
            "skipLibCheck": false,
            "paths": { "/__kit.js": ["./kit.d.ts"] }
        },
        "files": [scene]
    });
    std::fs::write(root.join("tsconfig.json"), tsconfig.to_string()).unwrap();
    let out = Command::new(checker)
        .args(["-p", "."])
        .current_dir(root)
        .output()
        .unwrap();
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    (out.status.success(), text)
}

#[test]
fn generated_declarations_typecheck_the_fixture_scene() {
    let Some(checker) = type_checker() else {
        eprintln!("skipped: neither tsgo nor tsc is on PATH (run inside `nix develop`)");
        return;
    };
    let (ok, text) = typecheck(&checker, "scenes/x/scene.ts");
    assert!(ok, "{text}");
}

#[test]
fn a_type_error_in_a_scene_fails_the_check() {
    let Some(checker) = type_checker() else {
        eprintln!("skipped: neither tsgo nor tsc is on PATH (run inside `nix develop`)");
        return;
    };
    let (ok, text) = typecheck(&checker, "scenes/bad/scene.ts");
    assert!(!ok, "expected a type error");
    assert!(text.contains("TS2322"), "{text}");
}

fn timing_toml(path: &Path) -> Value {
    let text = std::fs::read_to_string(path).unwrap();
    serde_json::to_value(text.parse::<toml::Table>().unwrap()).unwrap()
}

#[test]
fn timing_schema_validates_fixtures_and_rejects_unknown_keys() {
    let timing = schema("timing");
    for rel in ["render-basic/timing.toml", "audio-basic/timing.toml"] {
        let doc = timing_toml(&fixture(rel));
        let errors: Vec<_> = timing.iter_errors(&doc).map(|e| e.to_string()).collect();
        assert!(errors.is_empty(), "{rel}: {errors:?}");
    }
    let mut doc = timing_toml(&fixture("audio-basic/timing.toml"));
    doc["audio"]["narration"][0]["volume"] = Value::from(3);
    assert!(!timing.is_valid(&doc));
}

#[test]
fn docs_index_lists_voice_and_timing() {
    let index = stdout(&["docs"]);
    assert!(
        index.contains("voice") && index.contains("timing"),
        "{index}"
    );
    assert!(stdout(&["docs", "voice"]).contains("qwen3-align"));
    assert!(stdout(&["docs", "timing-file"]).contains("[[audio.narration]]"));
}

#[test]
fn declaration_schemas_print_unchanged_in_both_formats() {
    for (name, dts) in [
        ("scene", include_str!("../src/scene.d.ts")),
        ("kit", include_str!("../src/kit.d.ts")),
    ] {
        let text = stdout(&["schema", name]);
        assert_eq!(text, stdout(&["--json", "schema", name]), "{name}");
        assert_eq!(text.trim_end(), dts.trim_end(), "{name}");
    }
}

fn style_project() -> tempfile::TempDir {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("styles/ink");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("tokens.css"), ":root { --color-ink: #111; }").unwrap();
    std::fs::write(dir.join("STYLE.md"), "Ink on paper.\n").unwrap();
    tmp
}

#[test]
fn docs_author_includes_the_named_style_and_defaults_to_paper() {
    let doc = stdout(&["docs", "author"]);
    assert!(doc.contains("export function page") && doc.contains("# paper"));
    assert_eq!(doc, stdout(&["docs", "author", "paper"]));
    assert!(stdout(&["docs"]).contains("author"));

    let tmp = style_project();
    let author = |name: &str| {
        common::esker()
            .args(["docs", "author", name])
            .current_dir(tmp.path())
            .output()
            .unwrap()
    };
    let ink = author("ink");
    assert!(ink.status.success(), "{ink:?}");
    let ink = String::from_utf8(ink.stdout).unwrap();
    assert!(ink.contains("Ink on paper.") && !ink.contains("# paper"));
    let nope = author("nope");
    assert_eq!(nope.status.code(), Some(2));
    let err = String::from_utf8_lossy(&nope.stderr);
    assert!(err.contains("nope") && err.contains("ink"), "{err}");
}

#[test]
fn docs_style_prints_the_format_and_lists_in_the_index() {
    let doc = stdout(&["docs", "style"]);
    for w in [
        "tokens.css",
        "STYLE.md",
        "--color-*",
        "--fill-*",
        "--font-*",
        "--stroke",
        "--space-*",
    ] {
        assert!(doc.contains(w), "{w}");
    }
    assert!(stdout(&["docs"]).contains("style"));
}

#[test]
fn docs_style_name_prints_only_that_styles_style_md() {
    let tmp = style_project();
    let out = common::esker()
        .args(["docs", "style", "ink"])
        .current_dir(tmp.path())
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
    assert_eq!(String::from_utf8(out.stdout).unwrap(), "Ink on paper.\n");
}

#[test]
fn docs_style_unknown_name_lists_the_available_styles() {
    let tmp = style_project();
    let out = common::esker()
        .args(["docs", "style", "nope"])
        .current_dir(tmp.path())
        .output()
        .unwrap();
    assert!(!out.status.success());
    let err =
        String::from_utf8_lossy(&out.stderr).into_owned() + &String::from_utf8_lossy(&out.stdout);
    assert!(err.contains("nope") && err.contains("ink"), "{err}");
}

#[test]
fn docs_shapes_lists_presets_and_project_shapes_with_params() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir(dir.path().join("shapes")).unwrap();
    std::fs::write(
        dir.path().join("shapes/dot.svg"),
        "<!-- params: r=5 tint=red --><circle r=\"{{r}}\" fill=\"{{tint}}\"/>",
    )
    .unwrap();
    let out = common::esker()
        .args(["docs", "shapes"])
        .current_dir(dir.path())
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
    let text = String::from_utf8(out.stdout).unwrap();
    assert!(text.contains("labelled-box (preset): w [240]"), "{text}");
    assert!(text.contains("dot (project): r [5], tint [red]"), "{text}");
    assert!(stdout(&["docs"]).contains("shapes"));
}
