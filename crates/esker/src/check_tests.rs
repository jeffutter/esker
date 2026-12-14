use crate::check::scan_source;

fn codes(src: &str) -> Vec<&'static str> {
    scan_source(src, &[], None, None)
        .into_iter()
        .map(|h| h.code)
        .collect()
}

fn one(src: &str, code: &str) {
    assert_eq!(codes(src), vec![code.to_string()], "{src}");
}

#[test]
fn each_row_fires() {
    one("requestAnimationFrame(tick);", "EX-RAF");
    one("window.requestAnimationFrame(tick);", "EX-RAF");
    one("setTimeout(f, 10);", "EX-TIMER");
    one("globalThis.setInterval(f, 10);", "EX-TIMER");
    one("const t = Date.now();", "EX-CLOCK");
    one("const t = performance.now();", "EX-CLOCK");
    one("const d = new Date();", "EX-CLOCK");
    one("const r = Math.random();", "EX-RANDOM");
    one(
        "const v = `<video src=\"a.mp4\" autoplay></video>`;",
        "EX-AUTOPLAY",
    );
    one("v.autoplay = true;", "EX-AUTOPLAY");
    one("const s = \"spinner.gif\";", "EX-ANIMATED-IMAGE");
    one("const s = `<img src=\"a.webp\">`;", "EX-ANIMATED-IMAGE");
    one("const s = \"a.apng\";", "EX-ANIMATED-IMAGE");
    one(
        "const s = `.a { animation-timeline: scroll(); }`;",
        "EX-SCROLL-TIMELINE",
    );
    one("new ScrollTimeline({});", "EX-SCROLL-TIMELINE");
    one(
        "const b = new Blob([\"setInterval(() => postMessage(1), 10)\"]);",
        "EX-WORKER-FREE",
    );
    one("new Worker(\"w.js\");", "EX-WORKER-FILE");
    one(
        "export default { seek(t) { el.animate([], 1); } };",
        "EX-ANIM-IN-SEEK",
    );
    one(
        "export default { seek(t) { new Animation(); } };",
        "EX-ANIM-IN-SEEK",
    );
    one(
        "export default { seek: (t) => { el.style.transition = \"all 1s\"; } };",
        "EX-ANIM-IN-SEEK",
    );
    one(
        "class S { seek(t) { el.style.setProperty(\"animation-name\", \"x\"); } }",
        "EX-ANIM-IN-SEEK",
    );
    one("fetch(\"x\");", "EX-NETWORK");
    one("new XMLHttpRequest();", "EX-NETWORK");
    one("new WebSocket(u);", "EX-NETWORK");
    one("new EventSource(u);", "EX-NETWORK");
    one("navigator.sendBeacon(u);", "EX-NETWORK");
    one(
        "const h = `<img src=\"https://x.test/a.png\">`;",
        "EX-NETWORK",
    );
    one(
        "const h = `.a { background: url(https://x.test/a.png) }`;",
        "EX-NETWORK",
    );
    one("img.src = \"https://x.test/a.png\";", "EX-NETWORK");
    one("el.attachShadow({ mode: \"closed\" });", "EX-SHADOW-CLOSED");
    one("document.createElement(\"iframe\");", "EX-IFRAME");
    one("const h = `<iframe src=\"a.html\"></iframe>`;", "EX-IFRAME");
}

#[test]
fn parse_error_is_a_finding_with_offset() {
    let hits = scan_source("const x: = 1;\n", &[], None, None);
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].code, "EX-PARSE");
    assert_eq!(hits[0].offset, 9);
}

#[test]
fn allowed_patterns_are_clean() {
    let src = r##"
export default {
  mount(root) {
    const host = document.createElement("div");
    const r = host.attachShadow({ mode: "open" });
    r.innerHTML = `<svg xmlns="http://www.w3.org/2000/svg"></svg><style>.a { animation: s 1s infinite }</style>`;
    host.animate([{ opacity: 0 }, { opacity: 1 }], { duration: 100, fill: "both" });
    const w = new Worker(URL.createObjectURL(new Blob(["onmessage = (e) => postMessage(e.data * 2)"])));
    new Date(1000);
  },
  async seek(t) {
    ctx.fillRect(0, 0, t, 1);
    await ask(w, t);
    el.style.transform = `translateX(${t}px)`;
  },
};
"##;
    assert_eq!(codes(src), Vec::<&str>::new());
}

#[test]
fn false_positive_guards() {
    // Comments, other objects' members and look-alike names do not fire.
    assert_eq!(
        codes("// setTimeout(f) and Date.now() and requestAnimationFrame\nconst a = 1;"),
        Vec::<&str>::new()
    );
    assert_eq!(
        codes("/* new Worker(\"w.js\") */ clock.setTimeout(f);"),
        Vec::<&str>::new()
    );
    assert_eq!(
        codes("const x = clock.now(); const o = { setTimeout: 1 };"),
        Vec::<&str>::new()
    );
    assert_eq!(
        codes("const y = rng.random(); const z = Foo.Math.random;"),
        Vec::<&str>::new()
    );
    assert_eq!(
        codes("const s = \"a.gifts\"; const t = \"my.webpage\";"),
        Vec::<&str>::new()
    );
    // A style write or animate call outside seek is allowed.
    assert_eq!(
        codes(
            "export default { mount() { el.style.transition = \"1s\"; el.animate([], 1); }, seek(t) {} };"
        ),
        Vec::<&str>::new()
    );
    // Only seek counts as seek, and a later method is outside it.
    assert_eq!(
        codes("export default { seek(t) {}, other() { el.animate([], 1); } };"),
        Vec::<&str>::new()
    );
}

#[test]
fn position_points_at_the_construct() {
    let src = "const a = 1;\nconst b = Math.random();\n";
    let hits = scan_source(src, &[], None, None);
    assert_eq!(hits[0].offset as usize, src.find("Math").unwrap());
}

#[test]
fn animated_image_is_found_by_content_not_name() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("sneaky.png"), b"GIF89a\x01\x00").unwrap();
    std::fs::write(
        dir.path().join("anim.png"),
        b"\x89PNG\r\n\x1a\n\0\0\0\x08acTL\0\0\0\x01\0\0\0\0",
    )
    .unwrap();
    std::fs::write(dir.path().join("still.png"), b"\x89PNG\r\n\x1a\nIDAT").unwrap();
    let mut webp = b"RIFF\0\0\0\0WEBPVP8X\x0a\0\0\0".to_vec();
    webp.push(0x02);
    webp.extend_from_slice(&[0; 8]);
    std::fs::write(dir.path().join("anim2.png"), webp).unwrap();
    let roots = [dir.path().to_path_buf()];
    let src = "const a = `<img src=\"sneaky.png\"><img src=\"anim.png\"><img src='still.png'><img src=\"anim2.png\">`;\nconst b = \"missing.png\";";
    let hits = scan_source(src, &roots, None, None);
    let codes: Vec<_> = hits.iter().map(|h| h.code).collect();
    assert_eq!(codes, vec!["EX-ANIMATED-IMAGE"; 3], "{hits:?}");
    assert!(hits[0].message.contains("GIF"));
    assert!(hits[1].message.contains("APNG"));
    assert!(hits[2].message.contains("WebP"));
}

#[test]
fn rules_table_has_unique_codes() {
    let mut seen = std::collections::HashSet::new();
    for r in crate::check::RULES {
        assert!(seen.insert(r.code), "{}", r.code);
        assert!(r.code.starts_with("EX-"));
    }
}

#[test]
fn raf_paint_wait_inside_seek_is_allowed() {
    let src = "export default { seek(t) { return (async () => { await new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(r))); })(); } };";
    assert!(codes(src).is_empty(), "{:?}", codes(src));
}

#[test]
fn raf_outside_seek_still_fires() {
    one(
        "export default { mount() { requestAnimationFrame(tick); }, seek(t) {} };",
        "EX-RAF",
    );
    one("function tick() { requestAnimationFrame(tick); }", "EX-RAF");
}

mod svg_color {
    use crate::check::scan_source;
    use crate::style::color_tokens;

    const TOKENS: &str = ":root { --fill-blue: #c8deef; --fill-pink: #f7cfd6; --bg: #fff; }";

    fn run(src: &str) -> Vec<String> {
        let tokens = color_tokens(TOKENS);
        scan_source(src, &[], Some(&tokens), None)
            .into_iter()
            .map(|h| {
                assert_eq!(h.code, "EX-SVG-COLOR", "{src}");
                h.message
            })
            .collect()
    }

    #[test]
    fn hex_rgb_and_style_attribute_fire_with_the_token() {
        let m = run("const s = `<svg><rect fill=\"#abc\"/></svg>`;");
        assert_eq!(m.len(), 1);
        assert!(
            m[0].contains("var(--bg) (nearest token)") || m[0].contains("var(--"),
            "{m:?}"
        );
        let m = run("const s = `<svg><path stroke='rgb(247, 207, 214)'/></svg>`;");
        assert!(
            m[0].contains("use var(--fill-pink)") && !m[0].contains("nearest"),
            "{m:?}"
        );
        let m = run("const s = `<svg><rect style=\"opacity:1; fill:#c8deef\"/></svg>`;");
        assert!(m[0].contains("use var(--fill-blue)"), "{m:?}");
        let m = run("const s = '<svg><stop stop-color=\"red\"/></svg>';");
        assert!(m[0].contains("such as var(--fill-blue)"), "{m:?}");
    }

    #[test]
    fn escaped_quotes_in_a_string_literal_are_seen() {
        assert_eq!(
            run("const s = \"<svg><rect fill=\\\"#c8deef\\\"/></svg>\";").len(),
            1
        );
    }

    #[test]
    fn position_is_the_value() {
        let src = "const s = `<svg><rect fill=\"#abc\"/></svg>`;";
        let tokens = color_tokens(TOKENS);
        let hits = scan_source(src, &[], Some(&tokens), None);
        assert_eq!(hits[0].offset as usize, src.find("#abc").unwrap());
    }

    #[test]
    fn tokens_and_keywords_are_not_flagged() {
        let svg = "const s = `<svg><rect fill=\"var(--fill-blue)\" stroke=\"none\" \
            stop-color=\"currentColor\" flood-color=\"transparent\" fill-opacity=\"0.5\" \
            stroke-width=\"3\" style=\"fill: var(--bg); stroke:inherit\"/><rect fill=\"url(#g)\"/></svg>`;";
        assert!(run(svg).is_empty(), "{:?}", run(svg));
        // Outside an svg element there is nothing to flag.
        assert!(run("const s = `<div style=\"fill:#abc\"></div>`;").is_empty());
        assert!(run("const s = `<svg fill=\"${c}\"></svg>`;").is_empty());
    }

    #[test]
    fn data_raw_color_and_the_comment_opt_out_suppress() {
        assert!(run("const s = `<svg><rect data-raw-color fill=\"#abc\"/></svg>`;").is_empty());
        assert!(
            run("const s = `<svg><rect fill=\"#abc\" data-raw-color=\"\"/></svg>`;").is_empty()
        );
        let src = "// esker-allow EX-SVG-COLOR\nconst s = `<svg><rect fill=\"#abc\"/></svg>`;";
        assert!(run(src).is_empty());
        // The comment covers only the next line.
        let src = "// esker-allow EX-SVG-COLOR\nconst a = 1;\nconst s = `<svg><rect fill=\"#abc\"/></svg>`;";
        assert_eq!(run(src).len(), 1);
        // A data-raw-color on a sibling does not cover this element.
        assert_eq!(
            run(
                "const s = `<svg><rect data-raw-color fill=\"#abc\"/><rect fill=\"#abc\"/></svg>`;"
            )
            .len(),
            1
        );
    }

    #[test]
    fn svg_split_by_interpolation_is_scanned_across_pieces() {
        let src = "const s = `<svg>${a}<rect fill=\"#f2c14e\"/></svg>`;";
        let tokens = color_tokens(TOKENS);
        let hits = scan_source(src, &[], Some(&tokens), None);
        assert_eq!(hits.len(), 1, "{hits:?}");
        assert_eq!(hits[0].offset as usize, src.find("#f2c14e").unwrap());
    }

    #[test]
    fn nested_template_inside_an_svg_is_scanned() {
        let src = "const s = `<svg>${xs.map(n => `<rect fill=\"#f2c14e\"/>`)}</svg>`;";
        assert_eq!(run(src).len(), 1);
        let src =
            "const s = `<svg>${a}<rect fill=\"var(--bg)\" style=\"stroke:var(--x)\"/></svg>`;";
        assert!(run(src).is_empty(), "{:?}", run(src));
        // After the SVG closes, later pieces are plain markup again.
        let src = "const s = `<svg>${a}</svg><div style=\"fill:#abc\">${b}</div>`;";
        assert!(run(src).is_empty());
    }

    #[test]
    fn open_svg_does_not_leak_into_the_next_literal() {
        let src = "const a = `<svg>${x}`; const b = `<div style=\"fill:#abc\"></div>`;";
        assert!(run(src).is_empty());
    }

    #[test]
    fn bare_shape_elements_are_scanned() {
        assert_eq!(
            run("const r = `<circle cx=\"1\" fill=\"#abc\"/>`;").len(),
            1
        );
        assert!(run("const r = `<rectangle fill=\"#abc\"/>`;").is_empty());
    }

    #[test]
    fn no_style_means_no_finding() {
        let src = "const s = `<svg><rect fill=\"#abc\"/></svg>`;";
        assert!(scan_source(src, &[], None, None).is_empty());
        assert!(scan_source(src, &[], Some(&color_tokens("a { b: c }")), None).is_empty());
    }

    #[test]
    fn color_tokens_reads_hex_and_rgb_only() {
        let t = color_tokens(
            ":root { --a: #FFF; --b: rgb(1, 2, 3); --c: 4px; --d: red; --e: #12345678; }",
        );
        let got: Vec<_> = t.iter().map(|t| (t.name.as_str(), t.rgb)).collect();
        assert_eq!(
            got,
            vec![
                ("--a", [255, 255, 255]),
                ("--b", [1, 2, 3]),
                ("--e", [0x12, 0x34, 0x56])
            ]
        );
    }
}

mod shape_rule {
    use crate::check::scan_source;
    use crate::shapes::catalog;

    fn messages(src: &str) -> Vec<String> {
        let shapes = catalog(None).unwrap();
        scan_source(src, &[], None, Some(&shapes))
            .into_iter()
            .inspect(|h| assert_eq!(h.code, "EX-SHAPE", "{src}"))
            .map(|h| h.message)
            .collect()
    }

    #[test]
    fn unknown_shape_names_the_nearest() {
        let m = messages("shape(scene, \"labeled-box\", { x: 1 });");
        assert_eq!(m.len(), 1, "{m:?}");
        assert!(m[0].contains("unknown shape \"labeled-box\""), "{m:?}");
        assert!(m[0].contains("nearest: labelled-box"), "{m:?}");
    }

    #[test]
    fn bad_param_names_the_nearest() {
        let m = messages("shape(scene, \"node\", { x: 1, y: 2, lable: 'a', fill: 'blue' });");
        assert_eq!(m.len(), 1, "{m:?}");
        assert!(
            m[0].contains("shape \"node\" has no param \"lable\""),
            "{m:?}"
        );
        assert!(m[0].contains("nearest: label"), "{m:?}");
    }

    #[test]
    fn valid_and_unknowable_calls_are_clean() {
        let ok = [
            "shape(scene, \"node\", { x: 1, y: 2, into: svg, r: 3, label: 'a' });",
            "shape(scene, \"arrow\");",
            "const n = 'nope'; shape(scene, n, { zzz: 1 });",
            "shape(scene, \"node\", { [k]: 1, ...rest });",
            "obj.shape(scene, \"nope\");",
        ];
        for src in ok {
            assert!(messages(src).is_empty(), "{src}");
        }
    }

    #[test]
    fn rule_is_off_without_a_catalog() {
        assert!(scan_source("shape(scene, \"nope\");", &[], None, None).is_empty());
    }

    #[test]
    fn project_shape_is_accepted_through_the_catalog() {
        let t = tempfile::tempdir().unwrap();
        std::fs::create_dir(t.path().join("shapes")).unwrap();
        std::fs::write(
            t.path().join("shapes/dot.svg"),
            "<!-- params: size=5 --><circle r=\"{{size}}\"/>",
        )
        .unwrap();
        let shapes = catalog(Some(t.path())).unwrap();
        let hits = |src: &str| scan_source(src, &[], None, Some(&shapes));
        assert!(hits("shape(scene, \"dot\", { size: 3, x: 1 });").is_empty());
        let bad = hits("shape(scene, \"dot\", { siez: 3 });");
        assert_eq!(bad.len(), 1);
        assert!(bad[0].message.contains("nearest: size"), "{bad:?}");
    }
}

mod connect_rule {
    use crate::check::scan_source;

    fn messages(src: &str) -> Vec<String> {
        scan_source(src, &[], None, None)
            .into_iter()
            .inspect(|h| assert_eq!(h.code, "EX-CONNECT", "{src}"))
            .map(|h| h.message)
            .collect()
    }

    #[test]
    fn unknown_literal_side_names_the_nearest() {
        let m = messages("connect(scene, a, b, { side: \"botom\" });");
        assert_eq!(m.len(), 1, "{m:?}");
        assert!(m[0].contains("nearest: bottom"), "{m:?}");
    }

    #[test]
    fn valid_and_non_literal_sides_are_skipped() {
        assert!(messages("connect(scene, a, b, { side: \"left\", label: \"x\" }); connect(scene, a, b, { side: s });").is_empty());
    }
}
