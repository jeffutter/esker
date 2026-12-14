//! Built-in shape definitions for the kit's `shape()`.
//!
//! A definition is a plain `.svg` file: a first-line comment of `name=default` params, then an
//! SVG fragment with `{{name}}` slots. They are embedded in the binary and served to the kit as
//! the generated module `/__shapes.js` (a default export mapping shape name to source).

use crate::project::{ProjectError, err};
use std::path::{Path, PathBuf};

/// (name, source) of every built-in shape.
const BUILT_IN: &[(&str, &str)] = &[
    ("labelled-box", include_str!("shapes/labelled-box.svg")),
    ("arrow", include_str!("shapes/arrow.svg")),
    ("node", include_str!("shapes/node.svg")),
    ("cells", include_str!("shapes/cells.svg")),
    ("cog", include_str!("shapes/cog.svg")),
    ("lock-key", include_str!("shapes/lock-key.svg")),
    ("card", include_str!("shapes/card.svg")),
    ("cable", include_str!("shapes/cable.svg")),
];

/// The JS module served as `/__shapes.js`: the built-ins, then the project's `shapes/*.svg`
/// (a project definition replaces a built-in of the same name). Also hashed into the render
/// fingerprint (`scene_fingerprint`), so adding, editing or deleting a definition invalidates
/// cached renders. A malformed project shape is an error naming its file and the fix.
pub(crate) fn shapes_module(project: Option<&Path>) -> Result<String, String> {
    let mut defs: Vec<(String, String)> = BUILT_IN
        .iter()
        .map(|(n, s)| (n.to_string(), s.to_string()))
        .collect();
    if let Some(project) = project {
        for (name, src) in load_project(project).map_err(|e| e.to_string())? {
            match defs.iter_mut().find(|(n, _)| *n == name) {
                Some(slot) => slot.1 = src,
                None => defs.push((name, src)),
            }
        }
    }
    let entries: Vec<String> = defs
        .iter()
        .map(|(name, src)| {
            format!(
                "{}: {}",
                serde_json::to_string(name).expect("name serializes"),
                serde_json::to_string(src).expect("source serializes")
            )
        })
        .collect();
    Ok(format!("export default {{{}}};\n", entries.join(", ")))
}

/// Reads and validates `<project>/shapes/*.svg`, sorted by file name, as (name, source). A
/// missing `shapes/` directory is fine; subdirectories and other files are ignored.
pub(crate) fn load_project(project: &Path) -> Result<Vec<(String, String)>, ProjectError> {
    let dir = project.join("shapes");
    let Ok(entries) = std::fs::read_dir(&dir) else {
        return Ok(Vec::new());
    };
    let mut files: Vec<PathBuf> = entries
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "svg") && p.is_file())
        .collect();
    files.sort();
    let mut out = Vec::new();
    for path in files {
        let name = path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or_default()
            .to_string();
        if name.is_empty()
            || !name
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
        {
            return Err(err(
                &path,
                1,
                format!(
                    "shape name {name:?} must use only letters, digits, - and _; rename the file to shapes/<name>.svg"
                ),
            ));
        }
        let src = std::fs::read_to_string(&path)
            .map_err(|e| err(&path, 1, format!("cannot read shape: {e}")))?;
        validate(&src).map_err(|(line, msg)| err(&path, line, msg))?;
        out.push((name, src));
    }
    Ok(out)
}

/// Checks a definition against the format `kit.ts` `parseShape` reads: a leading
/// `<!-- params: a=1 b= -->` header of `key=value` entries, and only declared `{{slots}}` in the
/// body. Returns the declared (key, default) params in header order, or (line, message-with-fix).
fn validate(src: &str) -> Result<Vec<(String, String)>, (usize, String)> {
    let line_of = |offset: usize| src[..offset].matches('\n').count() + 1;
    let header_fix = "add `<!-- params: name=default ... -->` as the first line, listing every {{slot}} with a default";
    let trimmed = src.trim_start();
    let lead = src.len() - trimmed.len();
    let Some(after_open) = trimmed.strip_prefix("<!--") else {
        return Err((1, format!("missing params header; {header_fix}")));
    };
    let Some(after_kw) = after_open.trim_start().strip_prefix("params:") else {
        return Err((
            1,
            format!("first comment is not a params header; {header_fix}"),
        ));
    };
    let Some(close) = after_kw.find("-->") else {
        return Err((
            1,
            "params header is not closed; end it with `-->`".to_string(),
        ));
    };
    let mut declared: Vec<(String, String)> = Vec::new();
    for pair in after_kw[..close].split_whitespace() {
        match pair.split_once('=') {
            Some((k, v))
                if !k.is_empty() && k.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') =>
            {
                declared.push((k.to_string(), v.to_string()))
            }
            _ => {
                return Err((
                    1,
                    format!(
                        "bad params header entry {pair:?}; write each as `name=default` (default may be empty)"
                    ),
                ));
            }
        }
    }
    let body_start = lead + "<!--".len() + (after_open.len() - after_kw.len()) + close + 3;
    let body = &src[body_start..];
    let mut rest = body;
    while let Some(i) = rest.find("{{") {
        let offset = src.len() - rest.len() + i;
        let tail = &rest[i + 2..];
        let Some(end) = tail.find("}}") else {
            return Err((
                line_of(offset),
                "unterminated `{{`; close the slot with `}}`".to_string(),
            ));
        };
        let slot = &tail[..end];
        if slot.is_empty() || !slot.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
            return Err((
                line_of(offset),
                format!("bad slot {{{{{slot}}}}}; slot names use only letters, digits and _"),
            ));
        }
        if !declared.iter().any(|(k, _)| k.as_str() == slot) {
            return Err((
                line_of(offset),
                format!("slot {{{{{slot}}}}} is not declared; add `{slot}=` to the params header"),
            ));
        }
        rest = &tail[end + 2..];
    }
    Ok(declared)
}

/// One shape `shape()` accepts: a built-in preset or a project's `shapes/<name>.svg`.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct ShapeInfo {
    pub name: String,
    /// Declared (key, default) params, in header order. `x`, `y` and `into` are always accepted too.
    pub params: Vec<(String, String)>,
    pub project: bool,
}

/// Params every shape takes besides its own: placement and the element to insert into.
pub(crate) const COMMON_PARAMS: [&str; 3] = ["x", "y", "into"];

impl ShapeInfo {
    /// Every param key `shape()` accepts for this shape.
    pub(crate) fn accepted(&self) -> Vec<&str> {
        COMMON_PARAMS
            .into_iter()
            .chain(self.params.iter().map(|(k, _)| k.as_str()))
            .collect()
    }
}

/// Every shape `shape()` can insert: the presets, then the project's, with a project shape
/// replacing a preset of the same name. Shared by `docs shapes` and the `check` rule so they
/// cannot disagree. A malformed project shape is an error naming its file.
pub(crate) fn catalog(project: Option<&Path>) -> Result<Vec<ShapeInfo>, ProjectError> {
    let mut out: Vec<ShapeInfo> = BUILT_IN
        .iter()
        .map(|(name, src)| ShapeInfo {
            name: name.to_string(),
            params: validate(src).expect("built-in shape is valid"),
            project: false,
        })
        .collect();
    if let Some(project) = project {
        for (name, src) in load_project(project)? {
            let info = ShapeInfo {
                params: validate(&src).expect("load_project validated it"),
                name,
                project: true,
            };
            match out.iter_mut().find(|s| s.name == info.name) {
                Some(slot) => *slot = info,
                None => out.push(info),
            }
        }
    }
    Ok(out)
}

/// The `docs shapes` text: one line per shape with its source and every accepted param.
pub(crate) fn docs_text(shapes: &[ShapeInfo]) -> String {
    let mut text = String::from(
        "Shapes for shape(scene, name, params). Every shape also takes x, y and into; a param in\n\
         [brackets] shows its default. Add your own as shapes/<name>.svg (a file named like a preset\n\
         replaces it).\n\n",
    );
    for s in shapes {
        let kind = if s.project { "project" } else { "preset" };
        let params: Vec<String> = s
            .params
            .iter()
            .map(|(k, v)| {
                if v.is_empty() {
                    k.clone()
                } else {
                    format!("{k} [{v}]")
                }
            })
            .collect();
        text.push_str(&format!("  {} ({kind}): {}\n", s.name, params.join(", ")));
    }
    text
}

/// `explainer docs shapes`: presets plus the `shapes/` of the project at `dir`.
pub(crate) fn docs_reply(dir: &Path) -> Result<belay_cli::ContractReply, ProjectError> {
    Ok(belay_cli::ContractReply::Body(docs_text(&catalog(Some(
        dir,
    ))?)))
}

/// Up to three of `candidates` closest to `name` by edit distance (ties alphabetical), for a
/// "nearest: a, b" hint.
pub(crate) fn nearest<'a>(name: &str, candidates: &[&'a str]) -> Vec<&'a str> {
    let mut scored: Vec<(usize, &str)> = candidates
        .iter()
        .map(|c| (edit_distance(name, c), *c))
        .collect();
    scored.sort();
    scored.into_iter().take(3).map(|(_, c)| c).collect()
}

fn edit_distance(a: &str, b: &str) -> usize {
    let b: Vec<char> = b.chars().collect();
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, ca) in a.chars().enumerate() {
        let mut prev = row[0];
        row[0] = i + 1;
        for (j, cb) in b.iter().enumerate() {
            let cur = row[j + 1];
            row[j + 1] = (prev + usize::from(ca != *cb)).min(row[j] + 1).min(cur + 1);
            prev = cur;
        }
    }
    row[b.len()]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn project_with(files: &[(&str, &str)]) -> tempfile::TempDir {
        let t = tempfile::tempdir().unwrap();
        std::fs::create_dir(t.path().join("shapes")).unwrap();
        for (n, c) in files {
            std::fs::write(t.path().join("shapes").join(n), c).unwrap();
        }
        t
    }

    fn module_json(m: &str) -> serde_json::Value {
        let json = m
            .strip_prefix("export default ")
            .and_then(|s| s.strip_suffix(";\n"))
            .expect("module shape");
        serde_json::from_str(json).expect("object literal is JSON")
    }

    #[test]
    fn module_exports_all_presets_as_json_strings() {
        let v = module_json(&shapes_module(None).unwrap());
        for name in [
            "labelled-box",
            "arrow",
            "node",
            "cells",
            "cog",
            "lock-key",
            "card",
            "cable",
        ] {
            let src = v[name].as_str().unwrap_or_else(|| panic!("{name} missing"));
            assert!(
                src.starts_with("<!-- params:"),
                "{name} has a params header"
            );
        }
    }

    #[test]
    fn built_ins_pass_the_project_rules() {
        for (name, src) in BUILT_IN {
            validate(src).unwrap_or_else(|(l, m)| panic!("{name}:{l}: {m}"));
        }
    }

    #[test]
    fn project_shape_is_added_and_overrides_a_built_in() {
        let t = project_with(&[
            ("mine.svg", "<!-- params: r=5 --><circle r=\"{{r}}\"/>"),
            ("arrow.svg", "<!-- params: --><g/>"),
            ("notes.txt", "ignored"),
        ]);
        let v = module_json(&shapes_module(Some(t.path())).unwrap());
        assert!(v["mine"].as_str().unwrap().contains("circle"));
        assert_eq!(v["arrow"], "<!-- params: --><g/>");
        assert!(v["card"].is_string(), "other built-ins remain");
    }

    #[test]
    fn missing_shapes_dir_is_fine() {
        let t = tempfile::tempdir().unwrap();
        assert!(shapes_module(Some(t.path())).is_ok());
    }

    #[test]
    fn malformed_shapes_name_the_file_and_the_fix() {
        for (src, fix) in [
            ("<g/>", "add `<!-- params:"),
            ("<!-- params: a --><g/>", "name=default"),
            ("<!-- params: a=1 --><g x=\"{{b}}\"/>", "add `b=`"),
            ("<!-- params: a=1 <g/>", "end it with `-->`"),
            ("<!-- params: a=1 --><g x=\"{{a\"/>", "close the slot"),
        ] {
            let t = project_with(&[("bad.svg", src)]);
            let e = shapes_module(Some(t.path())).unwrap_err();
            assert!(e.contains("shapes/bad.svg"), "{e}");
            assert!(e.contains(fix), "{src}: {e}");
        }
    }

    #[test]
    fn bad_file_name_is_rejected() {
        let t = project_with(&[("my shape.svg", "<!-- params: --><g/>")]);
        let e = shapes_module(Some(t.path())).unwrap_err();
        assert!(e.contains("rename the file"), "{e}");
    }

    #[test]
    fn catalog_lists_presets_and_project_shapes_with_params() {
        let t = project_with(&[
            ("dot.svg", "<!-- params: r=5 fill= --><circle r=\"{{r}}\"/>"),
            ("arrow.svg", "<!-- params: len=9 --><g/>"),
        ]);
        let c = catalog(Some(t.path())).unwrap();
        let get = |n: &str| c.iter().find(|s| s.name == n).unwrap();
        assert!(!get("node").project);
        assert_eq!(
            get("dot").params,
            [("r".into(), "5".into()), ("fill".into(), "".into())]
        );
        // A project shape replaces the preset of the same name.
        assert!(get("arrow").project);
        assert_eq!(c.iter().filter(|s| s.name == "arrow").count(), 1);
        let text = docs_text(&c);
        assert!(text.contains("dot (project): r [5], fill"), "{text}");
        assert!(text.contains("node (preset): r [28]"), "{text}");
    }

    #[test]
    fn nearest_ranks_by_distance_then_name() {
        assert_eq!(
            nearest("cabel", &["cog", "cable", "card"]),
            ["cable", "card", "cog"]
        );
        assert_eq!(nearest("x", &["a", "b", "c", "d"]), ["a", "b", "c"]);
    }
}
