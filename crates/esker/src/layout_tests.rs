//! Layout tests that need no browser: sample times, merging, text output and planning.
use super::*;
use std::collections::BTreeMap;

fn cues(pairs: &[(&str, Ms)]) -> BTreeMap<String, Ms> {
    pairs.iter().map(|(k, v)| (k.to_string(), *v)).collect()
}

#[test]
fn samples_are_start_cues_midpoint_and_last_frame_sorted() {
    // 30 fps: the last frame of a 3000 ms scene starts at 2967 ms.
    let t = sample_times(&cues(&[("b", 2000), ("a", 500)]), 3000, 30);
    assert_eq!(t, vec![0, 500, 1500, 2000, 2967]);
}

#[test]
fn samples_drop_repeats_and_clamp_late_cues() {
    // A cue at 0, one on the midpoint and one past the end all fold into existing samples.
    let t = sample_times(&cues(&[("a", 0), ("b", 1500), ("c", 9000)]), 3000, 30);
    assert_eq!(t, vec![0, 1500, 2967]);
}

#[test]
fn a_scene_with_no_cues_has_three_samples() {
    assert_eq!(sample_times(&BTreeMap::new(), 1200, 30), vec![0, 600, 1167]);
}

fn raw(kind: &str, sel: &[&str], area: f64) -> RawFinding {
    RawFinding {
        kind: kind.into(),
        selectors: sel.iter().map(|s| s.to_string()).collect(),
        rects: sel
            .iter()
            .map(|_| LayoutRect {
                x: 1.0,
                y: 2.0,
                w: 3.0,
                h: 4.0,
            })
            .collect(),
        overlap_area: area,
    }
}

#[test]
fn the_same_finding_at_several_times_is_one_finding_with_all_times() {
    let merged = merge(
        "s",
        vec![
            (0, vec![raw("off-canvas", &["#a"], 10.0)]),
            (
                500,
                vec![
                    raw("off-canvas", &["#a"], 99.0),
                    raw("text-text", &["#b", "#c"], 5.0),
                ],
            ),
            (900, vec![raw("off-canvas", &["#a"], 10.0)]),
        ],
    );
    let found: Vec<_> = merged.iter().map(|(_, f)| f).collect();
    assert_eq!(found.len(), 2);
    assert_eq!(found[0].kind, "off-canvas");
    assert_eq!(found[0].times_ms, vec![0, 500, 900]);
    assert_eq!(found[0].overlap_area, 10.0, "keeps the first sighting");
    assert_eq!(found[1].kind, "text-text");
    assert_eq!(found[1].times_ms, vec![500]);
}

#[test]
fn findings_are_ordered_by_first_time_then_kind_then_selectors() {
    let merged = merge(
        "s",
        vec![
            (
                0,
                vec![
                    raw("text-text", &["#z", "#y"], 1.0),
                    raw("off-canvas", &["#b"], 1.0),
                    raw("off-canvas", &["#a"], 1.0),
                ],
            ),
            (100, vec![raw("clipped-text", &["#c"], 1.0)]),
        ],
    );
    let order: Vec<String> = merged
        .iter()
        .map(|(_, f)| format!("{} {}", f.kind, f.selectors.join(",")))
        .collect();
    assert_eq!(
        order,
        [
            "off-canvas #a",
            "off-canvas #b",
            "text-text #z,#y",
            "clipped-text #c"
        ]
    );
}

#[test]
fn text_output_has_scene_times_selectors_rects_and_area() {
    let out = LayoutOutput {
        findings: merge(
            "click",
            vec![
                (0, vec![raw("text-media", &["#a", "rect#button"], 336.0)]),
                (800, vec![raw("text-media", &["#a", "rect#button"], 336.0)]),
            ],
        )
        .into_iter()
        .map(|(_, f)| f)
        .collect(),
        covered: vec![],
        allowed: vec![],
        scenes: 1,
        sampled: 2,
        min_area: 100.0,
    };
    assert_eq!(
        format_text(&out),
        "click@0,800ms  text-media  #a [1,2 3x4] vs rect#button [1,2 3x4]  area=336\n"
    );
}

fn covered_entry() -> Vec<LayoutFinding> {
    merge("s", vec![(0, vec![raw("text-text", &["#a", "#b"], 5.0)])])
        .into_iter()
        .map(|(_, f)| f)
        .collect()
}

#[test]
fn covered_entries_follow_the_findings_behind_a_prefix() {
    let out = LayoutOutput {
        findings: merge("s", vec![(0, vec![raw("off-canvas", &["#e"], 9.0)])])
            .into_iter()
            .map(|(_, f)| f)
            .collect(),
        covered: covered_entry(),
        allowed: vec![],
        scenes: 1,
        sampled: 1,
        min_area: 100.0,
    };
    assert_eq!(
        format_text(&out),
        "s@0ms  off-canvas  #e [1,2 3x4]  area=9\ncovered  s@0ms  text-text  #a [1,2 3x4] vs #b [1,2 3x4]  area=5\n"
    );
}

#[test]
fn the_ok_line_counts_covered_entries_only_when_there_are_some() {
    let out = LayoutOutput {
        findings: vec![],
        covered: covered_entry(),
        allowed: vec![],
        scenes: 1,
        sampled: 3,
        min_area: 100.0,
    };
    assert_eq!(
        format_text(&out),
        "layout: ok - 1 scenes, 3 samples, 1 covered\ncovered  s@0ms  text-text  #a [1,2 3x4] vs #b [1,2 3x4]  area=5\n"
    );
}

#[test]
fn a_clean_run_prints_the_ok_line() {
    let out = LayoutOutput {
        findings: vec![],
        covered: vec![],
        allowed: vec![],
        scenes: 2,
        sampled: 7,
        min_area: 100.0,
    };
    assert_eq!(format_text(&out), "layout: ok - 2 scenes, 7 samples\n");
}

fn fixture() -> (std::path::PathBuf, Video) {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/layout-overlap");
    let video = Video::load(&dir).unwrap();
    (dir, video)
}

#[test]
fn plan_uses_the_marks_of_each_scene_and_can_pick_one_scene() {
    let (dir, video) = fixture();
    let all = plan(&video, &dir, None, DEFAULT_MIN_AREA).unwrap();
    let times: Vec<(&str, &[Ms])> = all
        .scenes
        .iter()
        .map(|s| (s.id.as_str(), s.times.as_slice()))
        .collect();
    assert_eq!(
        times,
        [
            ("over", &[0, 300, 700, 1367][..]),
            ("clean", &[0, 700, 1367][..]),
            ("covered", &[0, 700, 1367][..]),
            ("see-through", &[0, 700, 1367][..]),
            ("partial", &[0, 700, 1367][..]),
            ("text-over-text", &[0, 700, 1367][..]),
            ("clipped-shape", &[0, 700, 1367][..]),
            ("shape-edge", &[0, 700, 1367][..]),
            ("shape-over-text", &[0, 700, 1367][..]),
            ("label-on-box", &[0, 700, 1367][..]),
            ("gradient-over-text", &[0, 700, 1367][..]),
            ("stroke-over-text", &[0, 700, 1367][..]),
            ("stroke-clean", &[0, 700, 1367][..]),
            ("spill", &[0, 700, 1367][..]),
            ("spill-clean", &[0, 700, 1367][..]),
            ("small", &[0, 700, 1367][..]),
            ("small-ok", &[0, 700, 1367][..]),
            ("contrast", &[0, 700, 1367][..]),
            ("contrast-ok", &[0, 700, 1367][..])
        ]
    );
    let one = plan(&video, &dir, Some("clean"), DEFAULT_MIN_AREA).unwrap();
    assert_eq!(one.scenes.len(), 1);
}

#[test]
fn plan_rejects_an_unknown_scene_and_a_bad_threshold() {
    let (dir, video) = fixture();
    let e = plan(&video, &dir, Some("nope"), 100.0).err().unwrap();
    let e = e.to_string();
    assert!(e.contains("over") && e.contains("clean"), "{e}");
    assert!(plan(&video, &dir, None, -1.0).is_err());
    assert!(plan(&video, &dir, None, f64::NAN).is_err());
}

#[test]
fn split_allowed_moves_overlap_kinds_and_keeps_legibility_kinds() {
    let merged = merge(
        "s",
        vec![(
            0,
            vec![
                raw("text-text", &["#a", "#b"], 5.0),
                raw("small-text", &["#c"], 5.0),
                raw("off-canvas", &["#d"], 5.0),
                raw("low-contrast", &["#e"], 5.0),
                raw("clipped-text", &["#f"], 5.0),
                raw("clipped-shape", &["#g"], 5.0),
                raw("text-media", &["#h", "#i"], 5.0),
                raw("stroke-text", &["#j", "#k"], 5.0),
                raw("overflowing-text", &["#l"], 5.0),
            ],
        )],
    );
    let (ok, rest) = split_allowed(merged);
    let kinds = |l: &[(Ms, LayoutFinding)]| -> Vec<String> {
        l.iter().map(|(_, f)| f.kind.clone()).collect()
    };
    assert_eq!(
        kinds(&ok),
        [
            "off-canvas",
            "overflowing-text",
            "stroke-text",
            "text-media",
            "text-text"
        ]
    );
    assert_eq!(
        kinds(&rest),
        [
            "clipped-shape",
            "clipped-text",
            "low-contrast",
            "small-text"
        ]
    );
}

#[test]
fn allowed_entries_follow_covered_behind_a_prefix_and_are_counted_in_the_ok_line() {
    let out = LayoutOutput {
        findings: vec![],
        covered: vec![],
        allowed: covered_entry(),
        scenes: 1,
        sampled: 3,
        min_area: 100.0,
    };
    assert_eq!(
        format_text(&out),
        "layout: ok - 1 scenes, 3 samples, 1 allowed\nallowed  s@0ms  text-text  #a [1,2 3x4] vs #b [1,2 3x4]  area=5\n"
    );
}
