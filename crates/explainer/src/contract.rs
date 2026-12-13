//! `explainer schema` and `explainer docs`: the contract an author (or an agent) writes against.
//!
//! JSON schemas are derived from the same types the commands parse and print, so they cannot
//! drift from the code. The scene and kit declarations are the embedded `.d.ts` files.

use crate::{check, doctor, init, project, render, stage, still, verify, voice};
use schemars::{JsonSchema, schema_for};

/// What a schema name produces.
enum Kind {
    Json(fn() -> String),
    Text(&'static str),
}

fn json_of<T: JsonSchema>() -> String {
    serde_json::to_string_pretty(&schema_for!(T)).expect("a schema serializes")
}

pub const SCENE_DTS: &str = include_str!("scene.d.ts");

const SCHEMAS: &[(&str, &str, Kind)] = &[
    (
        "video",
        "JSON schema of video.toml (parse the TOML to JSON first)",
        Kind::Json(json_of::<project::RawVideo>),
    ),
    (
        "take",
        "JSON schema of takes/<id>.words.json",
        Kind::Json(json_of::<project::Take>),
    ),
    (
        "init",
        "JSON schema of `init --json` output",
        Kind::Json(json_of::<init::InitOutput>),
    ),
    (
        "check",
        "JSON schema of `check --json` output",
        Kind::Json(json_of::<check::CheckOutput>),
    ),
    (
        "voice",
        "JSON schema of `voice --json` output",
        Kind::Json(json_of::<Vec<voice::SceneReport>>),
    ),
    (
        "doctor",
        "JSON schema of `doctor --json` output",
        Kind::Json(json_of::<doctor::Report>),
    ),
    (
        "render",
        "JSON schema of `render --json` output",
        Kind::Json(json_of::<render::RenderOutput>),
    ),
    (
        "verify",
        "JSON schema of `verify --json` output",
        Kind::Json(json_of::<verify::VerifyOutput>),
    ),
    (
        "still",
        "JSON schema of `still --json` output",
        Kind::Json(json_of::<still::StillOutput>),
    ),
    (
        "scene",
        "TypeScript declarations for scene.ts (save as scene.d.ts)",
        Kind::Text(SCENE_DTS),
    ),
    (
        "kit",
        "TypeScript declarations for the effect kit (save as kit.d.ts)",
        Kind::Text(stage::KIT_DTS),
    ),
];

/// One line per schema name, for the no-argument listing and the unknown-name error.
pub fn schema_index() -> String {
    SCHEMAS
        .iter()
        .map(|(n, d, _)| format!("{n:<8} {d}\n"))
        .collect()
}

/// The schema or declarations named `name`, or `None` for an unknown name.
pub fn schema(name: &str) -> Option<String> {
    SCHEMAS
        .iter()
        .find(|(n, _, _)| *n == name)
        .map(|(_, _, k)| match k {
            Kind::Json(f) => f(),
            Kind::Text(t) => (*t).to_owned(),
        })
}

const SCENE_DOC: &str = r#"A scene is scenes/<id>/scene.ts with a default export:

  export default {
    // Build the DOM and every animation. Runs once, after fonts and images are ready.
    mount(root, scene) {
      root.innerHTML = `<h1>The differ</h1>`;
      scene.animate(root.querySelector("h1"), [{ opacity: 0 }, { opacity: 1 }],
                    { at: 500, duration: 400 });
    },
    // Optional, for anything that is not CSS or Web Animations. Must depend only on t.
    seek(t, scene) {},
  };

- Time inside a scene starts at 0 when the scene starts and is in milliseconds.
- Each scene mounts in its own open shadow root, so styles cannot leak between scenes.
- scene.animate(el, keyframes, { at, duration, easing }) makes a paused Web Animation.
  `at` is a number of milliseconds; named cues are not supported yet.
- scene.random() is a seeded generator: the same sequence on every run.
- scene.onSeek(fn) runs fn(t) on every seek before the scene's own seek; a returned promise
  is awaited.
- The effect kit (`docs kit`) is imported from "/__kit.js".
- Everything a scene shows must be a pure function of the time passed to seek: frames are
  rendered in any order and in parallel. `explainer check` rejects code that breaks this
  (`docs rules`).
"#;

const TYPES_DOC: &str = r#"Type-checking scenes. Write the declarations beside your scenes:

  explainer schema scene > scene.d.ts
  explainer schema kit   > kit.d.ts

kit.d.ts imports ./scene, so keep both in one directory. The kit is imported from
"/__kit.js", which TypeScript cannot resolve on its own; map it with tsconfig `paths`:

  {
    "compilerOptions": {
      "strict": true,
      "noEmit": true,
      "allowImportingTsExtensions": true,
      "module": "esnext",
      "moduleResolution": "bundler",
      "target": "es2022",
      "lib": ["es2022", "dom"],
      "paths": { "/__kit.js": ["./kit.d.ts"] }
    },
    "include": ["scenes/**/*.ts"]
  }

A scene imports its own helper modules with the .ts extension (the browser needs the exact path), so
allowImportingTsExtensions is required.

Then run `tsc -p .` (or `tsgo -p .`). Type a scene with `const scene: SceneModule = { ... }`, using `import type { SceneModule }`
from the relative path of scene.d.ts (e.g. "../../scene" for scenes/<id>/scene.ts).

`explainer check` does this for you: when tsgo or tsc is on PATH it type-checks every scene
with these declarations (written to a temp dir, not your project) and reports each error as an
EX-TYPE finding. Without either it says the type check was skipped and the exit code is
unchanged. `explainer doctor` shows which checker it would use.
"#;

const PREVIEW_DOC: &str = r#"Previewing a project in your own browser:

  explainer preview [DIR] [--port N] [--open]

serves DIR on 127.0.0.1 (port 0, the default, picks a free one) and prints the URL; with
--json it prints {"url": "..."}. The page plays one scene at a time with its own narration take
(takes/<id>.wav) when there is one. Pick a scene, drag the scrubber or press Play.

- The page sets the scene's time by calling its window.__seek(ms); it keeps no state but that
  time, so scrubbing in any order gives the same picture.
- Editing anything under scenes/ or takes/, or video.toml, reloads the page at the same scene
  and time. Files under out/ are not watched.
- Errors in video.toml or a scene are shown on the page; the server keeps running.
- This is a viewer for scenes, not the final video: transitions and music are not mixed in.
"#;

fn rules_doc() -> String {
    let mut out = String::from(
        "`explainer check` reports these codes in scene code. Each has a replacement.\n\n",
    );
    for r in check::RULES {
        out.push_str(&format!(
            "{}\n  why: {}\n  use: {}\n",
            r.code, r.reason, r.use_instead
        ));
    }
    out
}

const TOPICS: &[(&str, &str)] = &[
    ("scene", "the scene contract: mount, seek, scene.animate"),
    (
        "rules",
        "the codes `check` reports, and what to use instead",
    ),
    ("kit", "the effect kit declarations (kit.d.ts)"),
    ("types", "how to type-check scenes with tsc"),
    ("preview", "the local preview server and its live reload"),
];

/// One line per docs topic.
pub fn docs_index() -> String {
    TOPICS
        .iter()
        .map(|(n, d)| format!("{n:<8} {d}\n"))
        .collect()
}

/// The text of one docs topic, or `None` for an unknown topic.
pub fn docs(topic: &str) -> Option<String> {
    Some(match topic {
        "scene" => SCENE_DOC.to_owned(),
        "rules" => rules_doc(),
        "kit" => stage::KIT_DTS.to_owned(),
        "types" => TYPES_DOC.to_owned(),
        "preview" => PREVIEW_DOC.to_owned(),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_schema_name_resolves_and_json_ones_parse() {
        for (name, _, kind) in SCHEMAS {
            let text = schema(name).expect(name);
            if matches!(kind, Kind::Json(_)) {
                let v: serde_json::Value = serde_json::from_str(&text).expect(name);
                assert!(v.is_object(), "{name}");
            }
        }
        assert!(schema("nope").is_none());
    }

    #[test]
    fn video_schema_rejects_unknown_keys() {
        let v: serde_json::Value = serde_json::from_str(&schema("video").unwrap()).unwrap();
        assert_eq!(v["additionalProperties"], false);
    }

    #[test]
    fn rules_doc_lists_every_code() {
        let t = docs("rules").unwrap();
        for r in check::RULES {
            assert!(t.contains(r.code) && t.contains(r.reason), "{}", r.code);
        }
    }

    #[test]
    fn every_topic_resolves() {
        for (t, _) in TOPICS {
            assert!(docs(t).is_some(), "{t}");
        }
        assert!(docs("nope").is_none());
    }
}
