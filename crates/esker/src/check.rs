//! Static deny-list rules for scene code (PLAN "Authoring deny list").
//!
//! `scan` parses each scene's `scene.ts` with oxc and reports every use of something that makes a
//! frame depend on render order or wall-clock time. It is purely static: only AST calls and
//! literals are looked at, so a rule name in a comment or as a property of an unrelated object
//! does not fire. HTML and CSS embedded in string and template literals are covered by a text
//! scan of the literal.
//!
//! `RULES` is the single table of codes. Later checks (the in-page traps, `docs`) reuse it.
//! The deny-list row "a `seek` that awaits a worker which never replies" cannot be found
//! statically; it stays with the in-page timeout (EXP-4.3) and has no code here.
//!
//! Known limit: a call is matched by name (`setTimeout`, `window.setTimeout`,
//! `globalThis.setTimeout`), so a local binding that shadows a global is still reported.

use oxc_allocator::Allocator;
use oxc_ast::ast::*;
use oxc_ast_visit::{Visit, walk};
use oxc_parser::Parser;
use serde::Serialize;
use std::path::{Path, PathBuf};

use crate::project::Video;
use crate::shapes::{ShapeInfo, nearest};
use crate::strip::{line_col, typescript_source_type};
use crate::style::{ColorToken, parse_color};

pub struct Rule {
    pub code: &'static str,
    pub reason: &'static str,
    pub use_instead: &'static str,
}

pub const RULES: &[Rule] = &[
    Rule {
        code: "EX-PARSE",
        reason: "scene.ts does not parse",
        use_instead: "fix the syntax error",
    },
    Rule {
        code: "EX-TYPE",
        reason: "scene has a TypeScript type error",
        use_instead: "fix the type error; see `esker docs types`",
    },
    Rule {
        code: "EX-NO-SCENE",
        reason: "scenes/<id>/scene.ts is missing or unreadable",
        use_instead: "create the file",
    },
    Rule {
        code: "EX-RAF",
        reason: "requestAnimationFrame loops make frames depend on order (a paint wait inside seek is allowed)",
        use_instead: "seek(t)",
    },
    Rule {
        code: "EX-TIMER",
        reason: "setTimeout and setInterval make frames depend on order",
        use_instead: "at: delays",
    },
    Rule {
        code: "EX-CLOCK",
        reason: "Date.now, performance.now and new Date() read the wall clock",
        use_instead: "the t passed to seek",
    },
    Rule {
        code: "EX-RANDOM",
        reason: "Math.random differs per process",
        use_instead: "scene.random()",
    },
    Rule {
        code: "EX-AUTOPLAY",
        reason: "autoplaying media makes frames depend on order",
        use_instead: "the video helper, which seeks it",
    },
    Rule {
        code: "EX-ANIMATED-IMAGE",
        reason: "animated GIF, APNG and WebP play in real time",
        use_instead: "a video, or a sprite drawn in seek",
    },
    Rule {
        code: "EX-SCROLL-TIMELINE",
        reason: "a time cannot be assigned to scroll-driven animations",
        use_instead: "set the scroll position from seek",
    },
    Rule {
        code: "EX-WORKER-FREE",
        reason: "a worker that runs its own timers posts frames out of order",
        use_instead: "compute in seek, or await a worker reply inside seek",
    },
    Rule {
        code: "EX-WORKER-FILE",
        reason: "new Worker(\"file.js\") throws on a file:// page",
        use_instead: "a Blob worker, or no worker",
    },
    Rule {
        code: "EX-ANIM-IN-SEEK",
        reason: "animations or transitions started during seek depend on visit order",
        use_instead: "create them in mount",
    },
    Rule {
        code: "EX-NETWORK",
        reason: "remote content changes between renders",
        use_instead: "local files",
    },
    Rule {
        code: "EX-SHADOW-CLOSED",
        reason: "the runtime cannot reach animations in a closed shadow root",
        use_instead: "an open shadow root",
    },
    Rule {
        code: "EX-IFRAME",
        reason: "iframes are untested",
        use_instead: "inline the content",
    },
    Rule {
        code: "EX-SHAPE",
        reason: "shape() names a shape or param that does not exist (checked for literal names and keys)",
        use_instead: "a listed shape and its params: esker docs shapes",
    },
    Rule {
        code: "EX-CONNECT",
        reason: "connect() is given a side that does not exist (checked for a literal side)",
        use_instead: "one of top, right, bottom, left, auto",
    },
    Rule {
        code: "EX-IMPORT",
        reason: "a relative import resolves to a file the scene server does not serve (it serves scenes/<id>/ and the project's lib/) or that does not exist",
        use_instead: "move shared code to lib/ and import it as \"../lib/<file>.ts\", or copy it into the scene directory",
    },
    Rule {
        code: "EX-SVG-COLOR",
        reason: "a hard-coded colour in SVG ignores the style (checked only when video.toml sets a style). Opt out per element with a data-raw-color attribute, or per line with `// esker-allow EX-SVG-COLOR` on the source line above",
        use_instead: "a style colour token: var(--name)",
    },
];

pub(crate) fn rule(code: &str) -> &'static Rule {
    RULES
        .iter()
        .find(|r| r.code == code)
        .unwrap_or_else(|| panic!("no rule {code}"))
}

#[derive(Debug, Clone, PartialEq, Serialize, schemars::JsonSchema)]
pub struct Finding {
    pub code: &'static str,
    /// The scene's id, or `lib` for a type error in the project's shared `lib/`.
    pub scene: String,
    pub file: String,
    pub line: usize,
    pub col: usize,
    pub message: String,
    pub use_instead: &'static str,
}

/// The `check --json` document.
#[derive(Serialize, schemars::JsonSchema)]
pub struct CheckOutput {
    pub findings: Vec<Finding>,
    pub typecheck: TypeCheck,
    /// Loudness of each scene's take, in scene order; scenes with no take WAV are left out.
    pub takes: Vec<crate::speech::TakeReport>,
}

/// Whether the TypeScript check ran. `skipped` is the reason when it did not.
#[derive(Serialize, schemars::JsonSchema)]
pub struct TypeCheck {
    pub ran: bool,
    pub checker: Option<String>,
    pub skipped: Option<String>,
}

/// A rule hit at a byte offset of one source file.
#[derive(Debug, PartialEq)]
pub(crate) struct Hit {
    pub code: &'static str,
    pub offset: u32,
    pub message: String,
}

/// Scan every scene of `video` under project directory `dir`. Findings are in scene order, then
/// source order.
pub fn scan(dir: &Path, video: &Video) -> Vec<Finding> {
    let style_tokens = video.style.as_ref().map(|s| s.color_tokens());
    let tokens = style_tokens.as_deref().filter(|t| !t.is_empty());
    // A project whose shapes/ fails to load already fails at project load; fall back to presets.
    let shapes = crate::shapes::catalog(Some(dir))
        .or_else(|_| crate::shapes::catalog(None))
        .unwrap_or_default();
    let mut out = Vec::new();
    for scene in &video.scenes {
        let scene_dir = dir.join("scenes").join(&scene.id);
        let path = scene_dir.join("scene.ts");
        let file = path.display().to_string();
        let finding = |hit: &Hit, line: usize, col: usize| Finding {
            code: hit.code,
            scene: scene.id.clone(),
            file: file.clone(),
            line,
            col,
            message: hit.message.clone(),
            use_instead: rule(hit.code).use_instead,
        };
        let source = match std::fs::read_to_string(&path) {
            Ok(s) => s,
            Err(e) => {
                let hit = Hit {
                    code: "EX-NO-SCENE",
                    offset: 0,
                    message: format!("cannot read {file}: {e}"),
                };
                out.push(finding(&hit, 1, 1));
                continue;
            }
        };
        // Local asset references resolve against the scene directory, then the project.
        let roots = [scene_dir.clone(), dir.to_path_buf()];
        for hit in scan_source(&source, &roots, tokens, Some(&shapes)) {
            let (line, col) = line_col(&source, hit.offset);
            out.push(finding(&hit, line, col));
        }
        // Imports: scene.ts, then every local file it reaches that the server serves.
        let mut queue = vec![(path.clone(), Vec::<String>::new(), source)];
        let mut seen = vec![path.clone()];
        while let Some((file_path, url_dir, src)) = queue.pop() {
            let file_name = file_path.display().to_string();
            for imp in scan_imports(&src, &url_dir, &scene_dir, dir) {
                if let Some(h) = &imp.hit {
                    let (line, col) = line_col(&src, h.offset);
                    out.push(Finding {
                        code: h.code,
                        scene: scene.id.clone(),
                        file: file_name.clone(),
                        line,
                        col,
                        message: h.message.clone(),
                        use_instead: rule(h.code).use_instead,
                    });
                } else if imp.target.extension().is_some_and(|e| e == "ts")
                    && !seen.contains(&imp.target)
                    && let Ok(text) = std::fs::read_to_string(&imp.target)
                {
                    seen.push(imp.target.clone());
                    let mut url_dir = imp.url;
                    url_dir.pop();
                    queue.push((imp.target, url_dir, text));
                }
            }
        }
    }
    out
}

/// Scan one scene's TypeScript source. `roots` are the directories local asset references are
/// looked up in. `tokens` are the style's colour tokens; `None` turns EX-SVG-COLOR off. `shapes`
/// are the shapes `shape()` accepts; `None` turns EX-SHAPE off. Hits come back in source order.
pub(crate) fn scan_source(
    source: &str,
    roots: &[PathBuf],
    tokens: Option<&[ColorToken]>,
    shapes: Option<&[ShapeInfo]>,
) -> Vec<Hit> {
    let source_type = typescript_source_type("scene.ts").expect("scene.ts is TypeScript");
    let allocator = Allocator::default();
    let parsed = Parser::new(&allocator, source, source_type).parse();
    if let Some(d) = parsed.diagnostics.first() {
        return vec![Hit {
            code: "EX-PARSE",
            offset: d.labels.first().map_or(0, |l| l.offset()),
            message: d.message.to_string(),
        }];
    }
    let mut scanner = Scanner {
        source,
        roots,
        tokens,
        shapes,
        hits: Vec::new(),
        seek_depth: 0,
        svg_open: false,
        template_depth: 0,
    };
    scanner.visit_program(&parsed.program);
    let mut hits = scanner.hits;
    hits.sort_by_key(|h| h.offset);
    hits
}

/// One relative import of a source file: where it lands and, when the server cannot serve it,
/// the EX-IMPORT hit.
struct ImportRef {
    target: PathBuf,
    /// The URL path components below the scene root.
    url: Vec<String>,
    hit: Option<Hit>,
}

/// Collects the string specifier of every value import, re-export and dynamic `import("...")`.
struct ImportCollector {
    /// (specifier, byte offset of the specifier)
    found: Vec<(String, u32)>,
}

impl<'a> Visit<'a> for ImportCollector {
    fn visit_import_declaration(&mut self, it: &ImportDeclaration<'a>) {
        let all_types = it.specifiers.as_ref().is_some_and(|s| {
            !s.is_empty()
                && s.iter().all(|s| match s {
                    ImportDeclarationSpecifier::ImportSpecifier(i) => i.import_kind.is_type(),
                    _ => false,
                })
        });
        if !it.import_kind.is_type() && !all_types {
            self.found
                .push((it.source.value.display().to_string(), it.source.span.start));
        }
    }
    fn visit_export_from_declaration(&mut self, it: &ExportFromDeclaration<'a>) {
        if !it.export_kind.is_type() {
            self.found
                .push((it.source.value.display().to_string(), it.source.span.start));
        }
    }
    fn visit_export_all_declaration(&mut self, it: &ExportAllDeclaration<'a>) {
        if !it.export_kind.is_type() {
            self.found
                .push((it.source.value.display().to_string(), it.source.span.start));
        }
    }
    fn visit_import_expression(&mut self, it: &ImportExpression<'a>) {
        if let Expression::StringLiteral(s) = it.source.get_inner_expression() {
            self.found
                .push((s.value.display().to_string(), s.span.start));
        }
        walk::walk_import_expression(self, it);
    }
}

/// Where the scene server finds the URL path `url` (components below the scene root): the
/// project's `lib/` for `lib/...` unless the scene has a `lib/` directory of its own, else the
/// scene directory. Mirrors `stage::scene_server`.
fn served_path(url: &[String], scene_dir: &Path, project: &Path) -> PathBuf {
    match url.split_first() {
        Some((first, rest)) if first == "lib" && !scene_dir.join("lib").exists() => {
            rest.iter().fold(project.join("lib"), |p, c| p.join(c))
        }
        _ => url.iter().fold(scene_dir.to_path_buf(), |p, c| p.join(c)),
    }
}

/// Resolves `spec` against the URL directory `url_dir` the way the browser does for a page at the
/// scene root (render) or at `/scene/<id>/` (preview): `..` pops a component, and one `..` past
/// the root followed by `lib` reaches the shared `lib/` in both modes. Anything else that climbs
/// past the root lands somewhere only one of the modes serves, so it is `None`.
fn resolve_import(url_dir: &[String], spec: &str) -> Option<Vec<String>> {
    let mut stack: Vec<String> = url_dir.to_vec();
    let mut underflow = 0;
    for part in spec.split('/') {
        match part {
            "." | "" => {}
            ".." => {
                if stack.pop().is_none() {
                    underflow += 1;
                }
            }
            name => {
                if underflow == 0 {
                    stack.push(name.to_string());
                } else if underflow == 1 && stack.is_empty() && name == "lib" {
                    stack.push(name.to_string());
                    underflow = 0;
                } else {
                    return None;
                }
            }
        }
    }
    (underflow == 0).then_some(stack)
}

/// EX-IMPORT for the relative imports of `source`, a file at URL directory `url_dir` of the scene
/// in `scene_dir` (project `project`). The scene server serves `scene_dir` and `<project>/lib/`;
/// a relative import that resolves anywhere else, or to a missing file, fails at runtime with a
/// generic browser error. Bare and remote specifiers are ignored (EX-NETWORK covers remote), as
/// are type-only imports, which are erased before the page sees them. A file that does not parse
/// yields nothing (EX-PARSE reports it).
fn scan_imports(
    source: &str,
    url_dir: &[String],
    scene_dir: &Path,
    project: &Path,
) -> Vec<ImportRef> {
    let source_type = typescript_source_type("scene.ts").expect("scene.ts is TypeScript");
    let allocator = Allocator::default();
    let parsed = Parser::new(&allocator, source, source_type).parse();
    if !parsed.diagnostics.is_empty() {
        return Vec::new();
    }
    let mut collector = ImportCollector { found: Vec::new() };
    collector.visit_program(&parsed.program);

    collector
        .found
        .into_iter()
        .filter(|(spec, _)| spec.starts_with("./") || spec.starts_with("../"))
        .map(|(spec, offset)| {
            let url = resolve_import(url_dir, &spec);
            let target = url
                .as_deref()
                .map(|u| served_path(u, scene_dir, project))
                .unwrap_or_default();
            let message = if url.is_none() {
                Some(format!(
                    "import \"{spec}\" resolves outside scenes/<id>/ and lib/, so the scene server does not serve it"
                ))
            } else if !target.is_file() {
                Some(format!(
                    "import \"{spec}\" does not exist (imports need the full file name, such as \"./helper.ts\")"
                ))
            } else {
                None
            };
            ImportRef {
                target,
                url: url.unwrap_or_default(),
                hit: message.map(|message| Hit {
                    code: "EX-IMPORT",
                    offset,
                    message,
                }),
            }
        })
        .collect()
}

const SVG_SHAPES: [&str; 8] = [
    "rect", "circle", "path", "g", "line", "ellipse", "polygon", "stop",
];

struct Scanner<'s> {
    source: &'s str,
    roots: &'s [PathBuf],
    tokens: Option<&'s [ColorToken]>,
    shapes: Option<&'s [ShapeInfo]>,
    hits: Vec<Hit>,
    /// How many `seek` methods the walk is inside.
    seek_depth: usize,
    /// Inside an `<svg>` opened by an earlier piece of the template literal being walked.
    svg_open: bool,
    /// How many template literals the walk is inside.
    template_depth: usize,
}

/// `name` for `name` or `window.name` / `globalThis.name` / `self.name`.
fn global_name(e: &Expression) -> Option<String> {
    let e = e.get_inner_expression();
    if let Expression::Identifier(i) = e {
        return Some(i.name.to_string());
    }
    let m = e.as_member_expression()?;
    match m.object().get_inner_expression() {
        Expression::Identifier(o)
            if matches!(o.name.as_str(), "window" | "globalThis" | "self") =>
        {
            m.static_property_name().map(|s| s.display().to_string())
        }
        _ => None,
    }
}

/// `(object, property)` for `object.property` with a plain identifier as the object.
fn simple_member(e: &Expression) -> Option<(String, String)> {
    let m = e.get_inner_expression().as_member_expression()?;
    let Expression::Identifier(o) = m.object().get_inner_expression() else {
        return None;
    };
    Some((
        o.name.to_string(),
        m.static_property_name()?.display().to_string(),
    ))
}

fn first_str_arg<'x>(args: &'x [Argument<'x>]) -> Option<String> {
    match args.first()? {
        Argument::StringLiteral(s) => Some(s.value.display().to_string()),
        Argument::TemplateLiteral(t) => t.single_quasi().map(|q| q.display().to_string()),
        _ => None,
    }
}

impl<'s> Scanner<'s> {
    fn hit(&mut self, code: &'static str, offset: u32, message: impl Into<String>) {
        self.hits.push(Hit {
            code,
            offset,
            message: message.into(),
        });
    }

    /// EX-SHAPE for `shape(scene, "name", { key: ... })`: an unknown literal shape name, or a literal
    /// param key the shape does not declare. Non-literal names, computed keys and spreads are
    /// skipped (not knowable here).
    fn check_shape_call(&mut self, it: &CallExpression) {
        let Some(shapes) = self.shapes else { return };
        let Expression::Identifier(callee) = it.callee.get_inner_expression() else {
            return;
        };
        if callee.name != "shape" {
            return;
        }
        let Some(Argument::StringLiteral(name)) = it.arguments.get(1) else {
            return;
        };
        let name_str = name.value.display().to_string();
        let Some(info) = shapes.iter().find(|s| s.name == name_str) else {
            let names: Vec<&str> = shapes.iter().map(|s| s.name.as_str()).collect();
            let near = nearest(&name_str, &names).join(", ");
            self.hit(
                "EX-SHAPE",
                name.span.start,
                format!("unknown shape \"{name_str}\"; nearest: {near}"),
            );
            return;
        };
        let Some(Argument::ObjectExpression(params)) = it.arguments.get(2) else {
            return;
        };
        let accepted = info.accepted();
        for p in &params.properties {
            let ObjectPropertyKind::ObjectProperty(p) = p else {
                continue;
            };
            let Some(key) = p.key.static_name().map(|k| k.display().to_string()) else {
                continue;
            };
            if !accepted.contains(&key.as_str()) {
                let near = nearest(&key, &accepted).join(", ");
                self.hit(
                    "EX-SHAPE",
                    p.span.start,
                    format!("shape \"{name_str}\" has no param \"{key}\"; nearest: {near}"),
                );
            }
        }
    }

    /// EX-CONNECT for `connect(scene, a, b, { side: "<literal>" })`: a literal side that is not
    /// one of top/right/bottom/left/auto. Non-literal arguments are skipped.
    fn check_connect_call(&mut self, it: &CallExpression) {
        let Expression::Identifier(callee) = it.callee.get_inner_expression() else {
            return;
        };
        if callee.name != "connect" {
            return;
        }
        let Some(Argument::ObjectExpression(opts)) = it.arguments.get(3) else {
            return;
        };
        for p in &opts.properties {
            let ObjectPropertyKind::ObjectProperty(p) = p else {
                continue;
            };
            if p.key.static_name().is_none_or(|k| k != "side") {
                continue;
            }
            let Expression::StringLiteral(v) = p.value.get_inner_expression() else {
                continue;
            };
            let side = v.value.display().to_string();
            const SIDES: [&str; 5] = ["top", "right", "bottom", "left", "auto"];
            if !SIDES.contains(&side.as_str()) {
                let near = nearest(&side, &SIDES).join(", ");
                self.hit(
                    "EX-CONNECT",
                    v.span.start,
                    format!("unknown side \"{side}\"; nearest: {near}"),
                );
            }
        }
    }

    fn in_seek(&self) -> bool {
        self.seek_depth > 0
    }

    /// Text scan of one string or template piece. `base` is the byte offset of `text` in the
    /// source.
    fn scan_text(&mut self, text: &str, base: u32) {
        let lower = text.to_ascii_lowercase();
        let at = |i: usize| base + i as u32;

        for (i, _) in lower.match_indices("autoplay") {
            self.hit(
                "EX-AUTOPLAY",
                at(i),
                "autoplay media plays in real time".to_string(),
            );
        }
        for (i, _) in lower.match_indices("<iframe") {
            self.hit("EX-IFRAME", at(i), "iframe in markup".to_string());
        }
        for needle in ["animation-timeline", "scroll-timeline", "view-timeline"] {
            for (i, _) in lower.match_indices(needle) {
                self.hit(
                    "EX-SCROLL-TIMELINE",
                    at(i),
                    format!("CSS {needle} is scroll-driven"),
                );
            }
        }
        for (i, ext) in image_extension_hits(&lower) {
            self.hit(
                "EX-ANIMATED-IMAGE",
                at(i),
                format!("{ext} images can animate in real time"),
            );
        }
        for (i, _) in lower.match_indices("data:image/gif") {
            self.hit("EX-ANIMATED-IMAGE", at(i), "inline GIF".to_string());
        }
        for needle in ["http://", "https://"] {
            for (i, _) in lower.match_indices(needle) {
                if remote_url_context(&lower, i) {
                    self.hit("EX-NETWORK", at(i), "remote URL".to_string());
                }
            }
        }
        self.scan_local_assets(text, base);
        self.scan_svg_colors(text, &lower, base);
    }

    /// The byte ranges of `lower` that hold SVG markup, and whether an SVG is still open at the
    /// end of the piece. `open` says the piece starts inside an `<svg>` begun in an earlier
    /// piece of the same template literal (an SVG split by `${}`). Outside an SVG, a shape
    /// element (`<rect ...>`) is scanned on its own so helpers that build bare shapes are covered.
    fn svg_ranges(lower: &str, mut open: bool) -> (Vec<(usize, usize)>, bool) {
        let mut ranges = Vec::new();
        let mut from = 0;
        loop {
            if open {
                match lower[from..].find("</svg>") {
                    Some(n) => {
                        ranges.push((from, from + n));
                        from += n + "</svg>".len();
                        open = false;
                    }
                    None => {
                        ranges.push((from, lower.len()));
                        return (ranges, true);
                    }
                }
            } else {
                let svg = lower[from..].find("<svg").map(|n| from + n);
                let shape = SVG_SHAPES.iter().filter_map(|t| {
                    let pat = format!("<{t}");
                    let mut f = from;
                    while let Some(n) = lower[f..].find(&pat) {
                        let at = f + n;
                        let next = lower[at + pat.len()..].chars().next();
                        if next.is_some_and(|c| c.is_whitespace() || matches!(c, '/' | '>')) {
                            return Some(at);
                        }
                        f = at + pat.len();
                    }
                    None
                });
                let shape = shape.min();
                match (svg, shape) {
                    (Some(s), sh) if sh.is_none_or(|h| s <= h) => {
                        from = s + "<svg".len();
                        open = true;
                    }
                    (_, Some(h)) => {
                        let end = lower[h..].find('>').map_or(lower.len(), |n| h + n);
                        ranges.push((h, end));
                        from = end;
                    }
                    _ => return (ranges, false),
                }
            }
        }
    }

    /// EX-SVG-COLOR: colours in `fill`, `stroke`, `stop-color` and `flood-color`, as attributes
    /// or `style` declarations, between `<svg` and `</svg>` or on a shape element. An SVG split
    /// across `${}` pieces, including pieces of a nested template literal, stays open until its
    /// `</svg>` (see `svg_open`).
    fn scan_svg_colors(&mut self, text: &str, lower: &str, base: u32) {
        let (ranges, still_open) = Self::svg_ranges(lower, self.svg_open);
        self.svg_open = still_open;
        let Some(tokens) = self.tokens.filter(|t| !t.is_empty()) else {
            return;
        };
        for (start, end) in ranges {
            for prop in ["fill", "stroke", "stop-color", "flood-color"] {
                for (rel, _) in lower[start..end].match_indices(prop) {
                    let at = start + rel;
                    let Some((value_at, value)) = color_value(text, at, prop.len(), end) else {
                        continue;
                    };
                    if !is_raw_color(&value) {
                        continue;
                    }
                    let tag_start = lower[..at].rfind('<').unwrap_or(0);
                    let tag_end = lower[at..].find('>').map_or(lower.len(), |n| at + n);
                    if lower[tag_start..tag_end].contains("data-raw-color") {
                        continue;
                    }
                    let offset = base + value_at as u32;
                    if self.allowed_by_comment(offset) {
                        continue;
                    }
                    self.hit(
                        "EX-SVG-COLOR",
                        offset,
                        format!(
                            "raw colour {value} in {prop}; {}",
                            token_advice(&value, tokens)
                        ),
                    );
                }
            }
        }
    }

    /// Is the source line before `offset` a `// esker-allow EX-SVG-COLOR` comment?
    fn allowed_by_comment(&self, offset: u32) -> bool {
        let before = &self.source[..offset as usize];
        let line_start = before.rfind('\n').map_or(0, |n| n + 1);
        let prev = before[..line_start.saturating_sub(1)]
            .rsplit('\n')
            .next()
            .unwrap_or("")
            .trim();
        line_start > 0 && prev.starts_with("//") && prev.contains("esker-allow EX-SVG-COLOR")
    }

    /// Flag local image files that are animated whatever their name says.
    fn scan_local_assets(&mut self, text: &str, base: u32) {
        for (i, reference) in local_image_refs(text) {
            // The extension rule already reported these.
            if image_extension_hits(&reference.to_ascii_lowercase())
                .next()
                .is_some()
            {
                continue;
            }
            let rel = reference.trim_start_matches('/');
            let Some(bytes) = self
                .roots
                .iter()
                .find_map(|r| std::fs::read(r.join(rel)).ok())
            else {
                continue;
            };
            if let Some(kind) = animated_image_kind(&bytes) {
                self.hit(
                    "EX-ANIMATED-IMAGE",
                    base + i as u32,
                    format!("{reference} is an animated {kind} despite its name"),
                );
            }
        }
    }

    fn scan_blob_body(&mut self, text: &str, base: u32) {
        for needle in ["setInterval", "setTimeout"] {
            for (i, _) in text.match_indices(needle) {
                self.hit(
                    "EX-WORKER-FREE",
                    base + i as u32,
                    format!("a Blob worker body calls {needle}"),
                );
            }
        }
    }

    fn seek_style_write(&mut self, member_prop: &str, offset: u32) {
        if self.in_seek()
            && (member_prop.starts_with("transition") || member_prop.starts_with("animation"))
        {
            self.hit(
                "EX-ANIM-IN-SEEK",
                offset,
                format!("style.{member_prop} written inside seek"),
            );
        }
    }
}

/// The value of the property `prop` named at `at` in `text` when it is written `prop="value"`
/// (an attribute) or `prop: value` (a declaration), as `(offset, value)`. Not `fill-opacity`,
/// `data-fill`, or a value with `${}` in it.
fn color_value(text: &str, at: usize, prop_len: usize, end: usize) -> Option<(usize, String)> {
    let before = text[..at].chars().next_back();
    if before.is_some_and(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_')) {
        return None;
    }
    let after = text[at + prop_len..end].trim_start();
    let sep = after.chars().next()?;
    let mut i = end - after.len() + 1;
    let value_end = if sep == '=' {
        // An attribute inside a TS string literal may have its quotes escaped.
        i += text[i..end].len() - text[i..end].trim_start().len();
        i += text[i..end].chars().take_while(|c| *c == '\\').count();
        let quote = text[i..end]
            .chars()
            .next()
            .filter(|c| matches!(c, '"' | '\''))?;
        i += 1;
        text[i..end].find([quote, '\\']).map_or(end, |n| i + n)
    } else if sep == ':' {
        i += text[i..end].len() - text[i..end].trim_start().len();
        text[i..end]
            .find([';', '"', '\'', '`', '}', '\\', '<', '\n'])
            .map_or(end, |n| i + n)
    } else {
        return None;
    };
    let value = text[i..value_end]
        .trim()
        .trim_end_matches("!important")
        .trim();
    (!value.is_empty() && !value.contains('$')).then(|| (i, value.to_string()))
}

const NAMED_COLORS: &[&str] = &[
    "aliceblue",
    "antiquewhite",
    "aqua",
    "aquamarine",
    "azure",
    "beige",
    "bisque",
    "black",
    "blanchedalmond",
    "blue",
    "blueviolet",
    "brown",
    "burlywood",
    "cadetblue",
    "chartreuse",
    "chocolate",
    "coral",
    "cornflowerblue",
    "cornsilk",
    "crimson",
    "cyan",
    "darkblue",
    "darkcyan",
    "darkgoldenrod",
    "darkgray",
    "darkgreen",
    "darkgrey",
    "darkkhaki",
    "darkmagenta",
    "darkolivegreen",
    "darkorange",
    "darkorchid",
    "darkred",
    "darksalmon",
    "darkseagreen",
    "darkslateblue",
    "darkslategray",
    "darkslategrey",
    "darkturquoise",
    "darkviolet",
    "deeppink",
    "deepskyblue",
    "dimgray",
    "dimgrey",
    "dodgerblue",
    "firebrick",
    "floralwhite",
    "forestgreen",
    "fuchsia",
    "gainsboro",
    "ghostwhite",
    "gold",
    "goldenrod",
    "gray",
    "green",
    "greenyellow",
    "grey",
    "honeydew",
    "hotpink",
    "indianred",
    "indigo",
    "ivory",
    "khaki",
    "lavender",
    "lavenderblush",
    "lawngreen",
    "lemonchiffon",
    "lightblue",
    "lightcoral",
    "lightcyan",
    "lightgoldenrodyellow",
    "lightgray",
    "lightgreen",
    "lightgrey",
    "lightpink",
    "lightsalmon",
    "lightseagreen",
    "lightskyblue",
    "lightslategray",
    "lightslategrey",
    "lightsteelblue",
    "lightyellow",
    "lime",
    "limegreen",
    "linen",
    "magenta",
    "maroon",
    "mediumaquamarine",
    "mediumblue",
    "mediumorchid",
    "mediumpurple",
    "mediumseagreen",
    "mediumslateblue",
    "mediumspringgreen",
    "mediumturquoise",
    "mediumvioletred",
    "midnightblue",
    "mintcream",
    "mistyrose",
    "moccasin",
    "navajowhite",
    "navy",
    "oldlace",
    "olive",
    "olivedrab",
    "orange",
    "orangered",
    "orchid",
    "palegoldenrod",
    "palegreen",
    "paleturquoise",
    "palevioletred",
    "papayawhip",
    "peachpuff",
    "peru",
    "pink",
    "plum",
    "powderblue",
    "purple",
    "rebeccapurple",
    "red",
    "rosybrown",
    "royalblue",
    "saddlebrown",
    "salmon",
    "sandybrown",
    "seagreen",
    "seashell",
    "sienna",
    "silver",
    "skyblue",
    "slateblue",
    "slategray",
    "slategrey",
    "snow",
    "springgreen",
    "steelblue",
    "tan",
    "teal",
    "thistle",
    "tomato",
    "turquoise",
    "violet",
    "wheat",
    "white",
    "whitesmoke",
    "yellow",
    "yellowgreen",
];

/// A hex colour, an `rgb(`/`rgba(`/`hsl(`/`hsla(` call or a CSS colour name. `none`,
/// `currentColor`, `transparent`, `inherit`, `var(...)` and `url(...)` are not raw colours.
fn is_raw_color(value: &str) -> bool {
    let v = value.trim().to_ascii_lowercase();
    if let Some(hex) = v.strip_prefix('#') {
        return matches!(hex.len(), 3 | 4 | 6 | 8) && hex.chars().all(|c| c.is_ascii_hexdigit());
    }
    ["rgb(", "rgba(", "hsl(", "hsla("]
        .iter()
        .any(|p| v.starts_with(p))
        || NAMED_COLORS.contains(&v.as_str())
}

/// "use var(--x)" for a colour equal to a token, "use var(--x) (nearest token)" otherwise, and a
/// list of tokens for a colour that cannot be converted (a name, `hsl()`).
fn token_advice(value: &str, tokens: &[ColorToken]) -> String {
    let Some(rgb) = parse_color(value) else {
        let names: Vec<String> = tokens
            .iter()
            .take(6)
            .map(|t| format!("var({})", t.name))
            .collect();
        return format!("use a style colour token, such as {}", names.join(", "));
    };
    let dist = |t: &ColorToken| -> i32 {
        (0..3)
            .map(|i| (i32::from(t.rgb[i]) - i32::from(rgb[i])).pow(2))
            .sum()
    };
    let best = tokens
        .iter()
        .min_by_key(|t| dist(t))
        .expect("tokens is not empty");
    if best.rgb == rgb {
        format!("use var({})", best.name)
    } else {
        format!("use var({}) (nearest token)", best.name)
    }
}

/// Byte index and extension for each `.gif`, `.apng`, `.webp` that ends a word.
fn image_extension_hits(lower: &str) -> impl Iterator<Item = (usize, &'static str)> + '_ {
    [".gif", ".apng", ".webp"].into_iter().flat_map(move |ext| {
        lower.match_indices(ext).filter_map(move |(i, _)| {
            let next = lower[i + ext.len()..].chars().next();
            (!next.is_some_and(|c| c.is_ascii_alphanumeric() || c == '_')).then_some((i, ext))
        })
    })
}

/// Is the `http(s)://` at `idx` a value for `src=`, `href=`, `srcset=` or `url(`, or the whole
/// literal? XML namespace URLs such as `http://www.w3.org/2000/svg` are not requests.
fn remote_url_context(lower: &str, idx: usize) -> bool {
    let rest = &lower[idx..];
    let url_end = rest
        .find(|c: char| c.is_whitespace() || matches!(c, '"' | '\'' | ')' | '>' | '`'))
        .unwrap_or(rest.len());
    if rest[..url_end].contains("w3.org/") {
        return false;
    }
    let before =
        lower[..idx].trim_end_matches(|c: char| c.is_whitespace() || matches!(c, '"' | '\'' | '`'));
    if before.is_empty() {
        return true; // the literal is the URL
    }
    ["src=", "href=", "srcset=", "url(", "src =", "href ="]
        .iter()
        .any(|p| before.ends_with(p))
}

/// Local (not http, data or protocol-relative) references to raster files, as `(offset, ref)`:
/// the value of `src=` or `url(`, or a whole literal that is a file name.
fn local_image_refs(text: &str) -> Vec<(usize, String)> {
    const EXTS: [&str; 4] = [".png", ".jpg", ".jpeg", ".avif"];
    let mut out = Vec::new();
    let lower = text.to_ascii_lowercase();
    let mut push = |start: usize, end: usize| {
        let r = &text[start..end];
        let rl = r.to_ascii_lowercase();
        if r.is_empty() || rl.starts_with("http") || rl.starts_with("data:") || rl.starts_with("//")
        {
            return;
        }
        out.push((start, r.to_string()));
    };
    for key in ["src=", "url("] {
        for (i, _) in lower.match_indices(key) {
            let mut start = i + key.len();
            start += lower[start..]
                .chars()
                .take_while(|c| matches!(c, '"' | '\''))
                .count();
            let end = text[start..]
                .find(|c: char| c.is_whitespace() || matches!(c, '"' | '\'' | ')' | '>' | '`'))
                .map_or(text.len(), |n| start + n);
            push(start, end);
        }
    }
    let trimmed = text.trim();
    if !trimmed.contains(char::is_whitespace)
        && EXTS
            .iter()
            .any(|e| trimmed.to_ascii_lowercase().ends_with(e))
    {
        let start = text.find(trimmed).unwrap_or(0);
        push(start, start + trimmed.len());
    }
    out
}

/// `Some("GIF" | "APNG" | "WebP")` when the bytes are an animated image.
fn animated_image_kind(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(b"GIF8") {
        return Some("GIF");
    }
    if bytes.starts_with(b"\x89PNG") && bytes.windows(4).any(|w| w == b"acTL") {
        return Some("APNG");
    }
    // RIFF....WEBPVP8X flags(1): bit 1 is the animation flag.
    if bytes.len() > 20
        && &bytes[..4] == b"RIFF"
        && &bytes[8..12] == b"WEBP"
        && &bytes[12..16] == b"VP8X"
        && bytes[20] & 0x02 != 0
    {
        return Some("WebP");
    }
    None
}

impl<'a, 's> Visit<'a> for Scanner<'s> {
    fn visit_object_property(&mut self, it: &ObjectProperty<'a>) {
        let is_seek = it.key.static_name().is_some_and(|n| n == "seek");
        self.seek_depth += usize::from(is_seek);
        walk::walk_object_property(self, it);
        self.seek_depth -= usize::from(is_seek);
    }

    fn visit_object_method_property(&mut self, it: &ObjectMethodProperty<'a>) {
        let is_seek = it.key.static_name().is_some_and(|n| n == "seek");
        self.seek_depth += usize::from(is_seek);
        walk::walk_object_method_property(self, it);
        self.seek_depth -= usize::from(is_seek);
    }

    fn visit_method_definition(&mut self, it: &MethodDefinition<'a>) {
        let is_seek = it.key.static_name().is_some_and(|n| n == "seek");
        self.seek_depth += usize::from(is_seek);
        walk::walk_method_definition(self, it);
        self.seek_depth -= usize::from(is_seek);
    }

    fn visit_string_literal(&mut self, it: &StringLiteral<'a>) {
        let src = self.source;
        let span = it.span;
        // A string is its own piece: it sees an open SVG but never opens one for its neighbours.
        let open = self.svg_open;
        self.scan_text(&src[span.start as usize..span.end as usize], span.start);
        self.svg_open = open;
    }

    fn visit_template_literal(&mut self, it: &TemplateLiteral<'a>) {
        // A top-level literal starts outside any SVG; one nested in a `${}` inherits the state.
        let outer = self.svg_open;
        if self.template_depth == 0 {
            self.svg_open = false;
        }
        self.template_depth += 1;
        walk::walk_template_literal(self, it);
        self.template_depth -= 1;
        self.svg_open = if self.template_depth == 0 {
            false
        } else {
            outer
        };
    }

    fn visit_template_element(&mut self, it: &TemplateElement<'a>) {
        let src = self.source;
        let span = it.span;
        self.scan_text(&src[span.start as usize..span.end as usize], span.start);
    }

    fn visit_assignment_expression(&mut self, it: &AssignmentExpression<'a>) {
        if let Some(m) = it.left.as_member_expression() {
            let prop = m.static_property_name().map(|s| s.display().to_string());
            if prop.as_deref() == Some("autoplay") {
                self.hit(
                    "EX-AUTOPLAY",
                    it.span.start,
                    ".autoplay assigned; media plays in real time",
                );
            }
            // `el.style.transition = ...`
            let on_style = matches!(
                m.object().get_inner_expression().as_member_expression().and_then(|o| o.static_property_name()),
                Some(s) if s == "style"
            );
            if on_style && let Some(p) = prop {
                self.seek_style_write(&p, it.span.start);
            }
        }
        walk::walk_assignment_expression(self, it);
    }

    fn visit_call_expression(&mut self, it: &CallExpression<'a>) {
        let at = it.span.start;
        if let Some(name) = global_name(&it.callee) {
            match name.as_str() {
                // A paint wait inside seek (`await new Promise(r => requestAnimationFrame(r))`)
                // is order-independent; loops and mount-time use are not.
                "requestAnimationFrame" if !self.in_seek() => {
                    self.hit("EX-RAF", at, "requestAnimationFrame loop")
                }
                "setTimeout" | "setInterval" => {
                    self.hit("EX-TIMER", at, format!("{name} fires in real time"))
                }
                "fetch" => self.hit("EX-NETWORK", at, "fetch request"),
                _ => {}
            }
        }
        self.check_shape_call(it);
        self.check_connect_call(it);
        if let Some((obj, prop)) = simple_member(&it.callee) {
            match (obj.as_str(), prop.as_str()) {
                ("Date", "now") => self.hit("EX-CLOCK", at, "Date.now reads the wall clock"),
                ("performance", "now") => {
                    self.hit("EX-CLOCK", at, "performance.now reads the wall clock")
                }
                ("Math", "random") => self.hit("EX-RANDOM", at, "Math.random differs per process"),
                ("navigator", "sendBeacon") => self.hit("EX-NETWORK", at, "sendBeacon request"),
                _ => {}
            }
        }
        if let Some(m) = it.callee.get_inner_expression().as_member_expression()
            && let Some(prop) = m.static_property_name().map(|s| s.display().to_string())
        {
            match prop.as_str() {
                "attachShadow" => {
                    if let Some(Argument::ObjectExpression(o)) = it.arguments.first() {
                        for p in &o.properties {
                            if let ObjectPropertyKind::ObjectProperty(p) = p
                                && p.key.static_name().is_some_and(|n| n == "mode")
                                && let Expression::StringLiteral(v) = &p.value
                                && v.value == "closed"
                            {
                                self.hit(
                                    "EX-SHADOW-CLOSED",
                                    at,
                                    "attachShadow with mode \"closed\"",
                                );
                            }
                        }
                    }
                }
                "createElement" => {
                    if first_str_arg(&it.arguments)
                        .is_some_and(|s| s.eq_ignore_ascii_case("iframe"))
                    {
                        self.hit("EX-IFRAME", at, "createElement(\"iframe\")");
                    }
                }
                "animate" if self.in_seek() => {
                    self.hit("EX-ANIM-IN-SEEK", at, ".animate() called inside seek")
                }
                "setProperty"
                    if self.in_seek()
                        && first_str_arg(&it.arguments).is_some_and(|s| {
                            s.starts_with("transition") || s.starts_with("animation")
                        }) =>
                {
                    self.hit(
                        "EX-ANIM-IN-SEEK",
                        at,
                        "style.setProperty of an animation inside seek",
                    )
                }
                _ => {}
            }
        }
        walk::walk_call_expression(self, it);
    }

    fn visit_new_expression(&mut self, it: &NewExpression<'a>) {
        let at = it.span.start;
        if let Some(name) = global_name(&it.callee) {
            match name.as_str() {
                "Date" if it.arguments.is_empty() => {
                    self.hit("EX-CLOCK", at, "new Date() reads the wall clock")
                }
                "XMLHttpRequest" | "WebSocket" | "EventSource" => {
                    self.hit("EX-NETWORK", at, format!("new {name}"))
                }
                "ScrollTimeline" | "ViewTimeline" => self.hit(
                    "EX-SCROLL-TIMELINE",
                    at,
                    format!("new {name} is scroll-driven"),
                ),
                "Animation" if self.in_seek() => {
                    self.hit("EX-ANIM-IN-SEEK", at, "new Animation inside seek")
                }
                "Worker" => {
                    if first_str_arg(&it.arguments).is_some() {
                        self.hit(
                            "EX-WORKER-FILE",
                            at,
                            "new Worker with a file URL throws on a file:// page",
                        );
                    }
                }
                "Blob" => {
                    if let Some(Argument::ArrayExpression(parts)) = it.arguments.first() {
                        for el in &parts.elements {
                            let src = self.source;
                            match el {
                                ArrayExpressionElement::StringLiteral(s) => self.scan_blob_body(
                                    &src[s.span.start as usize..s.span.end as usize],
                                    s.span.start,
                                ),
                                ArrayExpressionElement::TemplateLiteral(t) => {
                                    for q in &t.quasis {
                                        self.scan_blob_body(
                                            &src[q.span.start as usize..q.span.end as usize],
                                            q.span.start,
                                        );
                                    }
                                }
                                _ => {}
                            }
                        }
                    }
                }
                _ => {}
            }
        }
        walk::walk_new_expression(self, it);
    }
}
