//! Tests for the effect kit: one fixture per effect (frame hashes must be stable and
//! the frames must differ), the `build` effect's draw-then-fill behaviour read from
//! computed styles, and a check that kit.d.ts declares every export of kit.ts.

use crate::runtime_tests::{SIZE, browser, check_seek_is_order_independent, fixture};
use crate::stage::Stage;

macro_rules! row {
    ($test:ident, $dir:literal, $distinct:expr) => {
        #[tokio::test]
        async fn $test() {
            check_seek_is_order_independent(&fixture($dir), $distinct).await;
        }
    };
}

// at=250, duration=1000 in every fixture: 0 is before the effect, 500 and 1000 are
// mid-effect and 1500 is after it, so each effect should give four distinct frames.
row!(kit_build, "kit-build", 4);
row!(kit_draw, "kit-draw", 4);
row!(kit_draw_arrow, "kit-draw-arrow", 4);
row!(kit_reveal_content, "kit-reveal-content", 4);
row!(kit_swing, "kit-swing", 4);
row!(kit_rise, "kit-rise", 4);
row!(kit_pop, "kit-pop", 4);
row!(kit_fade, "kit-fade", 4);
row!(kit_mark, "kit-mark", 4);
row!(kit_count, "kit-count", 4);
row!(kit_dim, "kit-dim", 4);
row!(kit_flow, "kit-flow", 4);
row!(shape_basic, "shape-basic", 4);
row!(shape_node, "shape-node", 4);
row!(shape_cells, "shape-cells", 4);
row!(shape_cog, "shape-cog", 4);
row!(shape_lock_key, "shape-lock-key", 4);
row!(shape_card, "shape-card", 4);
row!(shape_cable, "shape-cable", 4);
// kit-fadeout passes at: "250ms", so this also covers a string `at` resolved through scene.at.
row!(kit_fadeout, "kit-fadeout", 4);
row!(kit_sequence, "kit-sequence", 4);

/// Reads "dashoffset,fillopacity" of the first shape (the circle) at time `ms`.
async fn circle_state(stage: &Stage, ms: f64) -> (f64, f64) {
    stage.seek(ms).await.unwrap();
    let s = stage
        .eval_string(
            "(() => { const c = document.getElementById('scene-root').shadowRoot.querySelector('circle'); \
             const s = getComputedStyle(c); return parseFloat(s.strokeDashoffset) + ',' + parseFloat(s.fillOpacity); })()",
        )
        .await
        .unwrap();
    let (a, b) = s.split_once(',').unwrap();
    (a.parse().unwrap(), b.parse().unwrap())
}

#[tokio::test]
async fn build_draws_the_outline_then_fills() {
    let Some(path) = browser() else { return };
    let stage = Stage::launch(&path, &fixture("kit-build"), SIZE)
        .await
        .unwrap();
    // at=250, duration=1000: outline from 250 to 850, fill from 850 to 1250.
    assert_eq!(
        circle_state(&stage, 0.0).await,
        (1.0, 0.0),
        "hidden before at"
    );
    let (off, fill) = circle_state(&stage, 550.0).await;
    assert!(off > 0.0 && off < 1.0, "outline partly drawn, offset {off}");
    assert_eq!(fill, 0.0, "fill waits for the outline");
    let (off, fill) = circle_state(&stage, 1050.0).await;
    assert_eq!(off, 0.0, "outline complete");
    assert!(fill > 0.0 && fill < 1.0, "fill partly in, {fill}");
    assert_eq!(circle_state(&stage, 1500.0).await, (0.0, 1.0), "complete");
    // Seeking back must restore the earlier state: a function of t alone.
    let (off, fill) = circle_state(&stage, 550.0).await;
    assert!(off > 0.0 && off < 1.0 && fill == 0.0);
    stage.close().await.unwrap();
}

/// The shaft's dashoffset and the opacity of the head and of the label of connect() group `id`
/// at time `ms`.
async fn arrow_state(stage: &Stage, id: &str, ms: f64) -> (f64, f64, f64) {
    stage.seek(ms).await.unwrap();
    let s = stage
        .eval_string(&format!(
            "(() => {{ const [line, head, label] = document.getElementById('scene-root').shadowRoot.getElementById('{id}').children; \
             return [getComputedStyle(line).strokeDashoffset, getComputedStyle(head).opacity, getComputedStyle(label).opacity].map(parseFloat).join(',') }})()"
        ))
        .await
        .unwrap();
    let v: Vec<f64> = s.split(',').map(|n| n.parse().unwrap()).collect();
    (v[0], v[1], v[2])
}

#[tokio::test]
async fn draw_and_build_reveal_a_connect_arrow_shaft_first() {
    let Some(path) = browser() else { return };
    let stage = Stage::launch(&path, &fixture("kit-draw-arrow"), SIZE)
        .await
        .unwrap();
    // at=250, duration=1000: shaft from 250 to 1050, head and label from 1050 to 1250.
    // "wrapped" is drawn through the <g> around it.
    // "markup" is an arrow() string, the others are connect() arrows.
    for id in ["drawn", "built", "wrapped", "markup"] {
        // Opacity 0 hides the head's fill and its outline.
        assert_eq!(
            arrow_state(&stage, id, 0.0).await,
            (1.0, 0.0, 0.0),
            "{id}: hidden before at"
        );
        let (off, head, label) = arrow_state(&stage, id, 650.0).await;
        assert!(off > 0.0 && off < 1.0, "{id}: shaft partly drawn, {off}");
        assert_eq!((head, label), (0.0, 0.0), "{id}: head waits for the shaft");
        let (off, head, _) = arrow_state(&stage, id, 1040.0).await;
        assert!(off > 0.0 && off < 0.05, "{id}: shaft nearly there, {off}");
        assert_eq!(head, 0.0, "{id}: head waits for the shaft");
        let (off, head, _) = arrow_state(&stage, id, 1150.0).await;
        assert_eq!(off, 0.0, "{id}: shaft complete");
        assert!(head > 0.0 && head < 1.0, "{id}: head partly in, {head}");
        assert_eq!(
            arrow_state(&stage, id, 1500.0).await,
            (0.0, 1.0, 1.0),
            "{id}: complete"
        );
        let (off, head, label) = arrow_state(&stage, id, 650.0).await;
        assert!(off > 0.0 && off < 1.0, "{id}: seeking back, {off}");
        assert_eq!((head, label), (0.0, 0.0), "{id}: seeking back");
    }
    stage.close().await.unwrap();
}

/// "visibility,fill-opacity,opacity" of the element `selector` at time `ms`.
async fn paint_state(stage: &Stage, selector: &str, ms: f64) -> (String, f64, f64) {
    stage.seek(ms).await.unwrap();
    let s = stage
        .eval_string(&format!(
            "(() => {{ const s = getComputedStyle(document.getElementById('scene-root').shadowRoot.querySelector('{selector}')); \
             return [s.visibility, s.fillOpacity, s.opacity].join(',') }})()"
        ))
        .await
        .unwrap();
    let v: Vec<&str> = s.split(',').collect();
    (
        v[0].to_string(),
        v[1].parse().unwrap(),
        v[2].parse().unwrap(),
    )
}

#[tokio::test]
async fn draw_and_build_show_nothing_before_at_and_keep_own_opacities() {
    let Some(path) = browser() else { return };
    let stage = Stage::launch(&path, &fixture("kit-reveal-content"), SIZE)
        .await
        .unwrap();
    // Fills, text, images, markers and round-cap dots: the frame is that of an empty page.
    let before = stage.frame_at(0.0).await.unwrap();
    stage
        .eval_string(
            "(() => { for (const g of document.getElementById('scene-root').shadowRoot.querySelectorAll('svg > g')) \
             g.style.display = 'none'; return '' })()",
        )
        .await
        .unwrap();
    assert!(
        before == stage.frame_at(0.0).await.unwrap(),
        "something of the groups shows before at"
    );
    stage
        .eval_string(
            "(() => { for (const g of document.getElementById('scene-root').shadowRoot.querySelectorAll('svg > g')) \
             g.style.display = ''; return '' })()",
        )
        .await
        .unwrap();

    // at=250, duration=1000: draw() fades content in from 1050, build() from 850.
    for (group, waiting, partial) in [("drawn", 1040.0, 1150.0), ("built", 750.0, 1050.0)] {
        let text = format!("#{group} .label");
        let (visibility, fill, _) = paint_state(&stage, &text, waiting).await;
        assert_eq!((visibility.as_str(), fill), ("visible", 0.0), "{group}");
        let (_, fill, _) = paint_state(&stage, &text, partial).await;
        assert!(fill > 0.0 && fill < 1.0, "{group}: text partly in, {fill}");

        // Past the end every element is back at its own values.
        for (selector, fill_opacity, opacity) in [
            (".box", 0.5, 1.0),
            (".label", 1.0, 1.0),
            (".faint", 1.0, 0.7),
            ("image", 1.0, 1.0),
        ] {
            let state = paint_state(&stage, &format!("#{group} {selector}"), 1500.0).await;
            assert_eq!(
                state,
                ("visible".to_string(), fill_opacity, opacity),
                "{group} {selector}"
            );
        }
        for selector in [".box", ".label", ".faint", "image", "line"] {
            let (visibility, ..) = paint_state(&stage, &format!("#{group} {selector}"), 0.0).await;
            assert_eq!(visibility, "hidden", "{group} {selector}: seeking back");
        }
    }
    stage.close().await.unwrap();
}

#[tokio::test]
async fn count_is_written_from_t_alone() {
    let Some(path) = browser() else { return };
    let stage = Stage::launch(&path, &fixture("kit-count"), SIZE)
        .await
        .unwrap();
    let text = |ms: f64| {
        let stage = &stage;
        async move {
            stage.seek(ms).await.unwrap();
            stage
                .eval_string("document.getElementById('scene-root').shadowRoot.getElementById('e').textContent")
                .await
                .unwrap()
        }
    };
    assert_eq!(text(0.0).await, "$0");
    assert_eq!(text(1500.0).await, "$1000");
    assert_eq!(text(0.0).await, "$0", "seeking back");
    stage.close().await.unwrap();
}

/// Reads "dashoffset,fillopacity" of the first rect inside group `id` at time `ms`.
async fn shape_rect_state(stage: &Stage, id: &str, ms: f64) -> (f64, f64) {
    stage.seek(ms).await.unwrap();
    let s = stage
        .eval_string(&format!(
            "(() => {{ const c = document.getElementById('scene-root').shadowRoot.querySelector('#{id} rect'); \
             const s = getComputedStyle(c); return parseFloat(s.strokeDashoffset) + ',' + parseFloat(s.fillOpacity); }})()"
        ))
        .await
        .unwrap();
    let (a, b) = s.split_once(',').unwrap();
    (a.parse().unwrap(), b.parse().unwrap())
}

#[tokio::test]
async fn shape_inserts_real_svg_that_draw_and_build_act_on() {
    let Some(path) = browser() else { return };
    let stage = Stage::launch(&path, &fixture("shape-basic"), SIZE)
        .await
        .unwrap();
    // Real SVG elements in the SVG namespace, no <use>, label escaped and present.
    let info = stage
        .eval_string(
            "(() => { const r = document.getElementById('scene-root').shadowRoot; \
             const a = r.getElementById('a'); const t = r.querySelector('#b text'); \
             return [a.namespaceURI, a.querySelectorAll('rect').length, a.querySelectorAll('text').length, \
             r.querySelectorAll('use').length, t.namespaceURI, t.textContent, a.parentElement.getAttribute('transform'), \
             r.querySelectorAll('#c path').length].join('|') })()",
        )
        .await
        .unwrap();
    assert_eq!(
        info,
        "http://www.w3.org/2000/svg|1|1|0|http://www.w3.org/2000/svg|A & B|translate(20 40)|2"
    );
    // draw on group a: outline offset changes across seek times; fill waits for it to close.
    assert_eq!(shape_rect_state(&stage, "a", 0.0).await, (1.0, 0.0));
    let (off, fill) = shape_rect_state(&stage, "a", 750.0).await;
    assert!(off > 0.0 && off < 1.0 && fill == 0.0, "{off} {fill}");
    assert_eq!(shape_rect_state(&stage, "a", 1500.0).await, (0.0, 1.0));
    // build on group b: outline then fill.
    assert_eq!(shape_rect_state(&stage, "b", 0.0).await, (1.0, 0.0));
    let (off, fill) = shape_rect_state(&stage, "b", 550.0).await;
    assert!(off > 0.0 && off < 1.0 && fill == 0.0, "{off} {fill}");
    assert_eq!(shape_rect_state(&stage, "b", 1500.0).await, (0.0, 1.0));
    // Seeking back restores the earlier state.
    let (off, _) = shape_rect_state(&stage, "a", 750.0).await;
    assert!(off > 0.0 && off < 1.0);
    stage.close().await.unwrap();
}

/// The centre and width of a group's rect from the <svg> origin, and the group's opacity.
#[derive(Debug)]
struct Placed {
    x: f64,
    y: f64,
    w: f64,
    opacity: f64,
}

async fn placed(stage: &Stage, id: &str, ms: f64) -> Placed {
    stage.seek(ms).await.unwrap();
    let s = stage
        .eval_string(&format!(
            "(() => {{ const r = document.getElementById('scene-root').shadowRoot; \
             const o = r.querySelector('svg').getBoundingClientRect(); const g = r.getElementById('{id}'); \
             const b = g.querySelector('rect').getBoundingClientRect(); \
             return [b.x + b.width / 2 - o.x, b.y + b.height / 2 - o.y, b.width, getComputedStyle(g).opacity].join(',') }})()"
        ))
        .await
        .unwrap();
    let v: Vec<f64> = s.split(',').map(|n| n.parse().unwrap()).collect();
    Placed {
        x: v[0],
        y: v[1],
        w: v[2],
        opacity: v[3],
    }
}

/// a, b and c are placed by shape()'s x/y; d, e and f by their own transform attribute.
#[tokio::test]
async fn transform_effects_keep_an_element_where_it_was_placed() {
    let Some(path) = browser() else { return };
    let stage = Stage::launch(&path, &fixture("shape-effects"), SIZE)
        .await
        .unwrap();
    // The effects run from 250 to 850.
    let (start, mid, end) = (250.0, 550.0, 2000.0);
    let near = |p: &Placed, x: f64, y: f64, tolerance: f64| {
        assert!(
            (p.x - x).abs() <= tolerance && (p.y - y).abs() <= tolerance,
            "{p:?} is not within {tolerance} of {x},{y}"
        );
    };

    for (id, x, y, w) in [("b", 300.0, 90.0, 160.0), ("d", 165.0, 190.0, 70.0)] {
        let p = placed(&stage, id, start).await;
        near(&p, x, y, 0.5);
        assert!((p.w - 0.6 * w).abs() <= 0.5, "pop runs on {id}: {p:?}");
        assert_eq!(p.opacity, 0.0, "{id} starts hidden");
        near(&placed(&stage, id, mid).await, x, y, 0.5);
        near(&placed(&stage, id, end).await, x, y, 0.5);
    }
    for (id, x, y) in [("a", 100.0, 90.0), ("e", 255.0, 190.0)] {
        let p = placed(&stage, id, start).await;
        near(&p, x, y + 24.0, 0.5);
        assert_eq!(p.opacity, 0.0, "{id} starts hidden");
        near(&placed(&stage, id, mid).await, x, y + 12.0, 0.5);
        near(&placed(&stage, id, end).await, x, y, 0.5);
    }
    for (id, x, y) in [("c", 65.0, 190.0), ("f", 345.0, 190.0)] {
        // 12 degrees about the top centre moves the centre of a 60 high box by about 6px.
        let p = placed(&stage, id, start).await;
        near(&p, x, y, 8.0);
        assert!((p.x - x).abs() > 4.0, "swing runs on {id}: {p:?}");
        near(&placed(&stage, id, mid).await, x, y, 8.0);
        near(&placed(&stage, id, end).await, x, y, 0.5);
    }
    stage.close().await.unwrap();
}

/// pop and swing keep the pivot still and end where the twin without an effect is, on elements
/// with their own rotate and scale.
#[tokio::test]
async fn pop_and_swing_keep_an_elements_own_rotate_and_scale() {
    let Some(path) = browser() else { return };
    let stage = Stage::launch(&path, &fixture("kit-effects-transform"), SIZE)
        .await
        .unwrap();
    // For each id: how far the pivot is from the twin's, and how far the whole placement is.
    // The pivot is the centre of the resting rect for pop, its top centre for swing, and the div's <i>.
    let offsets = |ms: f64| {
        let stage = &stage;
        async move {
            stage.seek(ms).await.unwrap();
            let s = stage
                .eval_string(
                    "(() => { const r = document.getElementById('scene-root').shadowRoot; \
                     const max = (a, b) => Math.max(...a.map((v, i) => Math.abs(v - b[i]))); \
                     return ['pop','swing','pop-css','swing-css','nested','html'].map((id) => { \
                       const read = (e) => { \
                         if (id === 'html') { const p = e.firstChild.getBoundingClientRect(); const b = e.getBoundingClientRect(); \
                           return [[p.x, p.y], [b.x, b.y, b.width, b.height]]; } \
                         const m = e.getScreenCTM(); \
                         const p = new DOMPoint(40, id.startsWith('swing') ? 6 : 26).matrixTransform(m); \
                         return [[p.x, p.y], [m.a, m.b, m.c, m.d, m.e, m.f]]; }; \
                       const [p, m] = read(r.getElementById(id)); const [tp, tm] = read(r.getElementById(id + '-still')); \
                       return [id, max(p, tp), max(m, tm)].join(':'); \
                     }).join(' ') })()",
                )
                .await
                .unwrap();
            s.split(' ')
                .map(|item| {
                    let v: Vec<&str> = item.split(':').collect();
                    let n = |i: usize| v[i].parse::<f64>().unwrap();
                    (v[0].to_string(), n(1), n(2))
                })
                .collect::<Vec<_>>()
        }
    };
    for (id, _, placement) in offsets(2000.0).await {
        assert!(placement <= 0.01, "{id} rests {placement} from its twin");
    }
    // The effects run from 250 to 850.
    for ms in [250.0, 400.0] {
        for (id, pivot, placement) in offsets(ms).await {
            assert!(pivot <= 0.5, "{id} at {ms}: pivot moved by {pivot}");
            assert!(placement > 0.05, "{id} at {ms}: the effect does not run");
        }
    }
    stage.close().await.unwrap();
}

#[tokio::test]
async fn shape_presets_resolve_style_tokens_under_paper() {
    let Some(path) = browser() else { return };
    let scene = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/style-paper-shapes/scenes/main");
    let stage = Stage::launch(&path, &scene, (640, 360)).await.unwrap();
    let s = stage
        .eval_string(
            "(() => { const r = document.getElementById('scene-root').shadowRoot; \
             const rect = getComputedStyle(r.querySelector('#box rect')); \
             const p = getComputedStyle(r.querySelector('#arrow path')); \
             return [rect.fill, rect.strokeWidth, p.strokeWidth, \
             getComputedStyle(r.querySelector('#node circle')).fill, \
             getComputedStyle(r.querySelector('#cells rect')).strokeWidth, \
             getComputedStyle(r.querySelector('#cog polygon')).fill, \
             getComputedStyle(r.querySelector('#lock polygon, #lock rect')).fill, \
             getComputedStyle(r.querySelector('#card rect')).fill, \
             getComputedStyle(r.querySelector('#cable path')).strokeWidth, \
             r.querySelectorAll('#cells rect')[7].getBBox().x, \
             getComputedStyle(r.querySelector('#cells rect')).fill, \
             getComputedStyle(r.querySelectorAll('#cells rect')[7]).fill].join('|') })()",
        )
        .await
        .unwrap();
    // --fill-yellow is #fbe9a6 and --stroke is 4px in the paper style. The eighth cell was given
    // no fill, so it is unfilled by default.
    assert_eq!(
        s,
        "rgb(251, 233, 166)|4px|4px|rgb(203, 224, 243)|4px|rgb(247, 207, 214)|rgb(251, 233, 166)|rgb(221, 211, 239)|4px|280|rgb(207, 232, 198)|none"
    );
    stage.close().await.unwrap();
}

/// Each box starts where the one before it ends, at a width larger than the default 48.
#[tokio::test]
async fn cells_boxes_do_not_overlap_at_a_larger_width() {
    let Some(path) = browser() else { return };
    let stage = Stage::launch(&path, &fixture("shape-cells-wide"), SIZE)
        .await
        .unwrap();
    let s = stage
        .eval_string(
            "[...document.getElementById('scene-root').shadowRoot.querySelectorAll('#a rect')] \
             .map((r) => { const b = r.getBBox(); return `${b.x}+${b.width}`; }).join(' ')",
        )
        .await
        .unwrap();
    assert_eq!(s, "0+96 96+96 192+96 288+96 384+96 480+96 576+96 672+96");
    stage.close().await.unwrap();
}

/// The opacity of element `id` at time `ms`, and the b, e and f of its transform matrix (the
/// sine of its rotation and its x and y offsets), rounded to hundredths.
async fn motion_state(stage: &Stage, id: &str, ms: f64) -> (f64, f64, f64, f64) {
    stage.seek(ms).await.unwrap();
    let s = stage
        .eval_string(&format!(
            "(() => {{ const s = getComputedStyle(document.getElementById('scene-root').shadowRoot.getElementById('{id}')); \
             const m = new DOMMatrix(s.transform); \
             return [s.opacity, m.b, m.e, m.f].map((v) => Math.round(v * 100) / 100).join(',') }})()"
        ))
        .await
        .unwrap();
    let v: Vec<f64> = s.split(',').map(|n| n.parse().unwrap()).collect();
    (v[0], v[1], v[2], v[3])
}

/// Before the first start, during the first, between the two, during the second, after both, and
/// then backwards.
const SEQUENCE_TIMES: [f64; 7] = [0.0, 500.0, 1000.0, 1500.0, 2000.0, 1000.0, 0.0];

#[tokio::test]
async fn several_animations_on_one_element_apply_in_start_order() {
    let Some(path) = browser() else { return };
    let stage = Stage::launch(&path, &fixture("kit-sequence"), SIZE)
        .await
        .unwrap();
    for (i, ms) in SEQUENCE_TIMES.into_iter().enumerate() {
        // Index into the five distinct times; the last two repeat earlier ones.
        let k = [0, 1, 2, 3, 4, 2, 0][i];

        let (opacity, ..) = motion_state(&stage, "fades", ms).await;
        assert_eq!(opacity, [0.0, 0.5, 1.0, 0.5, 0.0][k], "fades at {ms}");

        // "reversed" calls the later-starting animation first.
        for id in ["moves", "reversed"] {
            let (_, _, x, _) = motion_state(&stage, id, ms).await;
            assert_eq!(x, [20.0, 60.0, 100.0, 250.0, 300.0][k], "{id} at {ms}");
        }

        let (opacity, _, _, y) = motion_state(&stage, "mixed", ms).await;
        assert_eq!(opacity, [0.2, 0.4, 0.6, 0.9, 1.0][k], "mixed at {ms}");
        assert_eq!(y, [40.0, 40.0, 40.0, 20.0, 0.0][k], "mixed at {ms}");

        // rise adds 24px to 0, then swing adds a rotation that starts and ends away from 0.
        let (_, sine, _, y) = motion_state(&stage, "swung", ms).await;
        if k == 3 {
            assert!(sine > 0.01, "swung at {ms}: {sine}");
        } else {
            assert_eq!(sine, 0.0, "swung at {ms}");
            assert_eq!(y, [24.0, 12.0, 0.0, 0.0, 0.0][k], "swung at {ms}");
        }

        // Equal starts: the later call wins.
        let (_, _, x, _) = motion_state(&stage, "tie", ms).await;
        assert_eq!(x, [2.0, 26.0, 50.0, 50.0, 50.0][k], "tie at {ms}");
    }
    stage.close().await.unwrap();
}

/// The computed `properties` of the element `selector`, joined with "|".
async fn computed(stage: &Stage, selector: &str, properties: &[&str]) -> String {
    stage
        .eval_string(&format!(
            "(() => {{ const s = getComputedStyle(document.getElementById('scene-root').shadowRoot.querySelector('{selector}')); \
             return {properties:?}.map((p) => s.getPropertyValue(p)).join('|') }})()"
        ))
        .await
        .unwrap()
}

#[tokio::test]
async fn page_styles_a_titled_canvas_that_the_scene_can_override() {
    let Some(path) = browser() else { return };
    let stage = Stage::launch(&path, &fixture("kit-page/scenes/main"), (1280, 720))
        .await
        .unwrap();
    // The paper style: --color-fg #2b2b2e, --color-accent #2f5fa8, --fill-pink #f7cfd6.
    let (fg, accent, pink) = ("rgb(43, 43, 46)", "rgb(47, 95, 168)", "rgb(247, 207, 214)");

    let frame = stage
        .eval_string(
            "(() => { const r = document.getElementById('scene-root').shadowRoot; \
             const b = r.querySelector('.page').getBoundingClientRect(); \
             return [b.x, b.y, b.width, b.height, r.querySelector('h1').textContent, \
             r.querySelectorAll('.page > .content > svg').length].join('|') })()",
        )
        .await
        .unwrap();
    assert_eq!(frame, "0|0|1280|720|Heading|1");

    let font = ["font-family", "font-size", "font-weight"];
    for (selector, properties, want) in [
        (
            ".page",
            &["background-color", "color", "padding-left"][..],
            format!("rgb(250, 246, 236)|{fg}|64px"),
        ),
        ("h1", &font, "Caveat, cursive|72px|700".into()),
        (
            "#html-label",
            &["font-size", "color", "background-color"],
            format!("32px|{fg}|{pink}"),
        ),
        ("#svg-label", &["font-size", "fill"], format!("32px|{pink}")),
        (
            "#plain-text",
            &["fill", "stroke", "font-family", "font-size"],
            format!("{fg}|none|Nunito, sans-serif|32px"),
        ),
        (
            "#plain",
            &["fill", "stroke", "stroke-width", "stroke-linecap"],
            format!("none|{fg}|4px|round"),
        ),
        ("#classed", &["fill", "stroke"], format!("{pink}|{fg}")),
        // Attributes beat the defaults, and the scene's own rule beats a class.
        ("#attr", &["fill"], "rgb(4, 5, 6)".into()),
        (
            "#attr-text",
            &["fill", "font-size"],
            "rgb(7, 8, 9)|20px".into(),
        ),
        ("#html-own", &["color"], "rgb(1, 2, 3)".into()),
        ("#own-text", &["fill"], "rgb(1, 2, 3)".into()),
        // Classes on a <g>.
        ("#grouped-title", &font, "Caveat, cursive|120px|700".into()),
        ("#grouped-rect", &["fill"], pink.into()),
        ("#caption", &["fill"], fg.into()),
        (
            "#accent-rect",
            &["fill", "stroke"],
            format!("none|{accent}"),
        ),
        (
            "#accent-text",
            &["fill", "stroke"],
            format!("{accent}|none"),
        ),
    ] {
        assert_eq!(
            computed(&stage, selector, properties).await,
            want,
            "{selector}"
        );
    }
    stage.close().await.unwrap();
}

/// Without a style no token is defined, and drawings must still be visible.
#[tokio::test]
async fn page_keeps_drawings_visible_without_a_style() {
    let Some(path) = browser() else { return };
    let stage = Stage::launch(&path, &fixture("style-none/scenes/main"), SIZE)
        .await
        .unwrap();
    stage
        .eval_string(
            "(async () => { const k = await import('/__kit.js'); const root = document.getElementById('scene-root').shadowRoot; \
             root.innerHTML = ''; k.page({ root }).innerHTML = \
             '<svg><rect width=\"9\" height=\"9\"/><text class=\"muted\">a</text><text>b</text></svg>'; return '' })()",
        )
        .await
        .unwrap();
    let color = computed(&stage, ".page", &["color"]).await;
    assert_eq!(computed(&stage, "rect", &["stroke"]).await, color);
    assert_eq!(computed(&stage, "text.muted", &["fill"]).await, color);
    assert_eq!(
        computed(&stage, "text:not([class])", &["fill"]).await,
        color
    );
    stage.close().await.unwrap();
}

#[test]
fn kit_d_ts_declares_every_kit_export() {
    let ts = include_str!("kit.ts");
    let dts = crate::stage::KIT_DTS;
    let mut found = 0;
    for line in ts.lines() {
        let Some(rest) = line.strip_prefix("export function ") else {
            continue;
        };
        let name = rest.split(['(', '<']).next().unwrap();
        assert!(
            dts.contains(&format!("export function {name}(")),
            "kit.d.ts does not declare {name}"
        );
        found += 1;
    }
    assert_eq!(
        found, 16,
        "kit.ts should export the ten effects, box, arrow, flow, shape, connect and page"
    );
}

/// Every connect() head's visible tip lies on the target's border within 0.5px, at stroke widths
/// 2 and 8. Checked two ways: the data-tip the kit reports, and the head's own geometry (its
/// getBBox extreme in the travel direction plus half the stroke width), which does not trust it.
#[tokio::test]
async fn connect_tip_lies_on_target_border() {
    let Some(path) = browser() else { return };
    let stage = Stage::launch(&path, &fixture("kit-connect"), SIZE)
        .await
        .unwrap();
    let out = stage
        .eval_string(
            "(() => { const r = document.getElementById('scene-root').shadowRoot; \
             const cases = [['c-r2','r','left'],['c-r8','r','left'],['c-l2','l','right'],['c-l8','l','right'], \
             ['c-b2','b','top'],['c-b8','b','top'],['c-t2','t','bottom'],['c-t8','t','bottom']]; \
             return cases.map(([g, t, side]) => { \
               const gr = r.getElementById(g); const head = gr.querySelector('path'); \
               const sw = Number(head.getAttribute('stroke-width')); \
               const tb = r.getElementById(t).getBBox(); const hb = head.getBBox(); \
               const [tx, ty] = head.getAttribute('data-tip').split(',').map(Number); \
               const border = { left: tb.x, right: tb.x + tb.width, top: tb.y, bottom: tb.y + tb.height }[side]; \
               const rep = side === 'left' || side === 'right' ? tx : ty; \
               const geo = { left: hb.x + hb.width, right: hb.x, top: hb.y + hb.height, bottom: hb.y }[side]; \
               const sign = side === 'left' || side === 'top' ? 1 : -1; \
               return [g, Math.abs(rep - border), Math.abs(geo + sign * sw / 2 - border)].join(':'); \
             }).join(' ') })()",
        )
        .await
        .unwrap();
    for item in out.split(' ') {
        let parts: Vec<&str> = item.split(':').collect();
        let (reported, geometric): (f64, f64) =
            (parts[1].parse().unwrap(), parts[2].parse().unwrap());
        assert!(reported <= 0.5, "{item}: reported tip off the border");
        assert!(geometric <= 0.5, "{item}: head geometry off the border");
    }
    assert_eq!(out.split(' ').count(), 8, "{out}");
}

/// connect() measures where the elements rest, although pop and rise applied before it hold
/// them at the effect's start state while mounting, and leaves those effects running.
#[tokio::test]
async fn connect_measures_the_resting_box_of_animated_elements() {
    let Some(path) = browser() else { return };
    let stage = Stage::launch(&path, &fixture("kit-connect-effects"), SIZE)
        .await
        .unwrap();
    // Borders come from the rects' own attributes, so no animation can move the expectation.
    let out = stage
        .eval_string(
            "(() => { const r = document.getElementById('scene-root').shadowRoot; \
             const n = (e, a) => Number(e.getAttribute(a)); \
             return [['c-popped','a1','popped'],['c-risen','a2','risen'],['c-inparent','a3','inparent'], \
             ['c-group','a4','child'],['c-source','source','t5']].map(([g, f, t]) => { \
               const [line, head] = r.getElementById(g).children; \
               const from = r.getElementById(f); const to = r.getElementById(t); \
               const [tx, ty] = head.getAttribute('data-tip').split(',').map(Number); \
               const hb = head.getBBox(); const sw = n(head, 'stroke-width'); \
               return [g, Math.abs(tx - n(to, 'x')), Math.abs(ty - n(to, 'y') - n(to, 'height') / 2), \
                 Math.abs(hb.x + hb.width + sw / 2 - n(to, 'x')), \
                 Math.abs(n(line, 'x1') - n(from, 'x') - n(from, 'width')), \
                 Math.abs(n(line, 'y1') - n(from, 'y') - n(from, 'height') / 2)].join(':'); \
             }).join(' ') })()",
        )
        .await
        .unwrap();
    for item in out.split(' ') {
        for off in item.split(':').skip(1) {
            let off: f64 = off.parse().unwrap();
            assert!(off <= 0.5, "{item}: arrow misses the resting border");
        }
    }
    assert_eq!(out.split(' ').count(), 5, "{out}");

    stage.seek(0.0).await.unwrap();
    let state = stage
        .eval_string(
            "(() => { const r = document.getElementById('scene-root').shadowRoot; \
             const top = r.querySelector('svg').getBoundingClientRect().y; \
             return [...['popped','parent','child','source'].map((id) => r.getElementById(id).getScreenCTM().a), \
             r.getElementById('risen').getBoundingClientRect().y - top].map((v) => v.toFixed(2)).join(' ') })()",
        )
        .await
        .unwrap();
    assert_eq!(
        state, "0.60 0.60 0.60 0.60 84.00",
        "effects still apply after connect()"
    );
    stage.close().await.unwrap();
}

#[tokio::test]
async fn connect_rejects_a_bad_side_and_mixed_svgs() {
    let Some(path) = browser() else { return };
    let stage = Stage::launch(&path, &fixture("kit-connect"), SIZE)
        .await
        .unwrap();
    let msg = stage
        .eval_string(
            "(async () => { const k = await import('/__kit.js'); const r = document.getElementById('scene-root').shadowRoot; \
             const a = r.getElementById('a'); const out = []; \
             try { k.connect({}, a, r.getElementById('r'), { side: 'middle' }) } catch (e) { out.push(e.message) } \
             try { k.connect({}, a, r.host) } catch (e) { out.push(e.message) } \
             return out.join(' | ') })()",
        )
        .await
        .unwrap();
    assert!(
        msg.contains("unknown side \"middle\"; valid sides: top, right, bottom, left, auto"),
        "{msg}"
    );
    assert!(msg.contains("must be an SVG graphics element"), "{msg}");
}

/// Runs `script` against the kit as `k` and the scene's shadow root as `r`; it returns a string.
async fn with_kit(stage: &Stage, script: &str) -> String {
    stage
        .eval_string(&format!(
            "(async () => {{ const k = await import('/__kit.js'); \
             const r = document.getElementById('scene-root').shadowRoot; {script} }})()"
        ))
        .await
        .unwrap()
}

#[tokio::test]
async fn box_is_markup_with_escaped_centred_lines() {
    let Some(path) = browser() else { return };
    let stage = Stage::launch(&path, &fixture("style-none/scenes/main"), SIZE)
        .await
        .unwrap();
    let out = with_kit(
        &stage,
        "r.innerHTML = '<svg width=\"400\" height=\"240\">' + k.box(20, 40, 160, 100, 'a <b>\\n& \"c\"', { id: 'x' }) + '</svg>'; \
         const g = r.getElementById('x'); const [a, b] = g.querySelectorAll('tspan'); \
         const t = g.querySelector('text').getBBox(); const s = getComputedStyle(g.querySelector('rect')); \
         return [a.textContent, b.textContent, g.querySelectorAll('b').length, \
         Math.round(t.x + t.width / 2), Math.abs(t.y + t.height / 2 - 90) < 4, s.fill, s.stroke !== 'none', s.strokeWidth].join('|')",
    )
    .await;
    // No style: unfilled, with a visible 3px outline.
    assert_eq!(out, "a <b>|& \"c\"|0|100|true|none|true|3px");

    let err = with_kit(
        &stage,
        "try { k.arrow([0, 0], [NaN, 1]) } catch (e) { return e.message } return ''",
    )
    .await;
    assert!(err.contains("arrow: coordinates"), "{err}");
    let err = with_kit(
        &stage,
        "try { k.flow({}, null) } catch (e) { return e.message } return ''",
    )
    .await;
    assert!(err.contains("flow: path must be"), "{err}");
    stage.close().await.unwrap();
}

#[tokio::test]
async fn box_and_arrow_paint_follows_the_style_and_classes() {
    let Some(path) = browser() else { return };
    let stage = Stage::launch(&path, &fixture("kit-helpers/scenes/main"), (1280, 720))
        .await
        .unwrap();
    // The paper style: --color-fg #2b2b2e, --color-accent #2f5fa8, --color-muted and --fill-*.
    let (fg, accent) = ("rgb(43, 43, 46)", "rgb(47, 95, 168)");
    for (selector, properties, want) in [
        (
            "#web rect",
            &["fill", "stroke", "stroke-width"][..],
            format!("none|{fg}|4px"),
        ),
        ("#db rect", &["fill"], "rgb(203, 224, 243)".into()),
        (
            "#disk rect",
            &["fill", "stroke"],
            format!("rgb(247, 207, 214)|{fg}"),
        ),
        (
            "#web text",
            &["fill", "stroke", "font-size"],
            format!("{fg}|none|32px"),
        ),
        (
            "#across line",
            &["stroke", "stroke-width"],
            format!("{fg}|3px"),
        ),
        ("#across path", &["fill", "stroke"], format!("{fg}|{fg}")),
        ("#diagonal line", &["stroke"], accent.into()),
        ("#diagonal path", &["fill"], accent.into()),
        (
            "#diagonal text",
            &["fill", "stroke"],
            format!("{accent}|none"),
        ),
    ] {
        assert_eq!(
            computed(&stage, selector, properties).await,
            want,
            "{selector}"
        );
    }
    stage.close().await.unwrap();
}

/// The head of an arrow() reaches its target point: data-tip says so, and so does the head's own
/// geometry (its getBBox extreme plus half the stroke width).
#[tokio::test]
async fn arrow_tips_land_on_the_target_point() {
    let Some(path) = browser() else { return };
    let stage = Stage::launch(&path, &fixture("style-none/scenes/main"), SIZE)
        .await
        .unwrap();
    let out = with_kit(
        &stage,
        "const o = { strokeWidth: 8 }; \
         r.innerHTML = '<svg width=\"400\" height=\"240\">' + k.arrow([20, 20], [200, 20], { ...o, id: 'right' }) + \
         k.arrow([300, 20], [300, 200], { ...o, id: 'down' }) + '</svg>'; \
         const right = r.querySelector('#right path'); const down = r.querySelector('#down path'); \
         const a = right.getBBox(), b = down.getBBox(); \
         return [right.dataset.tip, down.dataset.tip, a.x + a.width + 4, b.y + b.height + 4].join('|')",
    )
    .await;
    assert_eq!(out, "200,20|300,200|200|200");
    stage.close().await.unwrap();
}

/// The x of each mark of flow group `id` at `ms`, and its opacity.
async fn marks(stage: &Stage, id: &str, ms: f64) -> String {
    stage.seek(ms).await.unwrap();
    with_kit(
        stage,
        &format!(
            "const g = r.getElementById('{id}'); return g.getAttribute('visibility') + ' ' + [...g.children].map((m) => \
             Math.round(m.transform.baseVal.getItem(0).matrix.e) + ':' + (+m.getAttribute('opacity')).toFixed(1)).join(' ')"
        ),
    )
    .await
}

#[tokio::test]
async fn flow_marks_move_evenly_and_wrap_as_a_function_of_t() {
    let Some(path) = browser() else { return };
    let stage = Stage::launch(&path, &fixture("kit-flow"), SIZE)
        .await
        .unwrap();
    // A 200 long path, at=250, 100 per second, marks every 50. An open path fades at its ends.
    let start = "visible 20:0.0 70:1.0 120:1.0 170:1.0";
    let later = "visible 32:0.5 82:1.0 132:1.0 182:1.0";
    let wrapped = "visible 70:1.0 120:1.0 170:1.0 20:0.0";
    assert!(marks(&stage, "f-open", 0.0).await.starts_with("hidden "));
    assert_eq!(marks(&stage, "f-open", 250.0).await, start);
    assert_eq!(marks(&stage, "f-open", 370.0).await, later);
    assert_eq!(marks(&stage, "f-open", 750.0).await, wrapped);
    assert_eq!(marks(&stage, "f-open", 370.0).await, later, "seeking back");
    // draw() sets pathLength=1 on the path; the marks still travel in real units.
    assert_eq!(marks(&stage, "f-drawn", 750.0).await, wrapped);
    // A closed path never fades, and its arrow marks turn to the tangent: a circle starts at three
    // o'clock and runs clockwise, so its first mark heads down.
    let ring = marks(&stage, "f-ring", 250.0).await;
    assert_eq!(ring.matches(":1.0").count(), 5, "{ring}");
    let heading = with_kit(
        &stage,
        "const m = r.getElementById('f-ring').children[0].transform.baseVal.consolidate().matrix; \
         return String(Math.round(Math.atan2(m.b, m.a) * 180 / Math.PI / 5) * 5)",
    )
    .await;
    assert_eq!(heading, "90");
    let placed = with_kit(
        &stage,
        "const g = r.getElementById('f-drawn'); return [g.previousElementSibling.id, \
         g.getAttribute('transform'), g.hasAttribute('data-overlap-ok')].join('|')",
    )
    .await;
    assert_eq!(placed, "drawn|translate(0 10)|true");
    // An arrow() group is followed along its shaft, 20 to 202.5 here, and keeps its own children,
    // which draw() reads by position.
    assert_eq!(
        marks(&stage, "f-arrow", 370.0).await,
        "visible 32:0.5 78:1.0 123:1.0 169:1.0"
    );
    let beside = with_kit(
        &stage,
        "const g = r.getElementById('f-arrow'); return g.previousElementSibling.id + '|' + \
         r.getElementById('arrow').children.length",
    )
    .await;
    assert_eq!(beside, "arrow|2");
    stage.close().await.unwrap();
}
