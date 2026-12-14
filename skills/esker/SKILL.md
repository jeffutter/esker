---
name: esker
description: Make a narrated video from a project of scenes (video.toml, narration.xml, scene.ts) with the `esker` CLI. Use when asked to author, check, preview or render a narrated video.
esker_version: 0.1.0
hash: 889558ad95db6ecfa61f809edb6fe487897114cf7b8406173f85ae11c66456a1
---

# Esker

`esker` turns a project directory into an MP4. Scenes are HTML and TypeScript animated by time.
Any frame can be rendered in any order. The CLI documents itself; read its output instead of
guessing, because the rules change with the binary.

## Setup

- The binary is `esker` (build it with `cargo build -p esker` in the repo, or use the path
  you were given). In the repo run it inside `nix develop`, which provides ffmpeg, a browser and tsc.
- `esker doctor` lists what is missing. Exit 6 means a program or service is missing or unreachable, not your files.
- Work in a scratch directory. Never commit generated projects or `examples/`.

## Read first, before writing a scene

1. `esker docs` lists topics: `scene`, `rules`, `kit`, `types`, `preview`, `timing`, `voice`, `layout`, `style`.
2. `esker docs scene` is the scene contract. `esker docs rules` lists every code `check`
   can report and what to use instead. `esker docs kit` lists the effects (build, rise and others).
3. `esker schema video` is the shape of `video.toml`, `esker schema timing` of `timing.toml`.
   `esker schema` lists the others. `esker docs timing` explains `[audio]` and transitions;
   `esker docs voice` explains the voice config.

## Design the picture first

Per scene, before any code:

1. Write one sentence, "the viewer should understand ...", as a comment at the top of `scene.ts`.
2. Choose the visual that shows that sentence:
   - the thing itself, drawn so it is recognisable;
   - its parts, as a cutaway or close-up;
   - movement: what flows, turns, heats or fills;
   - before and after, side by side or one changing into the other;
   - amount or size, to scale.
   Boxes and arrows are for when the connections are the point.
3. Draw it as custom inline SVG (the normal choice) and animate the part that changes.
4. Check each `still`: does the picture carry the sentence without the narration?

## Loop

The whole path, from a new project to a video:

```sh
esker init my-video
esker check my-video
esker layout my-video
esker verify my-video
esker render my-video
```

The steps:

1. `esker init <dir>` writes a three-scene sample that passes `check` and renders. Edit it.
   - `video.toml`: title, size, fps, `voice = "<name>"` and one `[[scene]] id = "..."` per scene.
     `<name>` is the table key in your voice config (`[voice.kokoro.speech]` is named `kokoro`),
     not a label you choose; `docs voice` shows an example.
   - The sample scenes are `intro`, `kit` and `outro`. To replace them, add your scene directories
     (copy one of theirs), list them in `video.toml`, then delete the sample directories and their
     `takes/` files; or start from `init` and rewrite the three in place, renaming the id in
     `video.toml`, the directory and the take files together.
   - `scenes/<id>/narration.xml`: a `<speak>` element; `<mark name="x"/>` names a cue
     (usable in `still --at`, the preview and scene code: `scene.animate(el, kf, { at: "x+0.3s" })`,
     or `rise(scene, el, { at: "x+0.3s" })` for a kit effect).
   - `scenes/<id>/scene.ts`: `export default { mount(root, scene) { ... } }`. Draw with your own inline
     SVG. Two optional building blocks help when they fit:
     - `shape(scene, name, params)` inserts a preset (labelled-box, arrow, node, cells, cog, lock-key,
       card, cable). `esker docs shapes` lists each one's params and defaults, and `check` flags an
       unknown shape or param with the nearest valid names (EX-SHAPE). Your own reusable shapes live in
       `shapes/<name>.svg` (same format; a file named like a preset replaces it).
     - `connect(scene, fromEl, toEl, { side, label })` draws an arrow between two SVG elements, with
       its tip on the border of `toEl` whatever the stroke width (`check` flags an unknown literal
       `side`, EX-CONNECT).
   - `lib/<file>.ts`: code shared by scenes, imported as `import { x } from "../lib/x.ts"` (full file name). A scene can import only its own directory and `lib/`; any other relative import fails `check` with EX-IMPORT. `lib` is not a valid scene id.
   - `scenes/<id>/index.html`: a new scene needs this file, copied from any scene `init` wrote
     (they are identical). Render fails without it.
2. `esker check <dir>` after every edit. Exit 0 clean, 1 findings (each line has file:line:col,
   a code and `use:` the replacement), 4 the project cannot load, e.g. a `<mark>` word missing from
   `takes/<id>.words.json`. Add `--json` for machine output (a pipe or an agent session gets JSON by default, and `--text` forces text). A leftover take with no scene is a warning on stderr.
   - After changing narration text, run `esker voice`, then `check` again. `check` does not report a
     take that is out of date.
   - A new or moved mark passes without new narration only if the word after it is already in the
     take at that place. A mark before new words fails (exit 4) until you run `esker voice`.
   - With no voice configured (`esker voice` exits 2) the take cannot be regenerated: put marks only
     before words already in the take, do not add or reword narration that needs a mark, and never
     hand-edit `words.json`.
3. `esker layout <dir>` after `check` and before `render`. It needs a browser. It draws each scene at
   its start, every narration mark, its midpoint and its end, and lists text over text, text over
   an image, canvas, video or svg shape, elements outside the canvas text clipped by overflow and svg shapes cut by a clipping svg
   (`docs layout`). Exit 0 clean, 1 findings: each line has the scene, the times, the selectors,
   their boxes and the area in square pixels. Look at a `still` at that time, then fix real
   overlaps. Silence an intended one (a label on a picture, stacked layers) by putting
   `data-overlap-ok` on the element; raise `--min-area` (default 100 square pixels) to ignore
   slivers. Text hidden behind an opaque element is listed separately under `covered` (a `covered`
   prefix in text output) and does not set the exit code; it is still in the page, so remove it if
   it is not meant to be there. Elements animating in can show up at time 0 or mid-animation; judge by the times.
4. `esker still <scene> --at <time> --dir <dir>` writes a PNG to `<dir>/out/<scene>-<ms>ms.png` (`--dir` defaults to `.`, so from inside the project omit it); open it and look at it. `--at`
   is a cue, `cue+0.3s`, `1.5s` or milliseconds; a cue plus an offset resolves to a time in the
   scene (the command prints it), which can land past the cue or near the scene's end. Check the first, middle and last moment of a scene.
5. `esker voice <dir>` makes `takes/<id>.wav` and `.words.json` through the voice named in
   `video.toml`. `--dry-run` only reports missing or stale takes.
   - The config is found through `ESKER_CONFIG`, `XDG_CONFIG_HOME` (absolute only) or
     `~/.config/esker/config.toml`; the variables must be exported, not just set in the shell
     (`docs voice` has a sandbox example). `base_url` is literal, no `$VAR`.
   - `esker doctor --install` keeps the browser in `$ESKER_CACHE`, `$XDG_CACHE_HOME/esker`
     or `~/.cache/esker` (a browser installed under `~/Library/Caches` is downloaded again);
     `ESKER_BROWSER` names one to use instead.
   - With no voice configured it exits 2 (usage) with "video.toml names no voice". Set up the config with `esker docs voice`. `init` ships placeholder
     takes, so you can still render. Do not invent a voice or provider; say that no real narration
     was produced.
6. `esker verify <dir>` renders sampled frames two ways and fails if they differ. It takes the
   project directory; there is no timing file to write. Narration plays where its scene starts,
   and `tail_ms` (default 700, set per scene in `video.toml`) is the pacing between scenes: the
   quiet after speech before the next scene or transition starts. Leave a longer pause after a
   dense scene, and raise it when an animation outlasts the speech. Transition time is added on
   top (`docs timing`). Music and effect sounds are `[[music]]` and `[[effect]]` entries in
   `video.toml`.
7. `esker render <dir>` writes `<dir>/out/video.mp4` (`--out` chooses the path and creates missing
   directories). Finished frames are cached for 14 days. A re-render pays only for changed scenes. If
   a frame looks stale, `--no-cache` renders fresh (`docs timing` lists what the cache keys on). With
   placeholder takes it warns that scenes have no narration. `esker captions <dir>`
   writes an SRT, but only once real takes (wav files) exist, so it fails with placeholder takes.

## Style

- `video.toml` names the look: `style = "paper"`; `init` writes it and copies it to `styles/paper/`.
- Read `esker docs style <name>` for the chosen style only. It is short; do not read others.
- Write `var(--color-fg)`, `var(--fill-blue)`, `var(--font-display)`, `var(--stroke)` in HTML and SVG,
  never raw colours or fonts. `check` reports a raw colour in SVG as EX-SVG-COLOR.
- `init` writes the style's sample scenes to `styles/paper/scenes/<id>/scene.ts`. Read one for how
  a drawing explains something, then draw your own subject. To run a sample, copy its `scene.ts`
  into `scenes/<id>/`.
- Styles are listed by a wrong name: `style = "x"` fails with the available names.
- What a colour means is the style's rule; read its STYLE.md before filling a shape.
- Dense technical scenes: set `density = "compact"` in `video.toml` for smaller title, heading,
  body and label type. It applies to the whole video. Do not edit the sizes by hand.
- To change the look, edit `styles/<name>/tokens.css`, not each scene.

## Review comments

- A reviewer's notes live in `comments.json` (`esker docs comments`). Run `esker comments` to
  list the open and reopened ones; addressed comments are hidden unless you pass `--all`.
- Work each open comment in a loop:
  1. `esker still <scene> --at <time_ms> --dir .` to see the moment the reviewer meant.
  2. Change the project, run `esker check`, then `still` again to confirm the fix.
  3. `esker comments resolve <id> --note "what you changed"`. A reviewer may `reopen` it.
- `still` needs a browser and exits 6 without one. Try `esker doctor --install` first. When no still
  is possible or the PNG cannot be viewed, make the change and run `esker check`. Then resolve with a
  `--note` that says what you changed and that the change was not visually confirmed.
- Comments never affect `render` or `verify`, and `resolve` keeps them (`--all` lists them).

## Layout

Numbers are for a 1280x720 canvas. `esker layout <dir>` reports text overlap, clipping and off-canvas
elements at sampled times; `esker docs layout` lists the findings (inside one svg only a shape painted after the text counts, not a box the label sits on), the `covered` list (text fully hidden behind an opaque element) and the `data-overlap-ok` attribute.

- Keep text and media at least 64px inside every edge: padding on the scene's root frame.
- A label that belongs to a drawing is a `<text>` in that drawing's svg, written after the shapes,
  next to the part it names. The rules below are for headings, paragraphs and captions beside media.
- Text beside media goes in one flex or grid container (`display: grid; grid-template-columns: 1fr 1fr; gap: 48px`),
  children in normal flow. Never use `position: absolute` or hand-set top/left for text next to an image,
  video, canvas or svg. Absolute is only for deliberate stacked layers; mark those `data-overlap-ok`.
- Captions and labels share the media's flow (a `figure` with `figcaption`, or a flex column) so they
  reserve space. Never float them over the media's box.
- Size media with width, max-width and `object-fit`, not fixed pixel offsets. Give text a `max-width` and
  let it wrap; a fixed height clips it.
- svg draws outside its box by default (esker sets `overflow: visible`), so a stroke at an svg edge is
  not clipped. Do not set `overflow: hidden` on an svg unless you want the cut; `layout` reports it as `clipped-shape`.
- Animate with transform and opacity (`rise`, `fade`, `build`) so animation does not reflow neighbours.
- Run `esker layout`, then `still` at several times (Loop step 4), before `render`.

Worked example (the init sample's `kit` scene):

```html
<div class="frame" style="position: absolute; inset: 0; padding: 64px; box-sizing: border-box;
     display: grid; grid-template-columns: 1fr 1fr; gap: 48px; align-items: center">
  <div><h2>The effect kit</h2><p style="max-width: 480px">Text and media share one grid.</p></div>
  <figure style="margin: 0"><svg width="360" height="220">...</svg>
    <figcaption>Caption reserves its own space</figcaption></figure>
</div>
```

## Command reference

Global flags, accepted by every command:

- `--db <DB>`: Database file (`ESKER_DB`)
- `--json`: Print JSON (`ESKER_FORMAT=json`)
- `--text`: Print text (`ESKER_FORMAT=text`)

### `esker init <DIR>`

Write a minimal sample project into a directory, refusing to overwrite any file

- `<DIR>`: The directory to create (required)

### `esker doctor [OPTIONS]`

Report whether ffmpeg, a browser that launches and a TypeScript checker are available

- `--install`: Download the pinned browser into the user cache if none is available

### `esker render <TIMING> [OPTIONS]`

Render a project to an MP4 (or a PNG sequence with --frames)

- `<TIMING>`: The project directory or its video.toml (durations, narration and transitions come from the takes), or a hand-written timing TOML file (required)
- `--out <OUT>`: MP4 to write; missing directories are created (default: out/video.mp4 in the project, or the timing file with an .mp4 extension)
- `--frames <FRAMES>`: Write numbered PNGs into this directory instead of an MP4
- `--workers <WORKERS>`: Browser processes rendering in parallel (default 6)
- `--shuffle-seed <SHUFFLE_SEED>`: Permute the order chunks are handed to workers (the output must not change)
- `--captions <CAPTIONS>`: Burn this SRT file into the MP4 (not with --frames)
- `--profile`: Print per-phase, per-scene timing after the render (the `profile` field with --json) (or set ESKER_PROFILE=1). Frames are unchanged
- `--no-cache`: Do not read or write the frame cache; render every frame fresh. By default finished frames are cached under the esker cache directory and reused when the scene, its takes, the style, the kit, size, fps and browser are unchanged. Only `render` uses the cache; `verify`, `still` and `preview` never do

### `esker preview [DIR] [OPTIONS]`

Serve a project on 127.0.0.1 and play its scenes in your browser; reloads when files change

- `<DIR>`: The project directory (holds video.toml) (default .)
- `--port <PORT>`: Port to listen on (0 picks a free one) (default 0)
- `--open`: Open the page in the default browser

### `esker captions [DIR] [OPTIONS]`

Write captions (SRT or WebVTT) from the narration text and word times

- `<DIR>`: The project directory (holds video.toml and takes/) (default .)
- `--format <FORMAT>` (values: srt, vtt; default srt)
- `--out <OUT>`: File to write (default: out/captions.srt or .vtt in the project)

### `esker verify <TIMING> [OPTIONS]`

Render sampled frames in two different ways and fail if any differ

- `<TIMING>`: The project directory or its video.toml, or a hand-written timing TOML file (required)
- `--all`: Compare every frame instead of a sample

### `esker still <SCENE> [OPTIONS]`

Write one frame of a scene as a PNG

- `<SCENE>`: Scene id from video.toml (required)
- `--at <AT>`: Scene-local time: a cue (`intro-done`), `cue+0.3s`, `1.5s`, `500ms` or plain milliseconds. Cue names come from `<mark>` in narration.xml (required)
- `--dir <DIR>`: The project directory (holds video.toml) (default .)
- `--out <OUT>`: File to write (default: `out/<scene>-<ms>ms.png` under --dir)

### `esker check [DIR]`

Validate scene code against the authoring deny list; exit 1 on findings

- `<DIR>`: The project directory (holds video.toml) (default .)

### `esker layout [DIR] [OPTIONS]`

Measure each scene's boxes at sampled times; report overlaps, clipped text and off-canvas elements; exit 1 on findings

- `<DIR>`: The project directory (holds video.toml) (default .)
- `--scene <SCENE>`: Only this scene
- `--min-area <MIN_AREA>`: Ignore overlaps and clipping smaller than this many square pixels (default 100)

### `esker voice [DIR] [OPTIONS]`

Generate `takes/<id>.wav` and .words.json for missing or stale scenes

- `<DIR>`: The project directory (holds video.toml) (default .)
- `--scene <SCENE>`: Only this scene
- `--dry-run`: Report missing and stale takes without calling a provider; exit 1 if any

### `esker comments [OPTIONS] [COMMAND]`

List review comments (open and reopened; --all for every one), or add, resolve or reopen one

- `--dir <DIR>`: The project directory (holds video.toml and comments.json) (default .)
- `--all`: Include addressed comments

### `esker comments add <SCENE> <TEXT> [OPTIONS]`

Add an open comment on a scene at a scene-local time

- `<SCENE>`: Scene id from video.toml (required)
- `--at <MS>`: Scene-local time in milliseconds (required)
- `<TEXT>`: What to change (required)
- `--dir <DIR>`: The project directory (holds video.toml and comments.json) (default .)

### `esker comments resolve <ID> [OPTIONS]`

Mark a comment addressed, with a note saying what was done

- `<ID>`: The comment id, as `comments` lists it (required)
- `--note <NOTE>`: What was done about it
- `--dir <DIR>`: The project directory (holds video.toml and comments.json) (default .)

### `esker comments reopen <ID> [OPTIONS]`

Mark a comment reopened, so the default listing shows it again

- `<ID>`: The comment id, as `comments` lists it (required)
- `--dir <DIR>`: The project directory (holds video.toml and comments.json) (default .)

### `esker schema [NAME]`

Print a JSON schema (or TypeScript declarations) for a file or output format

- `<NAME>`: video, take, init, check, layout, voice, doctor, render, verify, still, comments, scene or kit. Omit to list them

### `esker docs [TOPIC] [NAME]`

Print authoring documentation. Omit the topic to list the topics

- `<TOPIC>`: scene, rules, kit, types, preview, timing, voice, layout, style or comments
- `<NAME>`: With `style`: print only that style's STYLE.md (project styles, then built-in)

Exit codes:

| Code | Name | Meaning | What to do |
| --- | --- | --- | --- |
| 0 |  | Success | Read the result on standard output. |
| 1 | `failure` | Unexpected error, or a check that found problems | A check, layout, verify or voice --dry-run found problems: read the findings and fix the project. With an error line instead, report it. |
| 2 | `usage` | Malformed command line or request | Fix the command. Run it with --help. |
| 3 | `not_found` | Missing target or no running server | Check the id, or start the server. |
| 4 | `invalid`, `refused` | Content rejected, or a rule forbids the action | A project or timing file cannot load, or init refused to overwrite a file: read the message, fix the file or pick another directory. |
| 5 | `conflict` | Another writer got there first | Read the current state, merge, then retry. Do not drop the check that failed. |
| 6 | `unavailable` | A program the tool needs is missing or cannot run | A program or service is missing or unreachable, not your files: run `esker doctor`. |
| 7 |  | Timed out, and a result is printed | Run the command again to keep waiting. |
| 8 | `storage`, `busy` | Database, schema or file system error | Retry once if the code is busy. Otherwise report it. |

## Long text

Pass long or Markdown text through standard input with a quoted heredoc, so the shell changes nothing:

    esker <command> --<field>-file - <<'EOF'
    Text with `backticks`, $(parentheses) and "quotes" arrives as written.
    EOF

Only one argument per call can read standard input. For several long fields, write each to a file and pass its `--<field>-file` flag.

## Rules that matter

- A frame must be a pure function of time. No timers, `Date.now`, `Math.random` (use
  `scene.random()`), autoplay, or requestAnimationFrame loops. `check` rejects them.
- Start animations in `mount` with `scene.animate` or the kit, with `at` in milliseconds or a cue name.
- Done means `check` exits 0, `layout` exits 0 (or each remaining finding is marked `data-overlap-ok` on purpose), `verify` exits 0, and you looked at stills of every scene. Without a browser `layout`, `verify`, `still` and `render` cannot run: report which did not run instead of claiming done.
