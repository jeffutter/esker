//! `esker schema` and `esker docs`: the contract an author (or an agent) writes against.
//!
//! JSON schemas are derived from the same types the commands parse and print, so they cannot
//! drift from the code. The scene and kit declarations are the embedded `.d.ts` files.

use std::path::Path;

use crate::transition::Kind;
use crate::{
    check, comments, doctor, init, layout, project, render, results, stage, still, style, verify,
    voice,
};
use belay_cli::{Contract, ContractReply};
use oxc_allocator::Allocator;
use oxc_parser::Parser;
use oxc_span::SourceType;
use schemars::{JsonSchema, schema_for};

pub const SCENE_DTS: &str = include_str!("scene.d.ts");

fn json_of<T: JsonSchema>() -> serde_json::Value {
    serde_json::to_value(schema_for!(T)).expect("a schema serializes")
}

/// Every schema and docs topic `esker schema` and `esker docs` serve.
pub fn contract() -> Contract {
    let paper = style::style_md_reply(Path::new(""), DEFAULT_STYLE);
    let Ok(ContractReply::Body(paper)) = paper else {
        unreachable!("the default style is built in");
    };
    Contract::new()
        .schema(
            "video",
            "JSON schema of video.toml (parse the TOML to JSON first)",
            json_of::<project::RawVideo>(),
        )
        .schema(
            "take",
            "JSON schema of takes/<id>.words.json",
            json_of::<project::Take>(),
        )
        .schema(
            "init",
            "JSON schema of `init --json` output",
            json_of::<init::InitOutput>(),
        )
        .schema(
            "check",
            "JSON schema of `check --json` output",
            json_of::<check::CheckOutput>(),
        )
        .schema(
            "layout",
            "JSON schema of `layout --json` output",
            json_of::<layout::LayoutOutput>(),
        )
        .schema(
            "review",
            "JSON schema of `review --json` output",
            json_of::<results::ReviewOutput>(),
        )
        .schema(
            "voice",
            "JSON schema of `voice --json` output",
            json_of::<Vec<voice::SceneReport>>(),
        )
        .schema(
            "doctor",
            "JSON schema of `doctor --json` output",
            json_of::<doctor::DoctorSchema>(),
        )
        .schema(
            "render",
            "JSON schema of `render --json` output",
            json_of::<render::RenderOutput>(),
        )
        .schema(
            "verify",
            "JSON schema of `verify --json` output",
            json_of::<verify::VerifyOutput>(),
        )
        .schema(
            "still",
            "JSON schema of `still --json` output",
            json_of::<still::StillOutput>(),
        )
        .schema(
            "comments",
            "JSON schema of `comments --json` output (comments.json is an array of its items)",
            json_of::<comments::CommentsOutput>(),
        )
        .schema(
            "timing",
            "JSON schema of timing.toml (parse the TOML to JSON first)",
            json_of::<render::RawTiming>(),
        )
        .schema_text(
            "scene",
            "TypeScript declarations for scene.ts (save as scene.d.ts)",
            SCENE_DTS,
        )
        .schema_text(
            "kit",
            "TypeScript declarations for the effect kit (save as kit.d.ts)",
            stage::KIT_DTS,
        )
        .doc(
            "author",
            "start here: scene and kit declarations and a style; `docs author <style>` picks one",
            author_doc(&paper),
        )
        .doc(
            "scene",
            "the scene contract: mount, seek, scene.animate",
            SCENE_DOC,
        )
        .doc(
            "rules",
            "the codes `check` reports, and what to use instead",
            rules_doc(),
        )
        .doc(
            "kit",
            "the effect kit declarations (kit.d.ts)",
            stage::KIT_DTS,
        )
        .doc("types", "how to type-check scenes with tsc", TYPES_DOC)
        .doc(
            "preview",
            "the local preview server and its live reload",
            PREVIEW_DOC,
        )
        .doc(
            "timing",
            "how long scenes last, transitions, music and effects, the frame cache",
            timing_doc(),
        )
        .doc(
            "timing-file",
            "timing.toml, the hand-written timeline: scenes, durations, [audio]",
            timing_file_doc(),
        )
        .doc(
            "voice",
            "the voice config: speech and align providers",
            VOICE_DOC,
        )
        .doc(
            "layout",
            "`layout`: overlap, clipping and off-canvas findings, covered text, data-overlap-ok",
            LAYOUT_DOC,
        )
        .doc(
            "layout-measure",
            "what `layout` measures: thresholds, covered text, text boxes, what it misses",
            LAYOUT_MEASURE_DOC,
        )
        .doc(
            "style",
            "a style: tokens.css, STYLE.md, sample scenes; `docs style <name>` prints one STYLE.md, `--scenes` its sample scenes",
            STYLE_DOC,
        )
        .doc(
            "shapes",
            "drawing with the kit, the shape() presets and a project's shapes/*.svg",
            SHAPES_DOC,
        )
        .doc(
            "comments",
            "comments.json: review comments pinned to a scene and time, and the `comments` commands",
            COMMENTS_DOC,
        )
        .doc(
            "readability",
            "the rules every style follows so a scene reads at a glance",
            READABILITY_DOC,
        )
}

const READABILITY_DOC: &str = r#"Rules every style follows. Apply them when planning each scene.

- A heading states the claim ("Heat starts at the bottom"), and the scene shows the evidence.
- On-screen labels are short and sit next to what they name. The narration supplies the sentences.
- One accent marks what the narration is about, when it says it.
- Cut anything that does not serve the point.
- Compare amounts by position or length, not area or colour.

Sources: Mayer's multimedia principles (coherence, signaling, redundancy, contiguity), Cleveland
and McGill on graphical perception, and the assertion-evidence slide studies (small samples,
disputed)."#;

const COMMENTS_DOC: &str = r#"Review comments live in one file, comments.json at the project root (beside video.toml).
It is a JSON array sorted by id, pretty-printed with a trailing newline so it diffs well:

  [
    { "id": 1, "scene": "intro", "time_ms": 1500, "text": "title is too small",
      "status": "open" }
  ]

Fields: id (integer; the largest id plus one for a new comment; never reused), scene (a scene id
from video.toml), time_ms (scene-local milliseconds; not checked against the scene's length), text,
status, and note (omitted until `resolve` sets one). A missing file means no comments.

Status lifecycle: a new comment is `open`. `resolve` makes it `addressed` and stores a note.
`reopen` makes it `reopened` and keeps the note. Comments are never deleted.

Commands (all take --dir, default "."):
  esker comments [--all] [--json]          open and reopened comments; --all adds addressed ones
  esker comments add <scene> --at <ms> <text>
  esker comments resolve <id> [--note <text>]
  esker comments reopen <id>

The default listing never shows addressed comments. An unknown scene or id exits 3 (not found).
The file is replaced atomically, but two writers at once can lose an update.
`esker schema comments` describes the `comments --json` document."#;

const SHAPES_DOC: &str = r#"Draw the thing you are explaining as your own inline SVG. For labelled boxes, arrows and movement
along a path, use the kit (`docs kit`) instead of your own geometry: box() and arrow() return
markup for your <svg> string, flow() keeps marks moving along a path, and connect() draws an arrow
between two elements. `esker check` reports an unknown literal side of connect() (EX-CONNECT).

shape(scene, name, params) inserts a drawn part as real SVG elements. The presets are
node, cells, cog, lock-key, card and cable; every shape also takes x, y and into. For a labelled
box or an arrow use box() and arrow(). Run `esker docs shapes` inside a project for
each shape's params and defaults, including the project's own shapes/<name>.svg. `esker check`
reports an unknown shape or param (EX-SHAPE) with the nearest valid names. A preset is unfilled
unless you pass a fill (fill=, or c1= to c8= for cells), which names a --fill-* token."#;

const STYLE_DOC: &str = r#"A style is a directory that gives a video its look:

  styles/<name>/
    tokens.css    CSS custom properties, the only place colours, fonts and sizes are chosen
    STYLE.md      what the style looks like and when to use each token
    compact.css   optional, the properties that change at compact density
    scenes/       optional, at most three sample scenes, each scenes/<id>/scene.ts

Select it in video.toml with `style = "<name>"`. The name is lowercase letters, digits and "-".
The project's styles/<name>/ is used first, then the styles built into esker. A project
directory that is broken is an error; it does not fall back to a built-in of the same name.
`esker docs style <name>` prints that style's STYLE.md and nothing else;
`esker docs style <name> --scenes` prints its sample scenes' source instead.
Every style follows the rules in `esker docs readability`.
The built-in styles are `paper` (concept sketches), `terminal` (code walkthroughs),
`blueprint` (systems diagrams), `ledger` (numbers and comparisons) and `poster` (talks and
announcements). A video can name any with no styles/ directory; `esker docs style <name>` prints its guidance.
`esker init` names `paper` in video.toml and writes a copy to styles/paper/, which you may edit.
A style's sample scenes are in its scenes/ directory (styles/paper/scenes/ after init), and
`esker docs style <name> --scenes` prints them for any style: read them, or copy one scene.ts into
scenes/<id>/ to run it. They use its tokens, not raw colours.

Density. For dense technical scenes, set `density = "compact"` in video.toml (beside `style`;
the default is "normal"). compact.css is then appended after tokens.css, so the properties it
declares on :root win and the rest are inherited. `paper` ships one that shrinks --size-title,
--size-heading, --size-body and --size-label. A style without compact.css cannot be compact; a
styles/paper/ written by an older `init` has none, so add one:

  :root { --size-title: 80px; --size-heading: 48px; --size-body: 28px; --size-label: 24px; }

Validation, each failure naming the file and the fix:
- tokens.css exists, is not empty, declares at least one custom property (`--name: value`) and
  has balanced braces.
- at compact density, compact.css passes the same checks as tokens.css.
- STYLE.md exists and is not empty.
- scenes/ holds at most three entries.

Token naming. Declare tokens on :root with these prefixes:
  --color-*   text and background colours:   --color-bg, --color-fg, --color-muted, --color-accent
  --fill-*    shape fills, one per concept:  --fill-blue, --fill-pink
  --font-*    font families:                 --font-display, --font-body, --font-mono
  --size-*    type sizes:                    --size-title, --size-heading, --size-body, --size-label
  --stroke    the line width of diagram strokes (a single token)
  --space-*   gaps and padding:              --space-1, --space-2, --space-3
  --margin-safe  the distance content keeps from every edge

page() of the kit (`docs kit`) reads --color-bg, --color-fg, --color-muted, --color-accent, the
three --font-*, the four --size-*, --space-3, --margin-safe and --stroke, and makes a
.fill-<name> class for every --fill-<name>. Declare them all, so that scenes built on it look right.

Tokens are written on :root in the file; scenes live in a shadow root, so esker applies them
to the scene's :host (every element in the scene inherits them). Write plain `:root { ... }`, not
html or body rules. @font-face blocks in tokens.css work too: esker moves them to the page
and serves url(file) from the style directory, so keep font files beside tokens.css.

Using tokens in scenes. Scene code and inline SVG refer to tokens with var(), never a literal
value:

  <rect fill="var(--fill-blue)" stroke="var(--color-fg)" stroke-width="var(--stroke)"/>
  <text style="font-family: var(--font-body); fill: var(--color-fg)">label</text>

STYLE.md holds what tokens.css cannot say: the mood, which token goes with which role, what to
avoid, and how a typical scene is laid out.
"#;

const SCENE_DOC: &str = r#"A scene is scenes/<id>/scene.ts with a default export:

  import { page } from "/__kit.js";

  export default {
    // Build the DOM and every animation. Runs once, after fonts and images are ready.
    mount(root, scene) {
      // A titled full-canvas page in the style; draw your own HTML, SVG and CSS into it.
      const content = page(scene, "The differ");
      content.innerHTML = `<p class="label">old against new</p>`;
      scene.animate(content.querySelector("p"), [{ opacity: 0 }, { opacity: 1 }],
                    { at: 500, duration: 400 });
    },
    // Optional, for anything that is not CSS or Web Animations. Must depend only on t.
    seek(t, scene) {},
  };

- Shared code lives in the project's lib/ directory (<project>/lib/*.ts) and a scene imports it
  as `import { x } from "../lib/x.ts"` (full file name, with the .ts extension). The preview and
  every render serve lib/ at that URL, and editing a lib/ file invalidates cached frames of every
  scene. `lib` is therefore not a valid scene id. A relative import that leaves scenes/<id>/ any
  other way, or names a file that does not exist, fails at runtime; `esker check` reports it as
  EX-IMPORT, naming the import and the fix. A load failure names the import that failed.
- Time inside a scene starts at 0 when the scene starts and is in milliseconds.
- Each scene mounts in its own open shadow root, so styles cannot leak between scenes.
- scene.animate(el, keyframes, { at, duration, easing }) makes a paused Web Animation.
  `at` is milliseconds, or a string: a cue name, `cue+0.3s`, `cue-200ms`, `1.5s`, `500ms`.
- Several animations on one element (scene.animate calls made in mount, kit effects included)
  combine per CSS property as a timeline, in any call order. Before the earliest start the
  earliest animation's first keyframe shows. From then on the animation with the latest start
  wins, and a finished one holds its end state until the next starts. With equal starts the
  later call wins; composite "add" still adds. Each animation begins from its own first
  keyframe, so fadeOut after dim jumps back to opacity 1 before it fades.
- Cue names come from `<mark name="x"/>` in narration.xml; each is the start of the word after
  the mark, from the take's word times. They work in scene code (`scene.animate(el, kf,
  { at: "x+0.3s" })`), in `esker still <scene>@x` and in the preview. An unknown name is an
  error that lists the known ones.
- scene.cues is the name-to-milliseconds map. scene.at("x+0.3s") resolves a time to a number.
  Kit effects take a cue directly: `rise(scene, el, { at: "x+0.3s" })`.
- A new scene needs scenes/<id>/index.html as well as scene.ts. Copy it from any scene that
  `esker init` wrote (they are identical); render fails without it.
- scene.random() is a seeded generator: the same sequence on every run.
- scene.onSeek(fn) runs fn(t) on every seek before the scene's own seek; a returned promise
  is awaited.
- The effect kit (`docs kit`) is imported from "/__kit.js".
- Everything a scene shows must be a pure function of the time passed to seek: frames are
  rendered in any order and in parallel. `esker check` rejects code that breaks this
  (`docs rules`).
- Post-processing works too: SVG filters (feTurbulence, feColorMatrix), CSS filters (sepia, blur),
  canvas 2D and WebGL all render, as long as whatever changes with time is set inside seek(t):
  a filter seed or attribute, the canvas redrawn, a shader uniform followed by a draw call. For
  WebGL create the context with `preserveDrawingBuffer: true`. Tested: a feTurbulence filter with
  CSS sepia and a WebGL fragment shader, in small scenes (1280x720 and 640x360), and `verify`
  matched the sampled frames. Heavy WebGL (large textures, many draw calls) is untested.
  A grain over a whole page, new noise 12 times a second:

    import type { SceneModule } from "../../scene";
    import { page } from "/__kit.js";

    let noise: Element;

    const scene: SceneModule = {
      mount(_root, scene) {
        const content = page(scene, "Grain");
        content.innerHTML = `<p class="body">Film grain over the whole scene</p>
          <svg width="0" height="0" style="position:absolute">
            <filter id="grain" x="0" y="0" width="100%" height="100%">
              <feTurbulence id="noise" type="fractalNoise" baseFrequency="0.8" numOctaves="2" seed="1"/>
              <feColorMatrix type="saturate" values="0"/>
              <feComponentTransfer><feFuncA type="linear" slope="0.25"/></feComponentTransfer>
              <feBlend in="SourceGraphic" mode="multiply"/>
            </filter>
          </svg>`;
        noise = content.querySelector('#noise')!;
        content.style.filter = "url(#grain) sepia(0.4)";
      },
      seek(t) {
        noise.setAttribute("seed", String(Math.floor(t / (1000 / 12))));
      },
    };

    export default scene;
"#;

const TYPES_DOC: &str = r#"Type-checking scenes. Write the declarations beside your scenes:

  esker schema scene > scene.d.ts
  esker schema kit   > kit.d.ts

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
      "rootDirs": [".", "./scenes"],
      "paths": { "/__kit.js": ["./kit.d.ts"] }
    },
    "include": ["scenes/**/*.ts"]
  }

A scene imports its own helper modules with the .ts extension (the browser needs the exact path), so
allowImportingTsExtensions is required. It imports shared code in <project>/lib/ as "../lib/x.ts", the
URL the browser uses; the "./scenes" entry in rootDirs is what lets TypeScript resolve that.

Then run `tsc -p .` (or `tsgo -p .`). Type a scene with `const scene: SceneModule = { ... }`, using `import type { SceneModule }`
from the relative path of scene.d.ts (e.g. "../../scene" for scenes/<id>/scene.ts).

`esker check` does this for you: when tsgo or tsc is on PATH it type-checks every scene
with these declarations (written to a temp dir, not your project) and reports each error as an
EX-TYPE finding. Without either it warns that the type check was skipped and the exit code is
unchanged. `esker doctor` shows which checker it would use.
"#;

const PREVIEW_DOC: &str = r#"Previewing a project in your own browser:

  esker preview [DIR] [--port N] [--open]

serves DIR on 127.0.0.1 (port 0, the default, picks a free one) and prints the URL; with
--json it prints {"url": "..."}. It runs until SIGINT or SIGTERM. The page plays one scene at a time. Pick a scene, drag
the scrubber or press Play.

- The page sets the scene's time by calling its window.__seek(ms); it keeps no state but that
  time, so scrubbing in any order gives the same picture.
- Editing anything under scenes/ or takes/, or video.toml, reloads the page at the same scene
  and time. Files under out/ are not watched.
  When the OS file watcher cannot start (a sandbox), preview polls every 500ms and warns once.
- A scene lasts as long in preview as render draws it: its take (or its last word when there is
  no take) plus `tail_ms`, plus the frames that sit under the transition into the next scene
  (`esker docs timing`). The transition itself is not drawn, but the sound of those last frames
  is the video's: it can include the next scene's narration and music coming in, under the
  outgoing scene's picture.
- Sound: with [[music]] or [[effect]] in video.toml, preview plays the music and effects with
  the narration from a mix of the whole video made in the background with the code render uses,
  so levels, ducking, fades and beat-timed effects are the same as in the MP4. It needs ffmpeg
  and takes a few seconds for a long video (about 7 s for 2.5 minutes); until it is ready the
  page says "mixing" and plays the narration take, and it starts using the mix when it is ready.
  Editing video.toml, a take or an audio file (also files outside scenes/ and takes/) makes a new
  mix; an out-of-date mix is dropped, never played. Without ffmpeg, or when the mix fails
  (a missing audio file, a beat position that does not resolve), the page shows why and plays the
  narration take. A project with no music and no effects is not mixed: each scene plays its take.
- Errors in video.toml, a scene or a take are shown on the page; the server keeps running.
- A reviewer adds, resolves and reopens comments from the scrubber; they are served at
  /api/comments and stored in comments.json, which is not watched and never affects render or
  verify (`esker docs comments`).
- This is a viewer for scenes, not the final video: transitions are not drawn, and only one scene
  plays at a time (there is no playing the whole video through).
"#;

fn rules_doc() -> String {
    let mut out = String::from(
        "`esker check` reports these codes in scene code. Each has a replacement.\n\n",
    );
    for r in check::RULES {
        out.push_str(&format!(
            "{}\n  why: {}\n  use: {}\n",
            r.code, r.reason, r.use_instead
        ));
    }
    out
}

/// The style of `docs author` and `docs style` when none is named.
pub const DEFAULT_STYLE: &str = "paper";

/// The declarations of a `.d.ts` file without its comments and blank lines.
fn strip_comments(dts: &str) -> String {
    let allocator = Allocator::default();
    let parsed = Parser::new(&allocator, dts, SourceType::d_ts()).parse();
    assert!(parsed.diagnostics.is_empty(), "embedded .d.ts parses");
    let mut code = String::with_capacity(dts.len());
    let mut from = 0;
    for comment in &parsed.program.comments {
        code.push_str(&dts[from..comment.span.start as usize]);
        from = comment.span.end as usize;
    }
    code.push_str(&dts[from..]);
    code.lines()
        .map(str::trim_end)
        .filter(|l| !l.is_empty())
        .map(|l| format!("{l}\n"))
        .collect()
}

/// The one read before writing a first scene: what the skill does not say. The declarations are
/// generated from the embedded `.d.ts` files, so they cannot drift.
pub fn author_doc(style_md: &str) -> String {
    format!(
        "What you need to write scenes, besides the skill.\n\n\
         ## scene.d.ts: what scene.ts exports and receives\n\n{}\n\
         ## kit.d.ts: imported from \"/__kit.js\"\n\n{}\n\
         ## What the declarations do not say\n\n{AUTHOR_NOTES}\n\
         ## The style (its STYLE.md)\n\n{}\n\n\
         The comments behind each declaration are in `esker docs scene` and `esker docs kit`. The \
         style's sample scenes are optional.\n",
        strip_comments(SCENE_DTS),
        strip_comments(stage::KIT_DTS),
        style_md.trim_end(),
    )
}

const AUTHOR_NOTES: &str = r#"- Times are scene-local: milliseconds, or "cue", "cue+0.3s", "cue-200ms", "1.5s", "500ms".
  Points are [x, y]. Each scene has its own shadow root, so its styles do not leak.
- Effects start at 0 unless `at` says otherwise. Default durations in ms: fade 500, rise 600,
  pop 500, swing 1200, draw 800, build 1000, mark 600, fadeOut 400, dim 400, count 1000.
- Several animations on one element (scene.animate and effects) combine per CSS property as a
  timeline, in any call order: the latest start wins and holds its end state; with equal starts the
  later call wins. Each begins at its own first keyframe, so fadeOut after dim jumps back to 1.
- fade and rise hide the element before `at`; fadeOut and dim show it until then. pop and swing
  measure the element when called, so give it its content first.
- draw() and build() show nothing of `el` before `at`, so keep what must show earlier outside the
  group. On an arrow (give it an `id`) the shaft draws first, then the head and label.
- box(): "\n" in `label` starts a new line; the label never wraps or shrinks. `fill: "blue"` means
  var(--fill-blue); without `fill` the box is unfilled.
- flow(), connect() and shape() insert elements: call them from mount, once their targets are in the
  DOM. connect() measures resting positions and does not follow an element that moves later.
- page(): without a heading, make a title card with your own <h1 class="title">. `.content` is a
  centred column; an <svg> directly in it with no width or height fills it (with a heading, use
  viewBox="0 0 1152 460"). In an <svg>, shapes are unfilled with an outline and text is label size.
  Setting scene.root.innerHTML after page() removes the page.
"#;

fn timing_doc() -> String {
    TIMING_TEMPLATE
        .replace("{transition names}", &Kind::name_list())
        .replace(
            "{transitions}",
            &Kind::described_list().replace("), ", "),\n  "),
        )
}

const TIMING_TEMPLATE: &str = r#"`esker render <dir>` and `verify <dir>` take the project directory (or its video.toml)
and work out the timing themselves; you do not write a timing file.

- A scene lasts its take (takes/<id>.wav) plus `tail_ms`, rounded up to whole frames, plus the
  transition into the next scene. A scene with no take WAV yet (a scene with no take files at all, or the placeholder takes `init`
  writes) lasts its last word in place of the take, has no narration, and render warns.
- `tail_ms` (default 700, set it per scene in video.toml) is the pause between scenes: the quiet
  after speech before the next scene, or the transition to it, starts. A transition never cuts
  into narration. Leave a longer pause after a dense scene, and raise it too when a last animation
  outlasts the speech.
- A silent scene sets `duration` ("2s", "1500ms", or "4 bars" with a beat grid, below) in its `[[scene]]` and has no narration.xml,
  or one with no spoken words. It lasts exactly `duration` rounded to whole frames, plus the
  transition into the next scene (so the next scene starts `duration` after it), has no take, no
  warning about a missing take, and `voice` and `captions` skip it. Silence is explicit: without
  `duration`, a missing or empty narration.xml is an error. `tail_ms` is an error on a silent
  scene. On a narrated scene `duration` is the length it lasts instead of take plus `tail_ms`; it
  fails, naming both lengths, when the take plus `tail_ms` does not fit. Speech is never cut.
- Beat grid. For a music-first video put a tempo table in video.toml and give scenes a length in
  bars or beats instead of time. The tempo is declared, never detected:

    [beats]
    bpm = 128            # above 0, at most 1000; may be fractional
    beats_per_bar = 4    # default 4
    offset_ms = 1200     # where bar 1 beat 1 falls in the finished video (default 0)

    [[scene]]
    id = "drop"
    duration = "4 bars"  # or "2 beats", "1.5 beats"; singular and plural both work

  Beat k falls at offset_ms + k * 60000 / bpm on the finished video's timeline, so the grid does
  not depend on how a music file is trimmed. One constant tempo per video; there are no tempo
  changes or named sections. A bar or beat length without a `[beats]` table, or a bad tempo, is an
  error that names the line in video.toml. A scene with such a `duration` ends N beats after
  the first beat at or after where it starts (within half a frame). It starts where the previous
  scene ended, so a scene after a narrated scene that ended off the grid is a little longer than
  N beats (it absorbs the gap) and every later beat scene is on the grid. The first scene starts at 0
  and so lasts offset_ms plus N beats; the next starts N beats after the downbeat. Each grid
  boundary is an exact time rounded once to a frame, and a scene's frames are the difference of
  two rounded boundaries, so 100 one-beat scenes at 128 BPM and 30 fps never drift. A transition
  into or out of a beat scene overlaps its end and never moves a start. A narrated scene may use
  a beat `duration` too, with the same "take plus tail must fit" error, and so may a silent one.
  Projects without `[beats]` are timed exactly as before.
- Beat positions inside a scene. With a `[beats]` table, wherever a time is accepted (`scene.at`,
  `scene.animate`, kit effect options, an effect's `at`, `esker still SCENE@TIME`) write
  `beat:3`, `bar:2` or `bar:2+0.1s` (an offset like `-200ms` works too). Counting is 1-based and
  from the scene's start: `beat:1` is the first beat at or after the scene's start (within half
  a frame), `bar:1` is the first bar downbeat at or after it, so in a scene that starts on a
  downbeat `beat:1` and `bar:1` agree and `bar:2` is beats_per_bar beats later. A count may be
  fractional (`beat:2.5`). The position is an exact grid time minus the scene's real start,
  rounded once to ms (a first beat up to half a frame before the start counts as at the start), so it lands on the song's beat and not on one shifted by the scene's
  rounding to a frame. An effect is written `intro:beat:3`; only the first `:` splits scene from
  time. Mark names cannot contain `:`, so a mark named "beat" or "bar-2" is still a mark. Without
  `[beats]` these forms are an error. A change of bpm, beats_per_bar or offset_ms, or anything
  that moves the scene's start, re-renders the scenes it touches.
- Each take plays where its scene starts. A transition (`transition = {transition names}`,
  `transition_ms`, default 700, rounded to whole frames) overlaps the end of the previous scene,
  so the next scene starts earlier and the video is shorter by that overlap. Narration and the
  cue times of `[[effect]]` entries move with it; you never add the overlap yourself.
  A scene with no `transition` is a hard cut: it starts when the previous scene ends, with no
  overlap. The values are {transitions}.
  There is no "cut" value (it is an error), and `transition_ms` without `transition` is an error.
- Each take is brought to one speech loudness (-20 LUFS) inside the mix, so scenes do not jump
  in level; the take files are not changed, so word times and cues hold. A speech leveller also
  evens out loudness drift inside a take. It is meant for generated speech: set
  `speech_leveller = false` in video.toml for recorded takes.
- `music` and `effect` entries in video.toml are mixed in. A `[[music]]` entry's `gain_db` is
  relative to that narration level; an effect has no `gain_db` and plays at its file's own level.
  Each `[[music]]` bed loops to the length of the video, fades in over 0.5 s and out over the
  last 1 s (the fade-out only when the video is 2 s or longer), and ducks under narration: it is
  compressed against the narration (threshold 0.02, ratio 8, attack 20 ms, release 400 ms), so it
  drops while someone speaks and comes back after. With no narration at all it is not ducked.
  Narration is optional; a project of music only is fine. Several beds are mixed together.
- Place a bed with `at`, `from_ms`, `to_ms`, `fade_in_ms` and `fade_out_ms`. `at` is the same
  "scene:cue+offset" as an effect's (so `at = "intro:beat:3"` works with a `[beats]` table) and
  starts the bed there instead of at 0. `from_ms` and `to_ms` pick the part of the file: with
  `to_ms` that part plays once and the bed ends; without it the bed runs to the end of the video
  and loops (the part from `from_ms` to the end of the file, when `from_ms` is set). `fade_in_ms`
  (default 500) and `fade_out_ms` (default 1000, only when the bed is heard for 2 s or more) are
  measured in what is heard: a part that runs past the end of the video is cut there and fades
  out at the video end. To play one song after another, give the first a `to_ms` and the second
  an `at` after it; to crossfade, overlap them and give the first a `fade_out_ms` and the second
  a `fade_in_ms`. A placed bed still ducks under narration. These fail with a message naming the
  bed: `to_ms` not after `from_ms`, `fade_in_ms` + `fade_out_ms` longer than what is heard in the
  video, an `at` at or after the end of the video, and, for a WAV file only, a `from_ms` or
  `to_ms` past the end of the file. A bed with none of these fields is mixed exactly as before.
  The whole mix then gets one linear gain to reach `loudness_lufs` (default -18), and a limiter
  holds the peaks; render says what it applied.
- An effect's `at` is "scene:cue+offset": a scene id, `:`, then a time inside that scene (a cue,
  `cue+0.3s`, `cue-200ms`, `1.5s`, `500ms` or plain milliseconds). `file` is relative to the
  project directory:

    [[effect]]
    file = "sounds/tick.wav"
    at = "intro:subtitle+0.3s"
- `check` reports each take's loudness and warns when a scene starts more than 3 dB louder or
  quieter than the previous one ended. The mix closes a jump of up to 6 dB itself, by raising or
  lowering the later take by the excess over 3 dB plus a small margin (at most 3 dB), so `jump_db`
  is the change that plays and there is no warning. A bigger jump is warned about; a new take of
  the same text gives nearly the same levels and does not remove it, so change the narration near
  the boundary and run `esker voice <dir>`, or record the take again. `check --json` also gives
  each take's drift (last 4 s of speech minus first 4 s, dB); it has no threshold.
- The MP4 is written to <dir>/out/video.mp4 unless `--out` says otherwise.
- The transition into a scene must fit inside that scene's take plus `tail_ms`; render says so
  and names `tail_ms` when it does not.

Caching: `render` keeps finished frames in $ESKER_CACHE/frames (default ~/.cache/esker/frames),
one directory per scene. A frame is reused when the scene's files, its cue times (takes), the
style, the runtime and kit, size, fps, the browser version and the esker version are all
unchanged; a transition's frames also depend on the outgoing scene. Reused frames are the same
bytes a fresh render produces, so the MP4 is identical. Directories unused for 14 days are
deleted after a cached render. Installed system fonts and other things outside the project are not
in the key: `render --no-cache` renders every frame fresh and reads and writes no cache. `verify`,
`still` and `preview` never use the cache.

For a timeline built by hand, `render` and `verify` also take a timing file; a project never
needs one (`esker docs timing-file`).
"#;

fn timing_file_doc() -> String {
    // The example scene shows "crossfade"; its comment names the others.
    let others: Vec<String> = Kind::ALL
        .iter()
        .filter(|(_, kind, _)| *kind != Kind::Crossfade)
        .map(|(name, ..)| format!("{name:?}"))
        .collect();
    TIMING_FILE_TEMPLATE.replace("{other transitions}", &others.join(", "))
}

const TIMING_FILE_TEMPLATE: &str = r#"timing.toml is the low-level format underneath, for a timeline built by hand: `render` and
`verify` also take any .toml file that is not video.toml. Paths are relative to the timing file.
`esker schema timing` is its JSON schema.

  schema = 1
  size = [1920, 1080]
  fps = 30

  [[scene]]
  dir = "scenes/intro"        # holds index.html, scene.ts
  duration_ms = 2000

  [[scene]]
  dir = "scenes/middle"
  duration_ms = 4000
  transition = "crossfade"    # or {other transitions}; leave it out for a hard cut; not allowed on the first scene
  transition_ms = 700         # default 700; rounded to whole frames

  [audio]                     # leave it out and the MP4 is silent (render and verify warn if takes exist)
                              # narration is optional: an [audio] with only [[audio.music]] and/or
                              # [[audio.effect]] renders with no warning
  target_lufs = -18           # the default
  speech_leveller = true      # the default; false for recorded takes
  [[audio.narration]]
  file = "takes/intro.wav"
  at_ms = 0
  [[audio.narration]]
  file = "takes/middle.wav"
  at_ms = 1300
  [[audio.music]]
  file = "bed.wav"
  gain_db = -12
  [[audio.effect]]
  file = "tick.wav"
  at_ms = 1500

- A scene lasts duration_ms (frames = round(duration_ms * fps / 1000)). It must cover that
  scene's narration and its last animation. `voice` writes takes/<id>.words.json with the word
  times inside the scene, in milliseconds from the scene start. A scene with no take files plays
  with evenly spaced placeholder words made from its narration until `voice` runs.
- Every at_ms is on the FINAL video timeline, not scene-local.
- A transition overlaps the end of the previous scene with the start of this one, so each one
  makes the video shorter by round(transition_ms * fps / 1000) frames. A scene starts at the
  sum of the earlier duration_ms minus the sum of the earlier transitions' overlaps.
  Example: fps 30, scene a 2000 ms, scene b with transition_ms 700 (21 frames = 700 ms). b
  starts at 2000 - 700 = 1300 ms, so b's narration take plays at at_ms = 1300 (plus any pause
  you want), not 2000. A word at 400 ms in b's words.json is at 1700 ms in the video.
- narration and effect clips need at_ms. music is a bed under everything (gain_db optional,
  relative to the narration level, default 0): it loops to the video length, fades in over 0.5 s
  and out over the last 1 s, and ducks under narration. A bed may also set at_ms (where it starts
  on the final timeline, default 0), from_ms and to_ms (the part of the file; with to_ms it plays
  once, without it the bed loops to the end of the video), fade_in_ms and fade_out_ms. Fades are
  measured in what is heard: a part that runs past the end of the video is cut there and fades
  out at the video end. A bed fails with a message naming the file when to_ms is not after
  from_ms, the fades are longer than what is heard in the video, at_ms is after the video ends,
  or (WAV files only) from_ms or to_ms is past the end of the file.
- Narration is optional. A timeline whose [audio] has only [[audio.music]] (and/or effects)
  renders and verifies with no warning and a music track in the MP4. The silent-audio warning
  fires only when there is no [audio] table at all and takes exist.
  Audio is mixed to target_lufs; `render --json` reports what was measured.
"#;

const VOICE_DOC: &str = r#"A voice turns narration.xml into takes/<id>.wav and takes/<id>.words.json. A scene with neither
file loads and checks with placeholder words until `esker voice` makes them. video.toml names it
(`voice = "narrator"`, where `narrator` is the table key `[voice.narrator]` in the config, here and
in the example below); the providers live in your user config, outside the project.

Config file, first that applies:
  1. $ESKER_CONFIG
  2. $XDG_CONFIG_HOME/esker/config.toml
  3. ~/.config/esker/config.toml

  XDG_CONFIG_HOME and ESKER_CONFIG must be exported into the environment of the `esker`
  process; a shell variable that is set but not exported is not seen. A relative XDG_CONFIG_HOME
  or HOME is ignored (the next step applies), and an empty value counts as unset. To try a config without
  touching your own, use a sandbox:
    mkdir -p /tmp/sbx/esker && cp config.toml /tmp/sbx/esker/config.toml
    export XDG_CONFIG_HOME=/tmp/sbx && esker voice <dir>
  or `ESKER_CONFIG=/tmp/sbx/c.toml esker voice <dir>` (the path is used as given, not
  relative to HOME).

  The API key named by `api_key_env` is read from the same environment.

  `esker doctor --install` puts the browser in the cache directory, first that applies:
    $ESKER_CACHE/browser, $XDG_CACHE_HOME/esker/browser, ~/.cache/esker/browser
  (ESKER_BROWSER_URL and ESKER_BROWSER_SHA256 together select a mirror; ESKER_BROWSER
  names a browser to use instead.) Earlier versions installed under ~/Library/Caches/esker;
  such a browser is not found and is downloaded again.

  [voice.narrator]
  speech = { kind = "openai-speech", base_url = "http://localhost:8080", model = "kokoro", voice = "af_heart" }
  align  = { kind = "audiocpp-align", base_url = "http://localhost:8080", model = "qwen3-align" }

- Each voice has a `speech` table (required) and an `align` table (optional). Each table has a
  `kind`: command (run = ["program", "arg"...], JSON on stdin), file (dir = "recordings", speech
  only), openai-speech (POST /v1/audio/speech; base_url and model required, other keys are sent
  as is), audiocpp-align (POST /v1/audio/alignments; base_url and model required, language
  defaults to "en").
- The align table is needed when the speech provider returns no word times.
- The align model id is sent as written and must match the server's id exactly. For the audio.cpp
  aligner behind a proxy it is `qwen3-align`; an alias such as `align` is rejected.
- HTTP providers (openai-speech, audiocpp-align) and the browser download honour HTTP_PROXY,
  HTTPS_PROXY, ALL_PROXY and NO_PROXY (upper or lower case); https:// goes through a CONNECT tunnel.
  NO_PROXY lists hosts to reach directly.
- `base_url` is used literally: no $VAR or ~ expansion. Only `api_key_env` names an environment variable.
- A key is named by `api_key_env = "OPENAI_API_KEY"` (the variable's name, never the value).
- `esker voice <dir>` makes only missing and stale takes. `--scene ID --force` makes one scene's
  take again although it is fresh (--force needs --scene). It replaces the old take, with no copy
  kept; word times change, and marks resolve against the new ones. A provider with a fixed seed
  can return the same audio: then change the seed (which makes every take stale) or edit the
  narration. With the `file` provider, record again and then force.
- `--scene ID` on a silent scene reports `silent` (nothing to voice) and exits 0.
- With no config or no voice in video.toml, `esker voice` exits 2 (usage). The placeholder takes that
  `init` writes still render; say that no real narration was produced.
"#;

const LAYOUT_DOC: &str = r#"`esker layout [DIR] [--scene ID] [--min-area PX2]` measures what `check` cannot see: where
things end up on the canvas. Run it after `check` and before `render`. It needs a browser.

Each scene is drawn alone at its start, at every narration mark, at its midpoint and at its last
frame. With `[beats]` it is also drawn at every bar downbeat, at most 32 per scene: a scene with
more takes every 2nd, 3rd and so on, from its first. What shows only between those times is not
seen. These are reported:

  text-text     two pieces of text overlap
  text-media    text overlaps an image, canvas, video, or an svg shape painted on top of it
  stroke-text   an svg outline or a CSS border runs through text
  overflowing-text
                text leaves its box (an HTML background or border, an svg filled <rect>)
  off-canvas    an element is partly or wholly outside the video
  clipped-text  text is cut off by overflow: hidden, clip, auto or scroll
  clipped-shape an svg shape reaches outside an <svg> that clips. esker sets `overflow: visible`
                on every svg, so this needs a scene's own `svg { overflow: hidden }`
  small-text    text drawn smaller than 24px on a 720 high canvas (36px at 1080); make it larger,
                or mark an intended small text `data-overlap-ok`
  low-contrast  text whose colour is below 4.5:1 against its background (3:1 for large text);
                change the text or background colour, or mark intended text `data-overlap-ok`

A finding whose text is completely hidden behind an opaque element goes in a separate `covered`
list, which does not set the exit code. A covered element is still in the page: delete it if it is
not meant to be there. Thresholds, how text is measured and what is not checked are in
`esker docs layout-measure`.

Each finding has the scene, the times it was seen at (scene-local ms), CSS selectors (`>>>`
crosses a shadow root), one rect {x,y,w,h} per selector and `overlap_area` in square pixels.
Text output is one line per finding:
  click@0,4500ms  text-media  #a [100,400 52x36] vs rect#button [120,330 80x100]  area=336

Reading and silencing findings:
- Look at a still at the reported time first (`esker still <scene>@<ms>`). Fix real
  overlaps by moving or resizing elements.
- Intentional overlaps (a label on a picture, stacked layers) are marked with the attribute
  data-overlap-ok on the element. It silences the element and everything inside it, for every
  kind of finding.
- A scene that is deliberately stacked or runs type off the canvas as a whole takes
  `allow_bleed = true` on its `[[scene]]` in video.toml instead. Prefer it to `data-overlap-ok`
  on the scene's main element: text-text, text-media, stroke-text, off-canvas and
  overflowing-text findings in that scene go in a separate `allowed` list (same fields and
  kinds, an `allowed  ` prefix in text output) and do not set the exit code, while small-text,
  low-contrast, clipped-text and clipped-shape still do. Review the `allowed` list: an accident
  shows up there.
- Slivers are ignored below --min-area (default 100 square pixels, about a 10 by 10 box); raise
  it to ignore more. For off-canvas it applies to the part outside the canvas.
- Elements animating in (rise, fade, build) can overlap or sit off-canvas at time 0 or mid-way
  through an animation; the finding's times say when. Mark intended ones with data-overlap-ok.
  Transitions between scenes are not measured, only each scene alone.

Exit codes: 0 clean (covered and allowed entries do not count), 1 findings, 3 unknown --scene, 4 the project
cannot load, 6 no browser. With --json the document is `esker schema layout`. The same project
gives the same output on one machine, run after run; text widths depend on installed fonts, so
other machines may differ slightly.
"#;

const LAYOUT_MEASURE_DOC: &str = r#"How `esker layout` measures. `esker docs layout` says how to run it and fix what it finds.

At each sampled time it measures the boxes of every visible element, in the page and in open shadow
roots:

  text-text     an element and its own ancestor never count.
  text-media    media are <img>, <canvas>, <video> and svg shapes (rect, circle, ellipse, path,
                polygon, polyline, image, use). Inside one <svg> a shape is compared with text only
                when it is painted after the text (later in the document), has a visible fill or
                stroke, and is above the text at a sampled point (the 3x3 grid below). A shape
                before the text (a box the label sits on) or beside it is never reported; neither is
                a shape with pointer-events: none, which the hit test cannot see. A shape that paints
                no fill, and every <line>, is judged by stroke-text alone, in any <svg>. Mark an
                intentional shape on top `data-overlap-ok`. Only the element's box is measured, not
                what a canvas draws.
  stroke-text   the stroke of an svg rect, circle, ellipse, line, polyline, polygon or path, or a
                CSS border of an element with no background, above or below the text. Only the
                outline counts, so a box or ring around its own label is clean, as are dash gaps (a
                stroke not yet drawn) and a stroke under an opaque box. A crossing shorter than the
                square root of --min-area (10px), or within 2px of the edge of the text, is ignored;
                `overlap_area` is the crossed length times the stroke width.
  overflowing-text
                for HTML text the box is itself or an ancestor with a background or a border on all
                four sides; the search stops at the first position: absolute or fixed element. For
                svg text it is the smallest filled <rect> drawn before it that holds its centre or its
                anchor point (the start, or the end for text-anchor end).
                Each side may be passed by 4px, top and bottom by 15% of the text's height when that
                is more. `overlap_area` is the text outside its box.
  off-canvas    the outermost element only; `overlap_area` is the part outside.
  clipped-text  by the element's own or an ancestor's overflow (a rendered frame cannot scroll);
                `overlap_area` is the part cut off.
  clipped-shape an svg shape (rect, circle, ellipse, path, polygon, polyline, image, use) reaches
                outside the outermost <svg> that holds it, stroke included, and that svg clips.
                esker sets `overflow: visible` on every svg, so strokes at an svg edge are drawn
                whole (the browser default is hidden, which halves a box stroke at x=0). The stroke
                is estimated as half the stroke width, scaled by the svg's transform, on every side
                of the shape's box; miter spikes, markers and vector-effect non-scaling-stroke are
                not modelled, and nested svg elements are not checked. A thin stroke cut off a
                small shape can fall below --min-area.
  small-text    the computed font size times the scale the text is drawn at: the svg screen matrix
                (viewBox and transform attributes) for svg text, the CSS transform and scale of
                each ancestor for HTML text. The floor is 24px at a canvas 720 high and grows with
                the canvas height. Smaller is reported, exactly 24px is not. `overlap_area` is
                the area of the text's boxes; --min-area does not apply. `data-overlap-ok` silences
                it.
  low-contrast  the WCAG 2.x contrast ratio (SC 1.4.3, relative luminance of the sRGB colours) of
                the text colour, with its opacity, over the background behind it: the opaque
                colour found by walking down what the browser paints under the text, compositing
                translucent layers. Large text needs 3:1: at least 24px (18pt) at a canvas 720
                high, or 18.67px (14pt) and bold, both growing with the canvas height. Everything
                else needs 4.5:1. Below is reported, exactly the minimum is not. Nothing is
                reported when the background cannot be resolved to one colour: a gradient,
                image, canvas, video, filter or blend mode behind, an element with opacity below
                1 around it, or a background that differs across the text. Text shadows are not
                modelled and text with a stroke is skipped. `overlap_area` is the area of the
                text's boxes; --min-area does not apply. `data-overlap-ok` silences it.

Not checked by stroke-text: <use> and <symbol> artwork, canvas drawings, strokes with
pointer-events: none, and the borders of rotated or skewed elements. For overflowing-text a box is an
ancestor of the text, so a sibling positioned behind HTML text is not one.

Covered: a finding between two elements where the text is hidden completely behind an opaque
element is not a finding. It goes in the `covered` list (same fields, a `covered  ` prefix in text
output). "Completely" means a 3x3 grid of points over each of its text rects all have, topmost, an
element with opacity 1 and a non-transparent background (HTML) or fill (svg shape or text) that is
not an <img>, <canvas> or <video>; the browser's own hit test (elementsFromPoint) decides, so svg
text counts by its glyph box and an element with pointer-events: none is never a cover.
Semi-transparent, partial and picture covers stay findings.

Allowed: in a scene with `allow_bleed = true` in video.toml, findings of the kinds text-text,
text-media, stroke-text, off-canvas and overflowing-text go in the `allowed` list (same fields,
an `allowed  ` prefix in text output) and never set the exit code. They are measured the same
way as any finding; only where they are listed changes. small-text, low-contrast, clipped-text
and clipped-shape stay findings, and `data-overlap-ok` works as before.

Text is measured line by line: each line's box is as wide as the line, so a wide block with a short
line does not count as wide, and as tall as its glyphs (ascenders to descenders), not the font's
full height, so lines whose baselines are 1.2 x the font size apart do not overlap. Rotated, skewed,
vertical and per-glyph placed text is measured by the full font box. Elements that are
display: none, visibility: hidden or fully transparent at that time are skipped, so an element that
has not faded in yet is not reported until it shows.
"#;

#[cfg(test)]
mod tests {
    use super::*;

    fn body(reply: belay_cli::ContractReply) -> String {
        match reply {
            belay_cli::ContractReply::Body(t) => t,
            other => panic!("expected a body, got {other:?}"),
        }
    }

    fn schema(name: &str) -> Option<String> {
        contract().schema_reply(Some(name)).ok().map(body)
    }

    fn docs(topic: &str) -> Option<String> {
        contract().docs_reply(Some(topic)).ok().map(body)
    }

    #[test]
    fn every_schema_name_resolves_and_json_ones_parse() {
        let c = contract();
        let belay_cli::ContractReply::Index(entries) = c.schema_reply(None).unwrap() else {
            panic!("no name lists the index");
        };
        assert_eq!(entries.len(), 15);
        for e in entries {
            let text = schema(&e.name).expect(&e.name);
            if e.name != "scene" && e.name != "kit" {
                let v: serde_json::Value = serde_json::from_str(&text).expect(&e.name);
                assert!(v.is_object(), "{}", e.name);
            }
        }
        assert!(schema("nope").is_none());
    }

    #[test]
    fn declaration_schemas_are_the_dts_text_unchanged() {
        use belay_core::Render;
        for (name, dts) in [("scene", SCENE_DTS), ("kit", stage::KIT_DTS)] {
            let reply = contract().schema_reply(Some(name)).unwrap();
            let mut want = dts.to_owned();
            if !want.ends_with('\n') {
                want.push('\n');
            }
            // `raw` is what `finish` writes under both --text and --json.
            assert_eq!(reply.raw(), Some(want.as_bytes()), "{name}");
        }
    }

    #[test]
    fn video_schema_states_the_tail_default_and_the_effect_time_syntax() {
        let v: serde_json::Value = serde_json::from_str(&schema("video").unwrap()).unwrap();
        let description = |def: &str, property: &str| {
            v["$defs"][def]["properties"][property]["description"]
                .as_str()
                .unwrap_or_else(|| panic!("{def}.{property} has no description"))
        };
        let default = format!("default {}", crate::project::DEFAULT_TAIL_MS);
        assert!(description("RawScene", "tail_ms").contains(&default));
        assert!(description("RawScene", "duration").contains("silent"));
        assert!(description("RawScene", "allow_bleed").contains("data-overlap-ok"));
        assert!(description("RawEffect", "at").contains("scene:cue+offset"));
        assert!(description("RawScene", "transition").contains("hard cut"));
        assert!(description("RawScene", "transition_ms").contains("700"));
        let file = description("RawMusic", "file");
        assert!(file.contains("loops") && file.contains("ducks"));
        assert!(description("RawMusic", "gain_db").contains("narration"));
        assert!(description("RawMusic", "at").contains("scene:cue+offset"));
        for p in ["from_ms", "to_ms", "fade_in_ms", "fade_out_ms"] {
            assert!(!description("RawMusic", p).is_empty(), "{p}");
        }
        let t: serde_json::Value = serde_json::from_str(&schema("timing").unwrap()).unwrap();
        let bed = |p: &str| t["$defs"]["RawBed"]["properties"][p]["description"].as_str();
        assert!(bed("at_ms").unwrap().contains("finished video"));
        assert!(bed("to_ms").unwrap().contains("once"));
    }

    #[test]
    fn schemas_and_timing_docs_describe_every_transition() {
        let field = |name: &str| {
            let v: serde_json::Value = serde_json::from_str(&schema(name).unwrap()).unwrap();
            v["$defs"]["RawScene"]["properties"]["transition"]["description"]
                .as_str()
                .expect("transition has a description")
                .to_owned()
        };
        for text in [field("video"), field("timing"), docs("timing").unwrap()] {
            assert!(text.contains("hard cut"), "{text}");
            for (name, _, description) in Kind::ALL {
                assert!(
                    text.contains(&format!("{name:?} ({description})")),
                    "{name}: {text}"
                );
            }
        }
    }

    #[test]
    fn docs_state_the_cut_the_music_bed_and_post_processing() {
        let t = docs("timing").unwrap();
        for w in ["hard cut", "loops", "fades in", "ducks under narration"] {
            assert!(t.contains(w), "{w}");
        }
        for w in ["from_ms", "to_ms", "fade_in_ms", "fade_out_ms", "crossfade"] {
            assert!(t.contains(w), "{w}");
        }
        assert!(t.contains("out at the video end"));
        let f = docs("timing-file").unwrap();
        assert!(f.contains("out at the video end"));
        assert!(f.contains("at_ms") && f.contains("from_ms") && f.contains("to_ms"));
        assert!(f.contains("Narration is optional") && f.contains("with no warning"));
        let s = docs("scene").unwrap();
        for w in ["WebGL", "SVG filters", "canvas", "seek(t)", "feTurbulence"] {
            assert!(s.contains(w), "{w}");
        }
    }

    #[test]
    fn help_lists_every_schema_name_and_doc_topic() {
        use belay_cli::ContractReply::Index;
        let c = contract();
        let root = <crate::Root as clap::CommandFactory>::command();
        let skill = skill_text();
        for (command, arg, reply) in [
            ("schema", "name", c.schema_reply(None)),
            ("docs", "topic", c.docs_reply(None)),
        ] {
            let Ok(Index(entries)) = reply else {
                panic!("no name lists the index");
            };
            let help = root
                .find_subcommand(command)
                .and_then(|s| s.get_arguments().find(|a| a.get_id() == arg))
                .and_then(|a| a.get_help())
                .expect(command)
                .to_string();
            let listed: Vec<&str> = help
                .split(|ch: char| !ch.is_alphanumeric() && ch != '-')
                .collect();
            for e in entries {
                assert!(listed.contains(&e.name.as_str()), "{command}: {}", e.name);
            }
            if command == "docs" {
                assert!(skill.contains(help.trim_end_matches('.')), "{help}");
            }
        }
    }

    #[test]
    fn video_schema_rejects_unknown_keys() {
        let v: serde_json::Value = serde_json::from_str(&schema("video").unwrap()).unwrap();
        assert_eq!(v["additionalProperties"], false);
    }

    #[test]
    fn beat_grid_is_in_the_video_schema_and_the_timing_doc() {
        let schema = schema("video").unwrap();
        for w in [
            "beats",
            "beats_per_bar",
            "offset_ms",
            "bpm",
            "4 bars",
            "beat:3",
        ] {
            assert!(schema.contains(w), "schema: {w}");
        }
        let t = docs("timing").unwrap();
        for w in [
            "[beats]",
            "Beat grid",
            "4 bars",
            "offset_ms",
            "absorbs the gap",
            "beat:3",
            "bar:2+0.1s",
            "1-based",
        ] {
            assert!(t.contains(w), "timing doc: {w}");
        }
    }

    #[test]
    fn rules_doc_lists_every_code() {
        let t = docs("rules").unwrap();
        for r in check::RULES {
            assert!(t.contains(r.code) && t.contains(r.reason), "{}", r.code);
        }
    }

    #[test]
    fn timing_and_voice_docs_cover_what_the_trial_missed() {
        let file = docs("timing-file").unwrap();
        for w in [
            "[[audio.narration]]",
            "at_ms",
            "[audio]",
            "Paths are relative to the timing file",
            "esker schema timing",
        ] {
            assert!(file.contains(w), "{w}");
        }
        assert!(!file.contains("video.toml. X"));
        let t = docs("timing").unwrap();
        assert!(t.contains("docs timing-file") && !t.contains("at_ms"));
        for w in [
            "transition_ms",
            "tail_ms",
            "duration",
            "silent scene",
            "out/video.mp4",
            "[[effect]]",
            "scene:cue+offset",
        ] {
            assert!(t.contains(w), "{w}");
        }
        let v = docs("voice").unwrap();
        for w in [
            "qwen3-align",
            "XDG_CONFIG_HOME",
            "audiocpp-align",
            "exported",
            "ESKER_CONFIG",
            "no $VAR or ~ expansion",
            "ESKER_CACHE",
            "XDG_CACHE_HOME",
            "~/.cache/esker/browser",
            "relative XDG_CONFIG_HOME",
        ] {
            assert!(v.contains(w), "{w}");
        }
    }

    fn skill_text() -> String {
        crate::skill().generate().expect("the skill generates").0
    }

    #[test]
    fn skill_covers_the_trial_gaps() {
        let skill = skill_text();
        for w in [
            "index.html",
            "tail_ms",
            "duration = ",
            "[[effect]]",
            "docs voice",
            "docs timing",
            "schema timing",
            "XDG_CONFIG_HOME",
            "run `esker voice`",
            "not visually confirmed",
            "A mark before new words fails",
        ] {
            assert!(skill.contains(w), "{w}");
        }
    }

    #[test]
    fn skill_starts_from_a_blank_project() {
        let skill = skill_text();
        assert!(skill.contains("esker init <dir> --blank"));
        assert!(!skill.contains("Delete the sample scene"));
    }

    #[test]
    fn skill_has_layout_guidance() {
        let skill = skill_text();
        for w in [
            "## Layout",
            "64px",
            "figcaption",
            "position: absolute",
            "data-overlap-ok",
        ] {
            assert!(skill.contains(w), "{w}");
        }
    }

    #[test]
    fn scene_doc_promises_cue_names_in_scene_code() {
        let t = docs("scene").unwrap();
        for w in ["scene.cues", "scene.at(", "\"x+0.3s\""] {
            assert!(t.contains(w), "{w}");
        }
        assert!(!t.contains("named cues are not supported"));
    }

    #[test]
    fn scene_and_kit_docs_say_how_animations_combine() {
        for topic in ["scene", "kit"] {
            let t = docs(topic).unwrap();
            for w in [
                "Several animations on one element",
                "latest start wins",
                "equal starts",
            ] {
                // The text is wrapped, and kit.d.ts has it in line comments.
                let t = t.replace("\n// ", " ").replace("\n  ", " ");
                assert!(t.contains(w), "{topic}: {w}");
            }
        }
    }

    #[test]
    fn timing_schema_rejects_unknown_keys() {
        let v: serde_json::Value = serde_json::from_str(&schema("timing").unwrap()).unwrap();
        assert_eq!(v["additionalProperties"], false);
    }

    #[test]
    fn layout_doc_and_skill_name_the_opt_out_and_threshold() {
        let t = docs("layout").unwrap();
        let skill = skill_text();
        for w in [
            "data-overlap-ok",
            "allow_bleed",
            "allowed",
            "--min-area",
            "100",
            "covered",
            "clipped-shape",
            "stroke-text",
            "overflowing-text",
            "small-text",
            "low-contrast",
            "overflow: visible",
        ] {
            assert!(t.contains(w), "doc {w}");
        }
        for w in [
            "esker layout",
            "data-overlap-ok",
            "allow_bleed",
            "--min-area",
            "covered",
            "clipped-shape",
            "stroke-text",
            "overflowing-text",
            "small-text",
            "low-contrast",
            "overflow",
        ] {
            assert!(skill.contains(w), "skill {w}");
        }
    }

    #[test]
    fn author_doc_names_every_export_without_comments_or_the_skill() {
        let t = docs("author").unwrap();
        let mut exports = 0;
        for line in SCENE_DTS.lines().chain(stage::KIT_DTS.lines()) {
            let Some(rest) = line.strip_prefix("export ") else {
                continue;
            };
            let (kind, rest) = rest.split_once(' ').unwrap();
            let name = rest.split(|c: char| !c.is_alphanumeric()).next().unwrap();
            assert!(
                t.contains(&format!("export {kind} {name}")),
                "{kind} {name}"
            );
            exports += 1;
        }
        assert!(exports > 15, "{exports}");
        assert!(
            !t.lines()
                .any(|l| l.trim_start().starts_with("//") || l.contains("/*"))
        );
        assert!(t.contains("# paper"));
        assert!(!t.contains("## Steps") && !t.contains("## Layout"));
    }

    #[test]
    fn author_doc_is_smaller_than_the_reads_it_replaces() {
        let author = docs("author").unwrap().len();
        let paper = style::style_md_reply(Path::new(""), DEFAULT_STYLE)
            .map(body)
            .unwrap();
        let replaced = docs("scene").unwrap().len() + docs("kit").unwrap().len() + paper.len();
        assert!(author < 10_000, "{author}");
        assert!(author < replaced, "{author} >= {replaced}");
    }

    #[test]
    fn author_notes_state_the_kits_default_durations() {
        let kit = include_str!("kit.ts");
        let list = AUTHOR_NOTES
            .split_once("Default durations in ms: ")
            .and_then(|(_, rest)| rest.split_once('.'))
            .unwrap()
            .0;
        for entry in list.split(',') {
            let (name, ms) = entry.trim().split_once(' ').unwrap();
            let (_, body) = kit
                .split_once(&format!("export function {name}("))
                .unwrap_or_else(|| panic!("no effect {name}"));
            let body = body.split("\n}").next().unwrap();
            assert!(
                body.contains(&format!("opts(scene, o, {ms})")),
                "{name} {ms}"
            );
        }
    }

    #[test]
    fn every_topic_resolves() {
        let belay_cli::ContractReply::Index(entries) = contract().docs_reply(None).unwrap() else {
            panic!("no topic lists the index");
        };
        assert_eq!(entries.len(), 15);
        assert_eq!(entries[0].name, "author");
        for e in entries {
            assert!(docs(&e.name).is_some(), "{}", e.name);
        }
        assert!(docs("nope").is_none());
    }

    #[test]
    fn readability_topic_holds_the_five_rules() {
        let doc = docs("readability").unwrap();
        for phrase in [
            "heading states the claim",
            "labels are short",
            "One accent marks",
            "Cut anything",
            "by position or length, not area or colour",
        ] {
            assert!(doc.contains(phrase), "{phrase}");
        }
    }

    #[test]
    fn style_doc_and_skill_template_point_to_readability() {
        assert!(STYLE_DOC.contains("esker docs readability"));
        assert!(include_str!("../skill/template.md").contains("esker docs readability"));
    }
}
