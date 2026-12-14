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
    Style::resolve(root, name).unwrap_err().to_string()
}

#[test]
fn resolves_a_project_style_with_accessors() {
    let tmp = tempfile::tempdir().unwrap();
    good(tmp.path(), "ink");
    write(tmp.path(), "styles/ink/scenes/a/scene.ts", "");
    let s = Style::resolve(tmp.path(), "ink").unwrap();
    assert!(s.tokens_css().contains("--color-ink"));
    assert_eq!(s.style_md(), "Ink.\n");
    assert_eq!(s.sample_scenes, ["a"]);
}

#[test]
fn missing_style_names_the_directory_and_lists_available() {
    let tmp = tempfile::tempdir().unwrap();
    good(tmp.path(), "ink");
    let e = err(tmp.path(), "paper");
    assert!(
        e.contains("styles/paper") && e.contains("available: ink"),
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
    assert!(Style::resolve(tmp.path(), "ink").is_ok());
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
