//! A style is a directory: `tokens.css` (CSS custom properties), `STYLE.md` (how to use them),
//! an optional `compact.css` (the custom properties that differ at compact density) and up to
//! three sample scenes under `scenes/`. This module finds and validates one; callers ask it and
//! never read the directory themselves.

use belay_core::{Categorize, Category};
use std::path::Path;

/// Sample scenes a style may carry. More would cost an author more tokens than they teach.
pub const MAX_SAMPLE_SCENES: usize = 3;

/// A style that is missing, incomplete or malformed. The message names the file and the fix.
#[derive(Debug, thiserror::Error)]
#[error("{message}")]
pub struct StyleError {
    pub message: String,
}

impl Categorize for StyleError {
    fn category(&self) -> Category {
        Category::Invalid
    }
}

fn invalid(message: impl Into<String>) -> StyleError {
    StyleError {
        message: message.into(),
    }
}

/// How large a video's type is. A video picks it; a style supports `compact` by carrying a
/// `compact.css`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, serde::Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum Density {
    /// The sizes of `tokens.css`.
    #[default]
    Normal,
    /// `compact.css` over `tokens.css`, for dense scenes.
    Compact,
}

/// A style shipped inside the binary.
struct BuiltIn {
    name: &'static str,
    tokens_css: &'static str,
    compact_css: &'static str,
    style_md: &'static str,
    /// Sample scene ids with their `scene.ts`.
    scenes: &'static [(&'static str, &'static str)],
    /// Files `tokens.css` names by relative `url(...)`, keyed by that path.
    files: &'static [(&'static str, &'static [u8])],
}

const BUILT_IN: &[BuiltIn] = &[
    BuiltIn {
        name: "blueprint",
        tokens_css: include_str!("style/blueprint/tokens.css"),
        compact_css: include_str!("style/blueprint/compact.css"),
        style_md: include_str!("style/blueprint/STYLE.md"),
        scenes: &[
            (
                "layers",
                include_str!("style/blueprint/scenes/layers/scene.ts"),
            ),
            (
                "pipeline",
                include_str!("style/blueprint/scenes/pipeline/scene.ts"),
            ),
        ],
        files: &[
            (
                "fonts/ibm-plex-sans-400.woff2",
                include_bytes!("style/blueprint/fonts/ibm-plex-sans-400.woff2"),
            ),
            (
                "fonts/ibm-plex-sans-700.woff2",
                include_bytes!("style/blueprint/fonts/ibm-plex-sans-700.woff2"),
            ),
            (
                "fonts/ibm-plex-sans-condensed-700.woff2",
                include_bytes!("style/blueprint/fonts/ibm-plex-sans-condensed-700.woff2"),
            ),
        ],
    },
    BuiltIn {
        name: "ledger",
        tokens_css: include_str!("style/ledger/tokens.css"),
        compact_css: include_str!("style/ledger/compact.css"),
        style_md: include_str!("style/ledger/STYLE.md"),
        scenes: &[
            ("bars", include_str!("style/ledger/scenes/bars/scene.ts")),
            (
                "ranking",
                include_str!("style/ledger/scenes/ranking/scene.ts"),
            ),
        ],
        files: &[
            (
                "fonts/inter-400.woff2",
                include_bytes!("style/ledger/fonts/inter-400.woff2"),
            ),
            (
                "fonts/inter-700.woff2",
                include_bytes!("style/ledger/fonts/inter-700.woff2"),
            ),
            (
                "fonts/source-serif-4-700.woff2",
                include_bytes!("style/ledger/fonts/source-serif-4-700.woff2"),
            ),
        ],
    },
    BuiltIn {
        name: "paper",
        tokens_css: include_str!("style/paper/tokens.css"),
        compact_css: include_str!("style/paper/compact.css"),
        style_md: include_str!("style/paper/STYLE.md"),
        scenes: &[
            (
                "before-after",
                include_str!("style/paper/scenes/before-after/scene.ts"),
            ),
            (
                "cutaway",
                include_str!("style/paper/scenes/cutaway/scene.ts"),
            ),
            ("title", include_str!("style/paper/scenes/title/scene.ts")),
        ],
        files: &[
            (
                "fonts/caveat-700.woff2",
                include_bytes!("style/paper/fonts/caveat-700.woff2"),
            ),
            (
                "fonts/nunito-400.woff2",
                include_bytes!("style/paper/fonts/nunito-400.woff2"),
            ),
        ],
    },
    BuiltIn {
        name: "poster",
        tokens_css: include_str!("style/poster/tokens.css"),
        compact_css: include_str!("style/poster/compact.css"),
        style_md: include_str!("style/poster/STYLE.md"),
        scenes: &[
            (
                "closing",
                include_str!("style/poster/scenes/closing/scene.ts"),
            ),
            (
                "content",
                include_str!("style/poster/scenes/content/scene.ts"),
            ),
            ("title", include_str!("style/poster/scenes/title/scene.ts")),
        ],
        files: &[
            (
                "fonts/anton-400.woff2",
                include_bytes!("style/poster/fonts/anton-400.woff2"),
            ),
            (
                "fonts/archivo-400.woff2",
                include_bytes!("style/poster/fonts/archivo-400.woff2"),
            ),
            (
                "fonts/archivo-700.woff2",
                include_bytes!("style/poster/fonts/archivo-700.woff2"),
            ),
        ],
    },
    BuiltIn {
        name: "terminal",
        tokens_css: include_str!("style/terminal/tokens.css"),
        compact_css: include_str!("style/terminal/compact.css"),
        style_md: include_str!("style/terminal/STYLE.md"),
        scenes: &[
            ("diff", include_str!("style/terminal/scenes/diff/scene.ts")),
            (
                "walkthrough",
                include_str!("style/terminal/scenes/walkthrough/scene.ts"),
            ),
        ],
        files: &[
            (
                "fonts/jetbrains-mono-400.woff2",
                include_bytes!("style/terminal/fonts/jetbrains-mono-400.woff2"),
            ),
            (
                "fonts/jetbrains-mono-700.woff2",
                include_bytes!("style/terminal/fonts/jetbrains-mono-700.woff2"),
            ),
        ],
    },
];

/// A file of a built-in style (a font, say) by the relative path its `tokens.css` uses.
pub fn built_in_file(style: &str, path: &str) -> Option<&'static [u8]> {
    BUILT_IN
        .iter()
        .find(|b| b.name == style)?
        .files
        .iter()
        .find(|(p, _)| *p == path)
        .map(|(_, bytes)| *bytes)
}

/// The files of a built-in style as a project would hold them under `styles/<name>/`:
/// `tokens.css`, `compact.css`, `STYLE.md`, every font and each sample scene as
/// `scenes/<id>/scene.ts`, as `(relative path, bytes)`. The samples are there for an author to read
/// or to copy into the project's own `scenes/<id>/`, where their imports resolve. `None` for any
/// other name.
pub fn built_in_tree(style: &str) -> Option<Vec<(String, Vec<u8>)>> {
    let b = BUILT_IN.iter().find(|b| b.name == style)?;
    let mut out = vec![
        ("tokens.css".to_string(), b.tokens_css.as_bytes().to_vec()),
        ("compact.css".to_string(), b.compact_css.as_bytes().to_vec()),
        ("STYLE.md".to_string(), b.style_md.as_bytes().to_vec()),
    ];
    out.extend(
        b.files
            .iter()
            .map(|(p, bytes)| ((*p).to_string(), bytes.to_vec())),
    );
    out.extend(b.scenes.iter().map(|(id, scene_ts)| {
        (
            format!("scenes/{id}/scene.ts"),
            scene_ts.as_bytes().to_vec(),
        )
    }));
    Some(out)
}

#[derive(Debug, Clone)]
#[allow(
    dead_code,
    reason = "later EXP-28 subtasks read name and sample_scenes; this one loads and validates them"
)]
pub struct Style {
    pub name: String,
    tokens_css: String,
    style_md: String,
    /// Names of the entries under `scenes/`, sorted (a built-in's embedded samples).
    pub sample_scenes: Vec<String>,
}

#[allow(
    dead_code,
    reason = "the render and init subtasks of EXP-28 read the style; this one defines and validates it"
)]
impl Style {
    /// The CSS a scene gets: `tokens.css`, followed by `compact.css` at compact density.
    pub fn tokens_css(&self) -> &str {
        &self.tokens_css
    }

    pub fn style_md(&self) -> &str {
        &self.style_md
    }

    /// The custom properties of `tokens_css` whose value is a colour (`#rgb`, `#rrggbb`, with
    /// or without alpha, or `rgb()`/`rgba()`), in file order.
    pub fn color_tokens(&self) -> Vec<ColorToken> {
        color_tokens(&self.tokens_css)
    }

    /// Finds `styles/<name>/` in the project, then the built-in styles. A project directory
    /// that exists but is broken is an error; it does not fall back to a built-in of that name.
    pub fn resolve(project_dir: &Path, name: &str, density: Density) -> Result<Style, StyleError> {
        check_name(name)?;
        let dir = project_dir.join("styles").join(name);
        if dir.is_dir() {
            return Style::load(name, &dir, density);
        }
        if let Some(b) = BUILT_IN.iter().find(|b| b.name == name) {
            return Ok(Style {
                name: name.to_string(),
                tokens_css: match density {
                    Density::Normal => b.tokens_css.to_string(),
                    Density::Compact => overlay(b.tokens_css, b.compact_css),
                },
                style_md: b.style_md.to_string(),
                sample_scenes: b.scenes.iter().map(|(id, _)| (*id).to_string()).collect(),
            });
        }
        let available = available(project_dir);
        Err(invalid(format!(
            "style \"{name}\" not found: there is no {} and no built-in style of that name \
             (available: {}). Create that directory with tokens.css and STYLE.md; \
             `esker docs style` describes the format",
            dir.display(),
            if available.is_empty() {
                "none".to_string()
            } else {
                available.join(", ")
            }
        )))
    }

    /// Reads and validates the style directory `dir`.
    pub fn load(name: &str, dir: &Path, density: Density) -> Result<Style, StyleError> {
        let tokens_path = dir.join("tokens.css");
        let tokens_css = std::fs::read_to_string(&tokens_path).map_err(|e| {
            invalid(format!(
                "{}: cannot read ({e}); a style needs a tokens.css of CSS custom properties, \
                 see `esker docs style`",
                tokens_path.display()
            ))
        })?;
        check_tokens(&tokens_path, &tokens_css)?;
        let tokens_css = match density {
            Density::Normal => tokens_css,
            Density::Compact => {
                let path = dir.join("compact.css");
                let compact = std::fs::read_to_string(&path).map_err(|e| {
                    invalid(format!(
                        "{}: cannot read ({e}); density = \"compact\" needs it. Write the \
                         properties that shrink, such as `:root {{ --size-title: 80px; \
                         --size-heading: 48px; --size-body: 28px; --size-label: 24px; }}`, \
                         or remove density from video.toml",
                        path.display()
                    ))
                })?;
                check_tokens(&path, &compact)?;
                overlay(&tokens_css, &compact)
            }
        };

        let md_path = dir.join("STYLE.md");
        let style_md = std::fs::read_to_string(&md_path).map_err(|e| {
            invalid(format!(
                "{}: cannot read ({e}); a style needs a STYLE.md saying when to use each token, \
                 see `esker docs style`",
                md_path.display()
            ))
        })?;
        if style_md.trim().is_empty() {
            return Err(invalid(format!(
                "{}: is empty; write when to use each token and what the style looks like",
                md_path.display()
            )));
        }

        let scenes_dir = dir.join("scenes");
        let mut sample_scenes = Vec::new();
        if scenes_dir.is_dir() {
            let entries = std::fs::read_dir(&scenes_dir)
                .map_err(|e| invalid(format!("{}: cannot read ({e})", scenes_dir.display())))?;
            for entry in entries {
                let entry = entry
                    .map_err(|e| invalid(format!("{}: cannot read ({e})", scenes_dir.display())))?;
                sample_scenes.push(entry.file_name().to_string_lossy().into_owned());
            }
            sample_scenes.sort();
        }
        if sample_scenes.len() > MAX_SAMPLE_SCENES {
            return Err(invalid(format!(
                "{}: has {} sample scenes, at most {MAX_SAMPLE_SCENES} are allowed; \
                 delete the extras",
                scenes_dir.display(),
                sample_scenes.len()
            )));
        }

        Ok(Style {
            name: name.to_string(),
            tokens_css,
            style_md,
            sample_scenes,
        })
    }
}

/// Later declarations win, so `compact` overrides what it names and inherits the rest.
fn overlay(tokens: &str, compact: &str) -> String {
    format!("{tokens}\n{compact}")
}

/// A style custom property that holds a colour. Alpha is dropped: tokens are compared by RGB.
#[derive(Debug, Clone, PartialEq)]
pub struct ColorToken {
    /// The property name with its leading `--`.
    pub name: String,
    pub rgb: [u8; 3],
}

/// Every `--name: <colour>;` declaration of `css` whose value `parse_color` understands.
pub fn color_tokens(css: &str) -> Vec<ColorToken> {
    let mut out = Vec::new();
    for (i, _) in css.match_indices("--") {
        let before = css[..i].chars().next_back();
        if before.is_some_and(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') {
            continue;
        }
        let rest = &css[i..];
        let Some(colon) = rest.find(':') else {
            continue;
        };
        let name = rest[..colon].trim();
        if name.len() < 3
            || !name
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
        {
            continue;
        }
        let value_end = rest[colon..]
            .find([';', '}'])
            .map_or(rest.len(), |n| colon + n);
        if let Some(rgb) = parse_color(&rest[colon + 1..value_end]) {
            out.push(ColorToken {
                name: name.to_string(),
                rgb,
            });
        }
    }
    out
}

/// RGB of a hex colour (`#rgb`, `#rgba`, `#rrggbb`, `#rrggbbaa`) or an `rgb()`/`rgba()` call
/// with plain numbers. Anything else (names, `hsl()`, `var()`) is `None`.
pub fn parse_color(value: &str) -> Option<[u8; 3]> {
    let v = value.trim().to_ascii_lowercase();
    if let Some(hex) = v.strip_prefix('#') {
        if !hex.chars().all(|c| c.is_ascii_hexdigit()) {
            return None;
        }
        let nib = |i: usize| u8::from_str_radix(&hex[i..=i], 16).ok();
        let byte = |i: usize| u8::from_str_radix(&hex[i..i + 2], 16).ok();
        return match hex.len() {
            3 | 4 => Some([nib(0)? * 17, nib(1)? * 17, nib(2)? * 17]),
            6 | 8 => Some([byte(0)?, byte(2)?, byte(4)?]),
            _ => None,
        };
    }
    let inner = v
        .strip_prefix("rgba(")
        .or_else(|| v.strip_prefix("rgb("))?
        .strip_suffix(')')?;
    let mut nums = inner
        .split(|c: char| c == ',' || c == '/' || c.is_whitespace())
        .filter(|p| !p.is_empty())
        .map(|p| p.parse::<f64>().ok());
    let mut ch = || Some(nums.next()??.round().clamp(0.0, 255.0) as u8);
    Some([ch()?, ch()?, ch()?])
}

/// The style's CSS as a scene page needs it: `(host, fonts)`.
///
/// Scenes mount into an open shadow root, which has no `:root`, so `host` is the tokens with
/// `:root` rewritten to `:host` (custom properties set there inherit to everything inside).
/// Chrome ignores `@font-face` inside a shadow tree, so those blocks are split into `fonts`,
/// which the page adds to the document head, where shadow content can use them. A relative
/// `url(...)` in a font block names a file in the style directory; it is rewritten to
/// `__style/<file>` (relative, so it also works under preview's `/scene/<id>/` prefix).
pub fn page_css(tokens_css: &str) -> (String, String) {
    let mut host = String::new();
    let mut fonts = String::new();
    let mut rest = tokens_css;
    while let Some(start) = rest.find("@font-face") {
        host.push_str(&rest[..start]);
        let after = &rest[start..];
        let Some(open) = after.find('{') else {
            host.push_str(after);
            rest = "";
            break;
        };
        let mut depth = 0usize;
        let mut end = after.len();
        for (i, c) in after[open..].char_indices() {
            match c {
                '{' => depth += 1,
                '}' => {
                    depth -= 1;
                    if depth == 0 {
                        end = open + i + 1;
                        break;
                    }
                }
                _ => {}
            }
        }
        fonts.push_str(&rewrite_font_urls(&after[..end]));
        fonts.push('\n');
        rest = &after[end..];
    }
    host.push_str(rest);
    (host.replace(":root", ":host"), fonts)
}

/// Points each relative `url(...)` at `__style/<file>`; absolute, root-relative and `data:` URLs
/// are left alone.
fn rewrite_font_urls(block: &str) -> String {
    let mut out = String::new();
    let mut rest = block;
    while let Some(i) = rest.find("url(") {
        out.push_str(&rest[..i + 4]);
        let after = &rest[i + 4..];
        let Some(close) = after.find(')') else {
            rest = after;
            break;
        };
        let inner = after[..close].trim();
        let (quote, bare) = match inner.chars().next() {
            Some(q @ ('"' | '\'')) => (q.to_string(), inner.trim_matches(q)),
            _ => (String::new(), inner),
        };
        if bare.contains(':') || bare.starts_with('/') || bare.starts_with('#') {
            out.push_str(&after[..close]);
        } else {
            out.push_str(&format!(
                "{quote}__style/{}{quote}",
                bare.trim_start_matches("./")
            ));
        }
        rest = &after[close..];
    }
    out.push_str(rest);
    out
}

/// A style name is a directory name: lowercase letters, digits and `-`, nothing else.
pub fn check_name(name: &str) -> Result<(), StyleError> {
    if name.is_empty()
        || !name
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
    {
        return Err(invalid(format!(
            "invalid style name \"{name}\": use lowercase letters, digits and \"-\" only \
             (it names the directory styles/<name>/)"
        )));
    }
    Ok(())
}

/// Names of the project's styles (directories under `styles/`) and the built-in ones, sorted.
pub fn available(project_dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = BUILT_IN.iter().map(|b| b.name.to_string()).collect();
    if let Ok(entries) = std::fs::read_dir(project_dir.join("styles")) {
        for e in entries.flatten() {
            if e.path().is_dir() {
                names.push(e.file_name().to_string_lossy().into_owned());
            }
        }
    }
    names.sort();
    names.dedup();
    names
}

/// `tokens.css` (and `compact.css`) must hold at least one `--name: value` declaration and balanced braces.
/// This is a text scan, not a CSS parser: it catches an empty or truncated file, which is
/// what an author gets wrong.
fn check_tokens(path: &Path, css: &str) -> Result<(), StyleError> {
    if css.trim().is_empty() {
        return Err(invalid(format!(
            "{}: is empty; declare custom properties such as `:root {{ --color-ink: #111; }}`",
            path.display()
        )));
    }
    let mut depth: i64 = 0;
    let mut declarations = 0;
    let mut chars = css.chars().peekable();
    let mut prev = ' ';
    while let Some(c) = chars.next() {
        match c {
            '/' if chars.peek() == Some(&'*') => {
                chars.next();
                let mut last = ' ';
                let mut closed = false;
                for d in chars.by_ref() {
                    if last == '*' && d == '/' {
                        closed = true;
                        break;
                    }
                    last = d;
                }
                if !closed {
                    return Err(invalid(format!(
                        "{}: has a comment that never closes; add the closing */",
                        path.display()
                    )));
                }
            }
            '{' => depth += 1,
            '}' => {
                depth -= 1;
                if depth < 0 {
                    return Err(invalid(format!(
                        "{}: has a closing brace with no opening one; remove it",
                        path.display()
                    )));
                }
            }
            '-' if chars.peek() == Some(&'-') && !prev.is_alphanumeric() && prev != '-' => {
                chars.next();
                let mut ident = 0;
                while chars
                    .peek()
                    .is_some_and(|c| c.is_alphanumeric() || *c == '-' || *c == '_')
                {
                    chars.next();
                    ident += 1;
                }
                while chars.peek().is_some_and(|c| c.is_whitespace()) {
                    chars.next();
                }
                if ident > 0 && chars.peek() == Some(&':') {
                    declarations += 1;
                }
            }
            _ => {}
        }
        prev = c;
    }
    if depth != 0 {
        return Err(invalid(format!(
            "{}: has {depth} unclosed brace(s); add the missing }}",
            path.display()
        )));
    }
    if declarations == 0 {
        return Err(invalid(format!(
            "{}: declares no custom property; add lines such as `--color-ink: #111;` \
             inside `:root {{ }}`",
            path.display()
        )));
    }
    Ok(())
}

/// The `docs style <name>` body: that style's STYLE.md only.
pub fn style_md_reply(
    project_dir: &Path,
    name: &str,
) -> Result<belay_cli::ContractReply, belay_cli::ContractError> {
    let unknown = || belay_cli::ContractError::Unknown {
        kind: "style",
        name: name.to_string(),
        valid: available(project_dir).join(", "),
    };
    if check_name(name).is_err() {
        return Err(unknown());
    }
    let dir = project_dir.join("styles").join(name);
    if dir.is_dir() {
        return std::fs::read_to_string(dir.join("STYLE.md"))
            .map(belay_cli::ContractReply::Body)
            .map_err(|_| unknown());
    }
    BUILT_IN
        .iter()
        .find(|b| b.name == name)
        .map(|b| belay_cli::ContractReply::Body(b.style_md.to_string()))
        .ok_or_else(unknown)
}

/// The `docs style <name> --scenes` body: the source of each sample scene of that style, under a
/// `== scenes/<id>/scene.ts ==` header, sorted by id. A project's own `styles/<name>/` is read when
/// it exists (as `style_md_reply` does), else the built-in's embedded samples.
pub fn sample_scenes_reply(
    project_dir: &Path,
    name: &str,
) -> Result<belay_cli::ContractReply, belay_cli::ContractError> {
    let unknown = || belay_cli::ContractError::Unknown {
        kind: "style",
        name: name.to_string(),
        valid: available(project_dir).join(", "),
    };
    if check_name(name).is_err() {
        return Err(unknown());
    }
    let dir = project_dir.join("styles").join(name);
    let mut scenes: Vec<(String, String)> = Vec::new();
    if dir.is_dir() {
        if let Ok(entries) = std::fs::read_dir(dir.join("scenes")) {
            for entry in entries.flatten() {
                if let Ok(src) = std::fs::read_to_string(entry.path().join("scene.ts")) {
                    scenes.push((entry.file_name().to_string_lossy().into_owned(), src));
                }
            }
        }
    } else {
        let b = BUILT_IN
            .iter()
            .find(|b| b.name == name)
            .ok_or_else(unknown)?;
        scenes.extend(
            b.scenes
                .iter()
                .map(|(id, src)| ((*id).to_string(), (*src).to_string())),
        );
    }
    scenes.sort();
    let mut body = String::new();
    for (id, src) in &scenes {
        body.push_str(&format!("== scenes/{id}/scene.ts ==\n{src}"));
        if !src.ends_with('\n') {
            body.push('\n');
        }
        body.push('\n');
    }
    Ok(belay_cli::ContractReply::Body(body))
}
