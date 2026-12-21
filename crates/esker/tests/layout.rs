#![allow(
    clippy::disallowed_methods,
    clippy::disallowed_macros,
    reason = "tests gate on ESKER_BROWSER/ffmpeg from the environment and report skips on stderr; there is no adapter in test code"
)]
//! Runs `esker layout` on the layout-overlap fixture. Cases that need a browser are skipped
//! with a message when ESKER_BROWSER is not set.
mod common;

use serde_json::Value;
use std::path::{Path, PathBuf};
use std::process::Output;

fn fixture() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/layout-overlap")
}

fn layout(args: &[&str]) -> Output {
    common::esker()
        .arg("layout")
        .arg(fixture())
        .args(args)
        .output()
        .unwrap()
}

fn has_browser() -> bool {
    let ok = std::env::var_os("ESKER_BROWSER").is_some_and(|v| !v.is_empty());
    if !ok {
        eprintln!("ESKER_BROWSER missing: skipping layout browser test");
    }
    ok
}

fn findings(args: &[&str]) -> (Option<i32>, Vec<Value>) {
    let mut a = vec!["--json"];
    a.extend_from_slice(args);
    let o = common::esker()
        .args(&a[..1])
        .arg("layout")
        .arg(fixture())
        .args(&a[1..])
        .output()
        .unwrap();
    let v: Value = serde_json::from_slice(&o.stdout).unwrap_or_else(|e| panic!("{e}: {o:?}"));
    (o.status.code(), v["findings"].as_array().unwrap().clone())
}

fn kinds_and_ids(f: &[Value]) -> Vec<String> {
    f.iter()
        .map(|f| {
            let sels: Vec<&str> = f["selectors"]
                .as_array()
                .unwrap()
                .iter()
                .map(|s| s.as_str().unwrap().rsplit(">>> ").next().unwrap())
                .collect();
            format!("{} {}", f["kind"].as_str().unwrap(), sels.join(" | "))
        })
        .collect()
}

#[test]
fn the_known_problems_are_found_and_the_rest_is_not() {
    if !has_browser() {
        return;
    }
    let (code, f) = findings(&["--scene", "over"]);
    assert_eq!(code, Some(1));
    assert_eq!(
        kinds_and_ids(&f),
        [
            "clipped-text div#clip",
            "off-canvas div#edge",
            "text-media p#cap | img#pic"
        ]
    );
    let off = &f[1];
    assert_eq!(off["scene"], "over");
    assert_eq!(off["overlap_area"], 12000.0);
    assert_eq!(off["times_ms"], serde_json::json!([0, 300, 700, 1367]));
    assert_eq!(off["rects"][0]["x"], 1200.0);
}

#[test]
fn a_shape_cut_by_a_clipping_svg_is_found_and_the_default_overflow_is_clean() {
    if !has_browser() {
        return;
    }
    let (code, f) = findings(&["--scene", "clipped-shape"]);
    assert_eq!(code, Some(1));
    assert_eq!(kinds_and_ids(&f), ["clipped-shape svg > rect#edge | svg"]);
    // 8px stroke, half outside on the left: 4 x (150 + 8) of the painted box is lost.
    assert_eq!(f[0]["overlap_area"], 632.0);
    let (code, f) = findings(&["--scene", "shape-edge"]);
    assert_eq!(code, Some(0));
    assert!(f.is_empty(), "{f:?}");
}

#[test]
fn a_clean_scene_exits_zero_with_the_ok_line() {
    if !has_browser() {
        return;
    }
    let o = layout(&["--scene", "clean"]);
    assert_eq!(o.status.code(), Some(0), "{o:?}");
    assert_eq!(
        String::from_utf8_lossy(&o.stdout),
        "layout: ok - 1 scenes, 3 samples\n"
    );
}

#[test]
fn the_opt_out_and_the_speck_are_not_reported_until_the_threshold_drops() {
    if !has_browser() {
        return;
    }
    let (_, f) = findings(&["--scene", "over"]);
    let text = kinds_and_ids(&f).join("\n");
    assert!(
        !text.contains("ok-cap") && !text.contains("img#dot"),
        "{text}"
    );
    // The speck is a real overlap; only the default minimum area hides it. The opt-out stays hidden.
    let (_, f) = findings(&["--scene", "over", "--min-area", "1"]);
    let text = kinds_and_ids(&f).join("\n");
    assert!(text.contains("p#dotlabel | img#dot"), "{text}");
    assert!(
        !text.contains("ok-cap") && !text.contains("ok-pic"),
        "{text}"
    );
}

#[test]
fn a_larger_minimum_area_drops_findings() {
    if !has_browser() {
        return;
    }
    let (_, f) = findings(&["--scene", "over", "--min-area", "7000"]);
    assert_eq!(
        kinds_and_ids(&f),
        ["clipped-text div#clip", "off-canvas div#edge"]
    );
}

#[test]
fn two_runs_give_byte_identical_output() {
    if !has_browser() {
        return;
    }
    for args in [&[][..], &["--json"][..]] {
        let mut a = vec![];
        let mut cmd = common::esker();
        cmd.args(args).arg("layout").arg(fixture());
        a.push(cmd.output().unwrap());
        a.push(cmd.output().unwrap());
        assert_eq!(a[0].status.code(), Some(1));
        assert!(!a[0].stdout.is_empty());
        assert_eq!(a[0].stdout, a[1].stdout, "{args:?}");
    }
}

fn json(args: &[&str]) -> (Option<i32>, Value) {
    let o = common::esker()
        .arg("--json")
        .arg("layout")
        .arg(fixture())
        .args(args)
        .output()
        .unwrap();
    let v: Value = serde_json::from_slice(&o.stdout).unwrap_or_else(|e| panic!("{e}: {o:?}"));
    (o.status.code(), v)
}

#[test]
fn text_hidden_behind_an_opaque_element_is_covered_not_a_finding() {
    if !has_browser() {
        return;
    }
    let (code, v) = json(&["--scene", "covered"]);
    assert_eq!(code, Some(0));
    assert!(v["findings"].as_array().unwrap().is_empty(), "{v}");
    assert_eq!(
        kinds_and_ids(v["covered"].as_array().unwrap()),
        [
            "text-media svg > text#one | svg > rect",
            "text-media svg > text#zero | svg > rect",
            "text-text p#cover | p#hidden",
            "text-text svg > text#one | svg > text#zero"
        ]
    );
    assert_eq!(v["covered"][0]["scene"], "covered");
    // An opaque svg shape painted after svg text covers it, like any other opaque element.

    let o = layout(&["--scene", "covered"]);
    assert_eq!(o.status.code(), Some(0));
    let text = String::from_utf8_lossy(&o.stdout);
    assert!(
        text.starts_with("layout: ok - 1 scenes, 3 samples, 4 covered\n"),
        "{text}"
    );
    assert!(
        text.lines()
            .any(|l| l.starts_with("covered  covered@0,700,1367ms  text-text  ")),
        "{text}"
    );
}

#[test]
fn a_see_through_or_partial_cover_is_still_a_finding() {
    if !has_browser() {
        return;
    }
    for (scene, first) in [
        ("see-through", "text-text p#glass | p#under"),
        ("partial", "text-text p#small | p#under"),
    ] {
        let (code, v) = json(&["--scene", scene]);
        assert_eq!(code, Some(1), "{scene}");
        assert!(v["covered"].as_array().unwrap().is_empty(), "{scene}: {v}");
        assert_eq!(kinds_and_ids(v["findings"].as_array().unwrap())[0], first);
    }
}

#[test]
fn svg_text_inside_larger_svg_text_is_a_finding_not_covered() {
    if !has_browser() {
        return;
    }
    let (code, v) = json(&["--scene", "text-over-text"]);
    assert_eq!(code, Some(1), "{v}");
    assert!(v["covered"].as_array().unwrap().is_empty(), "{v}");
    assert_eq!(
        kinds_and_ids(v["findings"].as_array().unwrap())[0],
        "text-text svg > text#a | svg > text#b"
    );
}

#[test]
fn a_shape_painted_over_text_in_one_svg_is_found_and_the_other_arrangements_are_clean() {
    if !has_browser() {
        return;
    }
    let (code, v) = json(&["--scene", "shape-over-text"]);
    assert_eq!(code, Some(1), "{v}");
    assert!(v["covered"].as_array().unwrap().is_empty(), "{v}");
    assert_eq!(
        kinds_and_ids(v["findings"].as_array().unwrap()),
        ["text-media svg > text#label | svg > circle#x"]
    );
    let (code, v) = json(&["--scene", "label-on-box"]);
    assert_eq!(code, Some(0), "{v}");
    assert!(v["findings"].as_array().unwrap().is_empty(), "{v}");
    assert!(v["covered"].as_array().unwrap().is_empty(), "{v}");
}

#[test]
fn a_stroke_crossing_text_is_found_and_outlines_around_labels_are_not() {
    if !has_browser() {
        return;
    }
    let (code, v) = json(&["--scene", "stroke-over-text"]);
    assert_eq!(code, Some(1), "{v}");
    assert!(v["covered"].as_array().unwrap().is_empty(), "{v}");
    assert_eq!(
        kinds_and_ids(v["findings"].as_array().unwrap()),
        [
            "stroke-text p#framed | div#frame",
            "stroke-text p#html | svg#layer > line#cross",
            "stroke-text svg#main > text#after-label | svg#main > rect#after",
            "stroke-text svg#main > text#before-label | svg#main > rect#before",
            "stroke-text svg#main > text#ruled | svg#main > line#rule",
            "stroke-text svg#main > text#snowed | svg#main > path#flake",
        ]
    );
    let (code, v) = json(&["--scene", "stroke-clean", "--min-area", "0"]);
    assert_eq!(code, Some(0), "{v}");
    assert!(v["findings"].as_array().unwrap().is_empty(), "{v}");
    assert!(v["covered"].as_array().unwrap().is_empty(), "{v}");
}

#[test]
fn text_spilling_out_of_its_box_is_found_and_text_that_fits_is_not() {
    if !has_browser() {
        return;
    }
    let (code, v) = json(&["--scene", "spill"]);
    assert_eq!(code, Some(1), "{v}");
    assert_eq!(
        kinds_and_ids(v["findings"].as_array().unwrap()),
        [
            "clipped-text div#scroll",
            "overflowing-text div#short",
            "overflowing-text pre#code",
            "overflowing-text svg:nth-of-type(1) > text#long | svg:nth-of-type(1) > rect#bar",
            // The text centre lies outside the rect, so only the text anchor finds the box.
            "overflowing-text svg:nth-of-type(2) > text#far | svg:nth-of-type(2) > rect#farbox",
            "overflowing-text svg:nth-of-type(3) > text#endtext | svg:nth-of-type(3) > rect#endbox",
        ]
    );
    let (code, v) = json(&["--scene", "spill-clean"]);
    assert_eq!(code, Some(0), "{v}");
    assert!(v["findings"].as_array().unwrap().is_empty(), "{v}");
}

#[test]
fn text_drawn_below_24px_is_small_text_and_data_overlap_ok_silences_it() {
    if !has_browser() {
        return;
    }
    let (code, v) = json(&["--scene", "small"]);
    assert_eq!(code, Some(1), "{v}");
    assert_eq!(
        kinds_and_ids(v["findings"].as_array().unwrap()),
        [
            "small-text div#css",
            "small-text div#tf",
            "small-text svg#vb > text",
        ]
    );
    let (code, v) = json(&["--scene", "small-ok"]);
    assert_eq!(code, Some(0), "{v}");
    assert!(v["findings"].as_array().unwrap().is_empty(), "{v}");
}

#[test]
fn low_contrast_text_is_found_and_unresolved_backgrounds_and_the_opt_out_are_not() {
    if !has_browser() {
        return;
    }
    let (code, v) = json(&["--scene", "contrast"]);
    assert_eq!(code, Some(1), "{v}");
    assert_eq!(
        kinds_and_ids(v["findings"].as_array().unwrap()),
        [
            "low-contrast div#bold",
            "low-contrast div#large",
            "low-contrast div#layered > div",
            "low-contrast div#normal",
            "low-contrast svg#s > text",
            "small-text div#bold",
            "small-text div#normal",
        ]
    );
    let (code, v) = json(&["--scene", "contrast-ok"]);
    assert_eq!(code, Some(0), "{v}");
    assert!(v["findings"].as_array().unwrap().is_empty(), "{v}");
}

#[test]
fn a_gradient_filled_shape_painted_over_text_is_found() {
    if !has_browser() {
        return;
    }
    let (code, v) = json(&["--scene", "gradient-over-text"]);
    assert_eq!(code, Some(1), "{v}");
    assert!(v["covered"].as_array().unwrap().is_empty(), "{v}");
    assert_eq!(
        kinds_and_ids(v["findings"].as_array().unwrap()),
        ["text-media svg > text#label | svg > rect#x"]
    );
}

#[test]
fn covered_output_is_byte_identical_across_runs() {
    if !has_browser() {
        return;
    }
    for args in [&[][..], &["--json"][..]] {
        let run = || {
            common::esker()
                .args(args)
                .arg("layout")
                .arg(fixture())
                .args(["--scene", "covered"])
                .output()
                .unwrap()
        };
        let (a, b) = (run(), run());
        assert_eq!(a.status.code(), Some(0));
        assert!(!a.stdout.is_empty());
        assert_eq!(a.stdout, b.stdout, "{args:?}");
    }
}

#[test]
fn text_output_names_scene_time_selectors_and_area() {
    if !has_browser() {
        return;
    }
    let o = layout(&["--scene", "over"]);
    let text = String::from_utf8_lossy(&o.stdout);
    assert!(
        text.lines()
            .any(|l| l.starts_with("over@0,300,700,1367ms  off-canvas  ")
                && l.contains("div#edge [1200,500 200x100]")
                && l.ends_with("area=12000")),
        "{text}"
    );
}

#[test]
fn an_unknown_scene_is_not_found_and_names_the_known_ones() {
    let o = layout(&["--scene", "nope"]);
    assert_eq!(o.status.code(), Some(3), "{o:?}");
    let err = String::from_utf8_lossy(&o.stderr);
    assert!(err.contains("over") && err.contains("clean"), "{err}");
}

#[test]
fn a_project_that_cannot_load_is_invalid_exit_four() {
    let tmp = tempfile::tempdir().unwrap();
    let o = common::esker()
        .arg("layout")
        .arg(tmp.path())
        .output()
        .unwrap();
    assert_eq!(o.status.code(), Some(4), "{o:?}");
}

#[test]
fn no_browser_is_unavailable_exit_six() {
    let o = common::esker()
        .arg("layout")
        .arg(fixture())
        .env("ESKER_BROWSER", "/nonexistent/browser")
        .output()
        .unwrap();
    assert_eq!(o.status.code(), Some(6), "{o:?}");
}

#[test]
fn schema_and_docs_topics_exist() {
    let schema = common::esker().args(["schema", "layout"]).output().unwrap();
    assert_eq!(schema.status.code(), Some(0));
    let v: Value = serde_json::from_slice(&schema.stdout).unwrap();
    assert!(v["properties"]["findings"].is_object());
    assert!(v["properties"]["covered"].is_object());
    let docs = common::esker().args(["docs", "layout"]).output().unwrap();
    assert_eq!(docs.status.code(), Some(0));
    assert!(String::from_utf8_lossy(&docs.stdout).contains("data-overlap-ok"));
}

/// Pairs of stacked lines in the paper fonts, each pair in its own column, `spacing` x the font
/// size apart. The upper line has descenders over the lower line's ascenders and accented capital.
fn spaced_lines_scene(spacing: f64) -> String {
    let svg: String = [
        ("title", 120.0, 0),
        ("heading", 72.0, 660),
        ("body", 36.0, 1060),
    ]
    .iter()
    .map(|(role, size, x)| {
        let second = 200.0 + size * spacing;
        format!(
            r#"<text class="{role}" id="{role}-a" x="{x}" y="200">gypsy quay</text>
               <text class="{role}" id="{role}-b" x="{x}" y="{second}">\u00c1 bold kid</text>"#
        )
    })
    .collect();
    format!(
        r#"import type {{ SceneModule }} from "../../scene";

const scene: SceneModule = {{
  mount(root) {{
    root.innerHTML = `
      <style>
        svg {{ position: absolute; inset: 0; fill: var(--color-fg) }}
        .title {{ font: 700 var(--size-title) var(--font-display) }}
        .heading {{ font: 700 var(--size-heading) var(--font-display) }}
        .body, div {{ font: 400 var(--size-body) var(--font-body) }}
        div {{ position: absolute; left: 100px; line-height: {spacing};
              color: var(--color-fg) }}
      </style>
      <svg width="1280" height="720" viewBox="0 0 1280 720">{svg}</svg>
      <div id="html-a" style="top: 500px">gypsy quay</div>
      <div id="html-b" style="top: calc(500px + {spacing} * var(--size-body))">\u00c1 bold kid</div>`;
  }},
}};

export default scene;
"#
    )
}

#[test]
fn normally_spaced_lines_are_clean_and_colliding_lines_are_found() {
    if !has_browser() {
        return;
    }
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("proj");
    let o = common::esker().arg("init").arg(&dir).output().unwrap();
    assert_eq!(o.status.code(), Some(0), "{o:?}");
    let config = std::fs::read_to_string(dir.join("video.toml")).unwrap();
    let run = |spacing: f64| {
        std::fs::write(
            dir.join("scenes/intro/scene.ts"),
            spaced_lines_scene(spacing),
        )
        .unwrap();
        let o = common::esker()
            .args(["--json", "layout"])
            .arg(&dir)
            .args(["--scene", "intro"])
            .output()
            .unwrap();
        let v: Value = serde_json::from_slice(&o.stdout).unwrap_or_else(|e| panic!("{e}: {o:?}"));
        (o.status.code(), v)
    };
    for density in ["", "density = \"compact\"\n"] {
        std::fs::write(dir.join("video.toml"), format!("{density}{config}")).unwrap();
        let (code, v) = run(1.2);
        assert_eq!(code, Some(0), "{density}{v}");
        assert!(v["findings"].as_array().unwrap().is_empty(), "{density}{v}");
        let (code, v) = run(0.6);
        assert_eq!(code, Some(1), "{density}{v}");
        assert_eq!(
            kinds_and_ids(v["findings"].as_array().unwrap()),
            [
                "text-text div#html-a | div#html-b",
                "text-text svg > text#body-a | svg > text#body-b",
                "text-text svg > text#heading-a | svg > text#heading-b",
                "text-text svg > text#title-a | svg > text#title-b",
            ],
            "{density}"
        );
    }
}

/// The sample scenes `esker init` writes (paper style) have no findings (no text under 24px, no
/// low contrast), in either density.
#[test]
fn the_init_sample_scenes_have_no_findings_at_either_density() {
    if !has_browser() {
        return;
    }
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("proj");
    let o = common::esker().arg("init").arg(&dir).output().unwrap();
    assert_eq!(o.status.code(), Some(0), "{o:?}");
    let config = std::fs::read_to_string(dir.join("video.toml")).unwrap();
    for density in ["", "density = \"compact\"\n"] {
        std::fs::write(dir.join("video.toml"), format!("{density}{config}")).unwrap();
        let o = common::esker()
            .args(["--json", "layout"])
            .arg(&dir)
            .output()
            .unwrap();
        let v: Value = serde_json::from_slice(&o.stdout).unwrap_or_else(|e| panic!("{e}: {o:?}"));
        assert_eq!(o.status.code(), Some(0), "{density}{v}");
        assert!(v["findings"].as_array().unwrap().is_empty(), "{density}{v}");
    }
}

/// No label of box(), arrow() or connect() is crossed by a line, a vertical or slanting arrow's
/// included, and flow() marks passing under a label are not reported.
#[test]
fn labelled_kit_helpers_are_clean() {
    if !has_browser() {
        return;
    }
    let project = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/kit-helpers");
    let out = common::esker().arg("layout").arg(project).output().unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stdout)
    );
}

fn bleed_json(args: &[&str]) -> (Option<i32>, Value, String) {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/layout-bleed");
    let o = common::esker()
        .arg("--json")
        .arg("layout")
        .arg(&dir)
        .args(args)
        .output()
        .unwrap();
    let v: Value = serde_json::from_slice(&o.stdout).unwrap_or_else(|e| panic!("{e}: {o:?}"));
    let text = common::esker()
        .arg("layout")
        .arg(&dir)
        .args(args)
        .output()
        .unwrap();
    (
        o.status.code(),
        v,
        String::from_utf8_lossy(&text.stdout).into_owned(),
    )
}

#[test]
fn allow_bleed_lists_overlaps_as_allowed_and_keeps_the_legibility_findings() {
    if !has_browser() {
        return;
    }
    let (code, v, text) = bleed_json(&["--scene", "bleed"]);
    assert_eq!(code, Some(1), "{v}");
    assert_eq!(
        kinds_and_ids(v["findings"].as_array().unwrap()),
        ["low-contrast div#grey", "small-text div#tiny"]
    );
    assert_eq!(
        kinds_and_ids(v["allowed"].as_array().unwrap()),
        ["off-canvas div#edge", "text-text div#a | div#b"]
    );
    assert!(
        text.lines()
            .any(|l| l.starts_with("allowed  bleed@") && l.contains("off-canvas")),
        "{text}"
    );
}

#[test]
fn a_scene_with_only_allowed_overlaps_passes_and_the_ok_line_counts_them() {
    if !has_browser() {
        return;
    }
    let (code, v, text) = bleed_json(&["--scene", "spectacle"]);
    assert_eq!(code, Some(0), "{v}");
    assert!(v["findings"].as_array().unwrap().is_empty(), "{v}");
    assert_eq!(v["allowed"].as_array().unwrap().len(), 2, "{v}");
    assert!(
        text.starts_with("layout: ok - 1 scenes, 3 samples, 2 allowed\n"),
        "{text}"
    );
}

#[test]
fn the_same_scene_without_allow_bleed_reports_everything_as_findings() {
    if !has_browser() {
        return;
    }
    let (code, v, _) = bleed_json(&["--scene", "plain"]);
    assert_eq!(code, Some(1), "{v}");
    assert_eq!(
        kinds_and_ids(v["findings"].as_array().unwrap()),
        [
            "low-contrast div#grey",
            "off-canvas div#edge",
            "small-text div#tiny",
            "text-text div#a | div#b",
        ]
    );
    assert!(v["allowed"].as_array().unwrap().is_empty(), "{v}");
}

/// A silent four-bar scene at 120 bpm (downbeats at 2000, 4000 and 6000 ms) whose two captions
/// collide only from 5800 to 6200 ms: away from the start, the midpoint and the last frame.
const DOWNBEAT_SCENE: &str = r##"export default {
  mount(root: ShadowRoot, scene: any) {
    root.innerHTML = `
      <style>p { position: absolute; margin: 0; left: 200px; font: 40px sans-serif; color: #fff }</style>
      <p id="under" style="top:200px">First caption</p>
      <p id="over" style="top:200px">Second caption</p>`;
    const over = root.querySelector<HTMLElement>("#over")!;
    scene.onSeek((t: number) => {
      over.style.top = t >= 5800 && t <= 6200 ? "200px" : "400px";
    });
  },
};
"##;

#[test]
fn an_overlap_seen_only_on_a_bar_downbeat_is_found_and_the_sheet_has_the_same_times() {
    if !has_browser() {
        return;
    }
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    let toml = "schema = 1\ntitle = \"Beats\"\nsize = [1280, 720]\nfps = 30\n\n\
        [beats]\nbpm = 120\n\n[[scene]]\nid = \"bars\"\nduration = \"4 bars\"\n";
    std::fs::write(dir.join("video.toml"), toml).unwrap();
    let scene = dir.join("scenes/bars");
    std::fs::create_dir_all(&scene).unwrap();
    std::fs::copy(
        fixture().join("scenes/over/index.html"),
        scene.join("index.html"),
    )
    .unwrap();
    std::fs::write(scene.join("scene.ts"), DOWNBEAT_SCENE).unwrap();

    let run = |args: &[&str]| -> Value {
        let o = common::esker()
            .arg("--json")
            .args(args)
            .arg(dir)
            .output()
            .unwrap();
        serde_json::from_slice(&o.stdout).unwrap_or_else(|e| panic!("{e}: {o:?}"))
    };
    let layout = run(&["layout"]);
    let found = layout["findings"].as_array().unwrap();
    assert_eq!(kinds_and_ids(found), ["text-text p#over | p#under"]);
    assert_eq!(found[0]["times_ms"], serde_json::json!([6000]));

    let sheet = run(&["still", "--sheet", "--dir"]);
    let at: Vec<u64> = sheet["frames"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| f["at_ms"].as_u64().unwrap())
        .collect();
    assert_eq!(at, [0, 2000, 4000, 6000, 7967]);
    assert_eq!(layout["sampled"], at.len());
}
