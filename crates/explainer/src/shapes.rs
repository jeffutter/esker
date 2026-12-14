//! Built-in shape definitions for the kit's `shape()`.
//!
//! A definition is a plain `.svg` file: a first-line comment of `name=default` params, then an
//! SVG fragment with `{{name}}` slots. They are embedded in the binary and served to the kit as
//! the generated module `/__shapes.js` (a default export mapping shape name to source).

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

/// The JS module served as `/__shapes.js`. Also hashed into the render fingerprint
/// (`scene_fingerprint`), so editing a definition invalidates cached renders.
pub(crate) fn shapes_module() -> String {
    let entries: Vec<String> = BUILT_IN
        .iter()
        .map(|(name, src)| {
            format!(
                "{}: {}",
                serde_json::to_string(name).expect("name serializes"),
                serde_json::to_string(src).expect("source serializes")
            )
        })
        .collect();
    format!("export default {{{}}};\n", entries.join(", "))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn module_exports_all_presets_as_json_strings() {
        let m = shapes_module();
        let json = m
            .strip_prefix("export default ")
            .and_then(|s| s.strip_suffix(";\n"))
            .expect("module shape");
        let v: serde_json::Value = serde_json::from_str(json).expect("object literal is JSON");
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
}
