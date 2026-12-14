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
row!(kit_swing, "kit-swing", 4);
row!(kit_rise, "kit-rise", 4);
row!(kit_pop, "kit-pop", 4);
row!(kit_fade, "kit-fade", 4);
row!(kit_mark, "kit-mark", 4);
row!(kit_count, "kit-count", 4);
row!(kit_dim, "kit-dim", 4);
row!(shape_basic, "shape-basic", 4);
row!(shape_node, "shape-node", 4);
row!(shape_cells, "shape-cells", 4);
row!(shape_cog, "shape-cog", 4);
row!(shape_lock_key, "shape-lock-key", 4);
row!(shape_card, "shape-card", 4);
row!(shape_cable, "shape-cable", 4);
// kit-fadeout passes at: "250ms", so this also covers a string `at` resolved through scene.at.
row!(kit_fadeout, "kit-fadeout", 4);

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
    // draw on group a: outline offset changes across seek times; fill untouched.
    assert_eq!(shape_rect_state(&stage, "a", 0.0).await, (1.0, 1.0));
    let (off, fill) = shape_rect_state(&stage, "a", 750.0).await;
    assert!(off > 0.0 && off < 1.0 && fill == 1.0, "{off} {fill}");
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

#[tokio::test]
async fn rise_and_pop_leave_a_placed_shape_where_x_and_y_put_it() {
    let Some(path) = browser() else { return };
    let stage = Stage::launch(&path, &fixture("shape-effects"), SIZE)
        .await
        .unwrap();
    // Offsets of each group's rect from the <svg> origin, in the 1:1 viewBox.
    let at = |ms: f64| {
        let stage = &stage;
        async move {
            stage.seek(ms).await.unwrap();
            stage
                .eval_string(
                    "(() => { const r = document.getElementById('scene-root').shadowRoot; \
                     const o = r.querySelector('svg').getBoundingClientRect(); \
                     return ['a', 'b'].map((id) => { const b = r.querySelector('#' + id + ' rect').getBoundingClientRect(); \
                     return Math.round(b.x - o.x) + ',' + Math.round(b.y - o.y); }).join('|') })()",
                )
                .await
                .unwrap()
        }
    };
    assert_eq!(at(2000.0).await, "20,40|220,40");
    // Half way through, rise is still below its resting place and nowhere near the origin.
    let mid = at(550.0).await;
    let (x, y) = mid.split('|').next().unwrap().split_once(',').unwrap();
    assert_eq!(x, "20", "{mid}");
    assert!((41..64).contains(&y.parse::<i32>().unwrap()), "{mid}");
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
             r.querySelectorAll('#cells rect')[7].getBBox().x].join('|') })()",
        )
        .await
        .unwrap();
    // --fill-yellow is #fbe9a6 and --stroke is 4px in the paper style.
    assert_eq!(
        s,
        "rgb(251, 233, 166)|4px|4px|rgb(203, 224, 243)|4px|rgb(247, 207, 214)|rgb(251, 233, 166)|rgb(221, 211, 239)|4px|280"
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
        found, 12,
        "kit.ts should export the ten effects, shape and connect"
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
