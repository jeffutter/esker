use crate::style::*;
use std::path::Path;

fn write(root: &Path, rel: &str, text: &str) {
    let p = root.join(rel);
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, text).unwrap();
}

fn good(root: &Path, name: &str) {
    write(
        root,
        &format!("styles/{name}/tokens.css"),
        ":root { --color-ink: #111; }",
    );
    write(root, &format!("styles/{name}/STYLE.md"), "Ink.\n");
}

fn err(root: &Path, name: &str) -> String {
    Style::resolve(root, name, Density::Normal)
        .unwrap_err()
        .to_string()
}

#[test]
fn resolves_a_project_style_with_accessors() {
    let tmp = tempfile::tempdir().unwrap();
    good(tmp.path(), "ink");
    write(tmp.path(), "styles/ink/scenes/a/scene.ts", "");
    let s = Style::resolve(tmp.path(), "ink", Density::Normal).unwrap();
    assert!(s.tokens_css().contains("--color-ink"));
    assert_eq!(s.style_md(), "Ink.\n");
    assert_eq!(s.sample_scenes, ["a"]);
}

#[test]
fn missing_style_names_the_directory_and_lists_available() {
    let tmp = tempfile::tempdir().unwrap();
    good(tmp.path(), "ink");
    let e = err(tmp.path(), "ghost");
    assert!(
        e.contains("styles/ghost")
            && e.contains("available: blueprint, ink, ledger, paper, poster, terminal"),
        "{e}"
    );
    assert!(e.contains("tokens.css and STYLE.md"), "{e}");
}

#[test]
fn missing_files_name_the_file_and_the_fix() {
    let tmp = tempfile::tempdir().unwrap();
    write(tmp.path(), "styles/a/STYLE.md", "x");
    let e = err(tmp.path(), "a");
    assert!(
        e.contains("styles/a/tokens.css") && e.contains("needs a tokens.css"),
        "{e}"
    );
    write(tmp.path(), "styles/b/tokens.css", ":root { --a: 1; }");
    let e = err(tmp.path(), "b");
    assert!(
        e.contains("styles/b/STYLE.md") && e.contains("needs a STYLE.md"),
        "{e}"
    );
}

#[test]
fn empty_or_malformed_tokens_are_rejected() {
    let tmp = tempfile::tempdir().unwrap();
    for (name, css, want) in [
        ("empty", "  \n", "is empty"),
        (
            "nodecl",
            ":root { color: red; }",
            "declares no custom property",
        ),
        ("open", ":root { --a: 1;", "unclosed"),
        ("close", ":root { --a: 1; } }", "no opening one"),
        ("comment", "/* --a: 1; ", "never closes"),
    ] {
        write(tmp.path(), &format!("styles/{name}/tokens.css"), css);
        write(tmp.path(), &format!("styles/{name}/STYLE.md"), "x");
        let e = err(tmp.path(), name);
        assert!(e.contains("tokens.css") && e.contains(want), "{name}: {e}");
    }
}

#[test]
fn a_custom_property_in_a_comment_does_not_count() {
    let tmp = tempfile::tempdir().unwrap();
    write(tmp.path(), "styles/c/tokens.css", "/* --a: 1 */ :root { }");
    write(tmp.path(), "styles/c/STYLE.md", "x");
    assert!(err(tmp.path(), "c").contains("declares no custom property"));
}

#[test]
fn empty_style_md_is_rejected() {
    let tmp = tempfile::tempdir().unwrap();
    good(tmp.path(), "ink");
    write(tmp.path(), "styles/ink/STYLE.md", "\n");
    assert!(err(tmp.path(), "ink").contains("STYLE.md: is empty"));
}

#[test]
fn more_than_three_sample_scenes_is_rejected() {
    let tmp = tempfile::tempdir().unwrap();
    good(tmp.path(), "ink");
    for i in 0..3 {
        write(tmp.path(), &format!("styles/ink/scenes/s{i}/scene.ts"), "");
    }
    assert!(Style::resolve(tmp.path(), "ink", Density::Normal).is_ok());
    write(tmp.path(), "styles/ink/scenes/s3/scene.ts", "");
    let e = err(tmp.path(), "ink");
    assert!(
        e.contains("styles/ink/scenes") && e.contains("at most 3"),
        "{e}"
    );
}

#[test]
fn names_are_directory_safe() {
    for bad in ["", "A", "a/b", "..", "a b", "a_b"] {
        assert!(check_name(bad).is_err(), "{bad:?}");
    }
    assert!(check_name("paper-2").is_ok());
}

#[test]
fn page_css_moves_root_to_host_and_splits_font_faces() {
    let css = "/* c */ @font-face { font-family: A; src: url(\"a.woff2\") format(\"woff2\"), url('./b.woff'), url(https://x/y.woff), url(data:font/woff;base64,AA); }\n:root { --k: 1; }\n@font-face { font-family: B; src: url( c.ttf ); }";
    let (host, fonts) = page_css(css);
    assert_eq!(host.replace("/* c */ ", "").trim(), ":host { --k: 1; }");
    assert!(fonts.contains("url(\"__style/a.woff2\")"), "{fonts}");
    assert!(fonts.contains("url('__style/b.woff')"), "{fonts}");
    assert!(fonts.contains("url(https://x/y.woff)"), "{fonts}");
    assert!(fonts.contains("url(data:font/woff;base64,AA)"), "{fonts}");
    assert!(fonts.contains("url(__style/c.ttf)"), "{fonts}");
    assert_eq!(fonts.matches("@font-face").count(), 2);
}

#[test]
fn compact_density_appends_the_overlay_so_it_wins() {
    let tmp = tempfile::tempdir().unwrap();
    good(tmp.path(), "ink");
    write(
        tmp.path(),
        "styles/ink/compact.css",
        ":root { --color-ink: #222; }",
    );
    let normal = Style::resolve(tmp.path(), "ink", Density::Normal).unwrap();
    assert!(!normal.tokens_css().contains("#222"));
    let compact = Style::resolve(tmp.path(), "ink", Density::Compact).unwrap();
    let css = compact.tokens_css();
    assert!(
        css.find("#111").unwrap() < css.find("#222").unwrap(),
        "{css}"
    );
}

#[test]
fn compact_density_without_a_usable_compact_css_is_an_error() {
    let tmp = tempfile::tempdir().unwrap();
    // A project copy of a built-in name does not borrow the built-in's overlay.
    good(tmp.path(), "paper");
    let compact_err = || {
        Style::resolve(tmp.path(), "paper", Density::Compact)
            .unwrap_err()
            .to_string()
    };
    let e = compact_err();
    assert!(
        e.contains("styles/paper/compact.css") && e.contains("--size-title"),
        "{e}"
    );
    write(tmp.path(), "styles/paper/compact.css", ":root {");
    let e = compact_err();
    assert!(e.contains("compact.css: has 1 unclosed brace"), "{e}");
}

fn style_dir(name: &str) -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("src/style")
        .join(name)
}

#[test]
fn every_built_in_style_passes_the_validator_and_is_self_contained() {
    let empty = tempfile::tempdir().unwrap();
    for name in available(empty.path()) {
        let built_in = Style::resolve(empty.path(), &name, Density::Normal).unwrap();
        // Validate the source directory with the same loader a project style goes through.
        let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("src/style")
            .join(&name);
        let loaded = Style::load(&name, &dir, Density::Normal).unwrap();
        assert_eq!(loaded.tokens_css(), built_in.tokens_css(), "{name}");
        assert_eq!(loaded.style_md(), built_in.style_md(), "{name}");
        assert_eq!(loaded.sample_scenes, built_in.sample_scenes, "{name}");
        assert!(built_in.sample_scenes.len() <= MAX_SAMPLE_SCENES, "{name}");
        let compact = Style::resolve(empty.path(), &name, Density::Compact).unwrap();
        let loaded = Style::load(&name, &dir, Density::Compact).unwrap();
        assert_eq!(loaded.tokens_css(), compact.tokens_css(), "{name}");
        assert!(
            compact.tokens_css().starts_with(built_in.tokens_css()),
            "{name}"
        );
        let tree = built_in_tree(&name).unwrap();
        for id in &built_in.sample_scenes {
            let rel = format!("scenes/{id}/scene.ts");
            let on_disk = std::fs::read(dir.join(&rel)).unwrap();
            assert!(tree.contains(&(rel, on_disk)), "{name}: {id}");
        }

        // No remote url(): every url() is relative and names an embedded file.
        let css = built_in.tokens_css();
        assert!(
            !css.contains("http:") && !css.contains("https:") && !css.contains("//"),
            "{name}"
        );
        let (_, fonts) = page_css(css);
        assert!(fonts.contains("__style/fonts/"), "{name}: {fonts}");
        for part in css.split("url(").skip(1) {
            let rel = part
                .split(')')
                .next()
                .unwrap()
                .trim()
                .trim_matches(['"', '\'']);
            assert!(!rel.contains(':') && !rel.starts_with('/'), "{name}: {rel}");
            assert!(
                built_in_file(&name, rel).is_some_and(|b| !b.is_empty()),
                "{name}: {rel}"
            );
        }
    }
}

#[test]
fn every_built_in_style_is_short_and_records_its_font_licence() {
    let empty = tempfile::tempdir().unwrap();
    for name in available(empty.path()) {
        let dir = style_dir(&name);
        let md = std::fs::read_to_string(dir.join("STYLE.md")).unwrap();
        assert!(
            (30..=50).contains(&md.lines().count()),
            "{name}: {} lines",
            md.lines().count()
        );
        let licence = std::fs::read_to_string(dir.join("fonts/LICENSE.md")).unwrap();
        assert!(
            licence.contains("SIL Open Font License") && licence.contains("@fontsource"),
            "{name}"
        );
        let fonts: usize = built_in_tree(&name)
            .unwrap()
            .iter()
            .filter(|(p, _)| p.ends_with(".woff2"))
            .map(|(_, bytes)| bytes.len())
            .sum();
        assert!(fonts < 150_000, "{name}: fonts are {fonts} bytes");
    }
}

/// STYLE.md is what a scene author reads, so the sizes it quotes must be the tokens' sizes.
#[test]
fn every_built_in_style_md_states_the_type_sizes_of_both_densities() {
    let sizes = |css: &str, role: &str| {
        let token = format!("--size-{role}:");
        let rest = css.split_once(&token).unwrap().1;
        rest.split_once("px").unwrap().0.trim().to_owned()
    };
    let empty = tempfile::tempdir().unwrap();
    for name in available(empty.path()) {
        let read = |file: &str| std::fs::read_to_string(style_dir(&name).join(file)).unwrap();
        let (md, normal, compact) = (read("STYLE.md"), read("tokens.css"), read("compact.css"));
        for role in ["title", "heading", "body", "label"] {
            let stated = format!(
                "{role} {} / {}px",
                sizes(&normal, role),
                sizes(&compact, role)
            );
            assert!(
                md.contains(&stated),
                "{name}: STYLE.md does not say `{stated}`"
            );
        }
    }
}

#[test]
fn every_built_in_style_resolves_with_no_project_styles_and_keeps_type_at_24px_or_more() {
    let empty = tempfile::tempdir().unwrap();
    for (name, density) in available(empty.path())
        .into_iter()
        .flat_map(|n| [(n.clone(), Density::Normal), (n, Density::Compact)])
    {
        let style = Style::resolve(empty.path(), &name, density).unwrap();
        // The compact overlay comes last, so its declaration is the one in force.
        let css = style.tokens_css();
        let mut sizes = 0;
        for role in ["title", "heading", "body", "label"] {
            let px: u32 = css
                .rsplit_once(&format!("--size-{role}:"))
                .unwrap()
                .1
                .split_once("px")
                .unwrap()
                .0
                .trim()
                .parse()
                .unwrap();
            assert!(px >= 24, "{name} {density:?} {role} is {px}px");
            sizes += 1;
        }
        assert_eq!(sizes, 4);
    }
}

fn luminance([r, g, b]: [u8; 3]) -> f64 {
    let lin = |c: u8| {
        let c = f64::from(c) / 255.0;
        if c <= 0.03928 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * lin(r) + 0.7152 * lin(g) + 0.0722 * lin(b)
}

fn contrast(a: [u8; 3], b: [u8; 3]) -> f64 {
    let (x, y) = (luminance(a), luminance(b));
    (x.max(y) + 0.05) / (x.min(y) + 0.05)
}

#[test]
fn the_built_in_text_colours_pass_4_5_to_1_on_the_surfaces_they_sit_on() {
    let empty = tempfile::tempdir().unwrap();
    // Per style: the surfaces each text colour is used on. Muted is kept off the coloured fills
    // of terminal, where it does not reach 4.5:1.
    type Uses<'a> = Vec<(&'a str, Vec<&'a str>)>;
    let cases: [(&str, Uses); 4] = [
        (
            "terminal",
            vec![
                (
                    "--color-fg",
                    vec![
                        "--color-bg",
                        "--fill-panel",
                        "--fill-added",
                        "--fill-removed",
                    ],
                ),
                (
                    "--color-accent",
                    vec![
                        "--color-bg",
                        "--fill-panel",
                        "--fill-added",
                        "--fill-removed",
                    ],
                ),
                ("--color-muted", vec!["--color-bg", "--fill-panel"]),
            ],
        ),
        (
            "blueprint",
            ["--color-fg", "--color-accent", "--color-muted"]
                .map(|text| (text, vec!["--color-bg", "--fill-box"]))
                .into(),
        ),
        (
            "ledger",
            ["--color-fg", "--color-accent", "--color-muted"]
                .map(|text| (text, vec!["--color-bg"]))
                .into(),
        ),
        // The cream accent is large text only and is checked at 3:1 below.
        (
            "poster",
            ["--color-fg", "--color-muted"]
                .map(|text| (text, vec!["--color-bg"]))
                .into(),
        ),
    ];
    for (name, texts) in cases {
        let style = Style::resolve(empty.path(), name, Density::Normal).unwrap();
        let tokens = style.color_tokens();
        let rgb = |token: &str| tokens.iter().find(|t| t.name == token).unwrap().rgb;
        for (text, on) in texts {
            for surface in on {
                let ratio = contrast(rgb(text), rgb(surface));
                assert!(ratio >= 4.5, "{name}: {text} on {surface} is {ratio:.2}:1");
            }
        }
    }
}

/// The poster accent is for large text only (display lines and numerals), where WCAG asks 3:1.
#[test]
fn the_poster_accent_passes_3_to_1_on_its_background_for_large_text() {
    let empty = tempfile::tempdir().unwrap();
    let style = Style::resolve(empty.path(), "poster", Density::Normal).unwrap();
    let tokens = style.color_tokens();
    let rgb = |token: &str| tokens.iter().find(|t| t.name == token).unwrap().rgb;
    let ratio = contrast(rgb("--color-accent"), rgb("--color-bg"));
    assert!(ratio >= 3.0, "poster accent on bg is {ratio:.2}:1");
}

/// The kit's page() reads tokens by name, so a built-in style that lacks one renders wrong.
#[test]
fn every_built_in_style_declares_the_tokens_page_reads() {
    let sheet = include_str!("kit.ts")
        .split_once("const PAGE_CSS = `")
        .and_then(|(_, rest)| rest.split_once('`'))
        .unwrap()
        .0;
    let tokens: std::collections::BTreeSet<&str> = sheet
        .split("var(")
        .skip(1)
        .map(|use_| use_.split([',', ')']).next().unwrap())
        .collect();
    assert!(tokens.contains("--color-bg"), "{tokens:?}");
    let empty = tempfile::tempdir().unwrap();
    for name in available(empty.path()) {
        let style = Style::resolve(empty.path(), &name, Density::Normal).unwrap();
        for token in &tokens {
            assert!(
                style.tokens_css().contains(&format!("{token}:")),
                "{name} does not declare {token}"
            );
        }
    }
}
