//! In-process TypeScript type stripping.
//!
//! `strip_types` turns a TypeScript module into JavaScript the browser can run,
//! and hides every oxc allocator and option behind one function. Only types are
//! removed: no syntax is lowered, ES module syntax is kept, and nothing is
//! minified.
//!
//! Decision on runtime-emitting TypeScript: `enum` and `namespace` are
//! supported, because the oxc transformer lowers them to plain JavaScript that
//! depends only on the source. `import type` and `export type` are dropped.
//! Syntax errors and semantic errors (for example a duplicate declaration) are
//! rejected with a `StripError` that carries the rendered diagnostic, with line
//! and column.

use oxc_allocator::Allocator;
use oxc_codegen::Codegen;
use oxc_parser::Parser;
use oxc_semantic::SemanticBuilder;
use oxc_span::SourceType;
use oxc_transformer::{TransformOptions, Transformer};
use std::path::Path;

#[derive(Debug, thiserror::Error)]
pub enum StripError {
    #[error("{filename}: unsupported file name for a TypeScript module")]
    SourceType { filename: String },
    #[error("{filename}: {stage} error\n{details}")]
    Diagnostics {
        filename: String,
        stage: &'static str,
        details: String,
    },
}

/// Both causes are bad TypeScript input.
impl belay_core::Categorize for StripError {
    fn category(&self) -> belay_core::Category {
        belay_core::Category::Invalid
    }
}

/// The module dialect for a TypeScript file name (`.ts`, `.mts`, `.tsx`).
pub(crate) fn typescript_source_type(filename: &str) -> Result<SourceType, StripError> {
    SourceType::from_path(Path::new(filename))
        .ok()
        .filter(|t| t.is_typescript())
        .map(|t| t.with_module(true))
        .ok_or_else(|| StripError::SourceType {
            filename: filename.to_string(),
        })
}

/// 1-based line and column (in characters) of a byte `offset` into `source`.
pub(crate) fn line_col(source: &str, offset: u32) -> (usize, usize) {
    let before = &source[..(offset as usize).min(source.len())];
    let line = before.matches('\n').count() + 1;
    let col = before.rsplit('\n').next().map_or(0, |s| s.chars().count()) + 1;
    (line, col)
}

/// Strip the types from TypeScript `source`. `filename` selects the dialect by
/// extension (`.ts`, `.mts`, `.tsx`) and appears in error messages.
pub fn strip_types(source: &str, filename: &str) -> Result<String, StripError> {
    let path = Path::new(filename);
    let source_type = typescript_source_type(filename)?;

    let fail = |stage: &'static str, diagnostics: Vec<_>| -> StripError {
        let details = diagnostics
            .into_iter()
            .map(|d: oxc_diagnostics::OxcDiagnostic| {
                // The rendered snippet has no file name, so lead with `file:line:col`.
                let at = d.labels.first().map(|l| {
                    let (line, col) = line_col(source, l.offset());
                    format!("{filename}:{line}:{col}")
                });
                let text = d.render_with_source_code(source);
                match at {
                    Some(at) => format!("{at}\n{text}"),
                    None => text,
                }
            })
            .collect::<Vec<_>>()
            .join("\n");
        StripError::Diagnostics {
            filename: filename.to_string(),
            stage,
            details,
        }
    };

    let allocator = Allocator::default();
    let parsed = Parser::new(&allocator, source, source_type).parse();
    if !parsed.diagnostics.is_empty() {
        return Err(fail("parse", parsed.diagnostics.into_iter().collect()));
    }
    let mut program = parsed.program;

    let semantic = SemanticBuilder::new()
        .with_excess_capacity(2.0)
        .with_enum_eval(true)
        .build(&program);
    if !semantic.diagnostics.is_empty() {
        return Err(fail("semantic", semantic.diagnostics.into_iter().collect()));
    }
    let scoping = semantic.semantic.into_scoping();

    let transformed = Transformer::new(&allocator, path, &TransformOptions::default())
        .build_with_scoping(scoping, &mut program);
    if !transformed.diagnostics.is_empty() {
        return Err(fail(
            "transform",
            transformed.diagnostics.into_iter().collect(),
        ));
    }

    Ok(Codegen::new().build(&program).code)
}

#[cfg(test)]
#[allow(
    clippy::disallowed_methods,
    clippy::disallowed_macros,
    reason = "tests gate on EXPLAINER_BROWSER/ffmpeg from the environment and report skips on stderr; there is no adapter in test code"
)]
mod tests {
    use super::*;

    fn strip(src: &str) -> String {
        strip_types(src, "scene.ts").unwrap()
    }

    #[test]
    fn removes_annotations_and_interfaces() {
        let out = strip(
            "interface Pt { x: number }\nexport function f(p: Pt, n: number = 1): number { return p.x + n; }\n",
        );
        assert!(!out.contains("interface"), "{out}");
        assert!(!out.contains(": number"), "{out}");
        assert!(out.contains("export function f(p, n = 1)"), "{out}");
    }

    #[test]
    fn removes_as_and_satisfies() {
        let out = strip(
            "const a = (document.body as HTMLElement);\nconst b = { k: 1 } satisfies Record<string, number>;\n",
        );
        assert!(!out.contains(" as "), "{out}");
        assert!(!out.contains("satisfies"), "{out}");
        assert!(out.contains("document.body"), "{out}");
    }

    #[test]
    fn drops_type_only_imports_and_keeps_value_imports() {
        let out = strip(
            "import type { A } from './a';\nimport { b } from './b.js';\nexport const c = b;\n",
        );
        assert!(!out.contains("./a"), "{out}");
        assert!(out.contains("import { b } from \"./b.js\""), "{out}");
    }

    #[test]
    fn keeps_esm_and_does_not_lower_syntax() {
        let out = strip(
            "export default { mount(root: ShadowRoot) { const x = root?.host ?? null; } };\n",
        );
        assert!(out.contains("export default"), "{out}");
        assert!(out.contains("?.") && out.contains("??"), "{out}");
    }

    #[test]
    fn enums_are_supported_and_emit_javascript() {
        let out = strip("enum Mode { A, B = 5 }\nexport const m = Mode.B;\n");
        assert!(!out.contains("enum Mode"), "{out}");
        assert!(out.contains("Mode"), "{out}");
    }

    #[test]
    fn syntax_error_reports_location() {
        let err = strip_types("const x: = 1;\n", "bad.ts").unwrap_err();
        let msg = err.to_string();
        assert!(msg.contains("bad.ts"), "{msg}");
        assert!(msg.contains("parse error"), "{msg}");
        assert!(
            msg.contains("bad.ts:1:10"),
            "line and column missing: {msg}"
        );
    }

    #[test]
    fn javascript_file_name_is_rejected() {
        assert!(matches!(
            strip_types("export {}", "scene.js"),
            Err(StripError::SourceType { .. })
        ));
    }

    /// Every committed scene-shaped `.ts` file: the fixtures, the idioms fixture's
    /// sibling module, and the embedded kit.
    fn committed_ts_files() -> Vec<std::path::PathBuf> {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"));
        let mut files = vec![root.join("src/kit.ts")];
        for entry in std::fs::read_dir(root.join("tests/fixtures")).unwrap() {
            let dir = entry.unwrap().path();
            if !dir.is_dir() {
                continue;
            }
            for file in std::fs::read_dir(&dir).unwrap() {
                let file = file.unwrap().path();
                if file.extension().is_some_and(|e| e == "ts") {
                    files.push(file);
                }
            }
        }
        files.sort();
        files
    }

    /// Strips `path` and asserts the output is plain JavaScript: it must parse as an
    /// ES module, so any surviving TypeScript syntax is a parse error.
    fn assert_strips_to_javascript(path: &Path) -> String {
        let source = std::fs::read_to_string(path).unwrap();
        let name = path.file_name().unwrap().to_str().unwrap();
        let out = strip_types(&source, name)
            .unwrap_or_else(|e| panic!("{} failed to strip: {e}", path.display()));
        let allocator = Allocator::default();
        let parsed = Parser::new(&allocator, &out, SourceType::mjs()).parse();
        assert!(
            parsed.diagnostics.is_empty(),
            "{} stripped output is not plain JavaScript: {:?}\n{out}",
            path.display(),
            parsed.diagnostics
        );
        out
    }

    #[test]
    fn every_committed_scene_and_the_kit_strip_to_plain_javascript() {
        let files = committed_ts_files();
        assert!(files.len() > 5, "found too few files: {files:?}");
        for file in files {
            assert_strips_to_javascript(&file);
        }
    }

    #[test]
    fn pilot_idioms_fixture_keeps_values_and_loses_types() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/strip-pilot-idioms");
        let out = assert_strips_to_javascript(&dir.join("scene.ts"));
        for kept in [
            "import { pick, pt, PALETTE } from \"./helpers.ts\"",
            "import { rise } from \"/__kit.js\"",
            "export default",
            "class Counter",
            "this.step",
            "createElement(\"div\")",
            "rise(scene, el",
        ] {
            assert!(out.contains(kept), "missing {kept:?}:\n{out}");
        }
        for gone in [
            "import type",
            "SceneLike",
            "interface",
            "satisfies",
            " as ",
            "readonly",
            "private",
            "ShadowRoot",
            ": number",
            "Record<",
            "Box",
            "Point",
            "s.size!",
            "b.size!",
        ] {
            assert!(!out.contains(gone), "{gone:?} survived:\n{out}");
        }
        let helpers = assert_strips_to_javascript(&dir.join("helpers.ts"));
        assert!(helpers.contains("export function pick("), "{helpers}");
        assert!(!helpers.contains("interface"), "{helpers}");
        assert!(!helpers.contains("extends"), "{helpers}");
    }

    /// Strips every `.ts` under examples/pilot/port when the work content is checked
    /// out (it is never committed), so a local run covers the real ported scenes.
    #[test]
    fn ported_pilot_scenes_strip_when_present() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/pilot/port");
        if !dir.is_dir() {
            eprintln!("skipping: {} not present", dir.display());
            return;
        }
        let mut stack = vec![dir];
        let mut count = 0;
        while let Some(d) = stack.pop() {
            for entry in std::fs::read_dir(&d).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    stack.push(path);
                } else if path.extension().is_some_and(|e| e == "ts") {
                    assert_strips_to_javascript(&path);
                    count += 1;
                }
            }
        }
        eprintln!("stripped {count} ported pilot files");
    }
}
