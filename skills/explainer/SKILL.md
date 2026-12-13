---
name: explainer
description: Make a narrated explainer video from a project of scenes (video.toml, narration.xml, scene.ts) with the `explainer` CLI. Use when asked to author, check, preview or render an explainer video.
---

# Explainer

`explainer` turns a project directory into an MP4. Scenes are HTML and TypeScript animated by time.
Any frame can be rendered in any order. The CLI documents itself; read its output instead of
guessing, because the rules change with the binary.

## Setup

- The binary is `explainer` (build it with `cargo build -p explainer` in the repo, or use the path
  you were given). In the repo run it inside `nix develop`, which provides ffmpeg, a browser and tsc.
- `explainer doctor` lists what is missing. Exit 6 means a program or service is missing or unreachable, not your files.
- Work in a scratch directory. Never commit generated projects or `examples/`.

## Read first, before writing a scene

1. `explainer docs` lists topics: `scene`, `rules`, `kit`, `types`, `preview`, `timing`, `voice`, `layout`.
2. `explainer docs scene` is the scene contract. `explainer docs rules` lists every code `check`
   can report and what to use instead. `explainer docs kit` lists the effects (build, rise and others).
3. `explainer schema video` is the shape of `video.toml`, `explainer schema timing` of `timing.toml`.
   `explainer schema` lists the others. `explainer docs timing` explains `[audio]` and transitions;
   `explainer docs voice` explains the voice config.

## Loop

1. `explainer init <dir>` writes a three-scene sample that passes `check` and renders. Edit it.
   - `video.toml`: title, size, fps, and one `[[scene]] id = "..."` per scene.
   - `scenes/<id>/narration.xml`: a `<speak>` element; `<mark name="x"/>` names a cue
     (usable in `still --at`, the preview and scene code: `scene.animate(el, kf, { at: "x+0.3s" })`,
     or `scene.at("x")` for a kit effect's number).
   - `scenes/<id>/scene.ts`: `export default { mount(root, scene) { ... } }`.
   - `scenes/<id>/index.html`: a new scene needs this file, copied from any scene `init` wrote
     (they are identical). Render fails without it.
2. `explainer check <dir>` after every edit. Exit 0 clean, 1 findings (each line has file:line:col,
   a code and `use:` the replacement), 4 the project cannot load, e.g. a `<mark>` word missing from
   `takes/<id>.words.json`: run `explainer voice` after changing any narration text or mark, then
   `check` again. Add `--json` for machine output (a pipe or an agent session gets JSON by default; `--text` forces text). A leftover take with no scene is a warning on stderr.
3. `explainer layout <dir>` after `check` and before `render`. It needs a browser. It draws each scene at
   its start, every narration mark, its midpoint and its end, and lists text over text, text over
   an image, canvas, video or svg shape, elements outside the canvas and text clipped by overflow
   (`docs layout`). Exit 0 clean, 1 findings: each line has the scene, the times, the selectors,
   their boxes and the area in square pixels. Look at a `still` at that time, then fix real
   overlaps. Silence an intended one (a label on a picture, stacked layers) by putting
   `data-overlap-ok` on the element; raise `--min-area` (default 100 square pixels) to ignore
   slivers. Elements animating in can show up at time 0 or mid-animation; judge by the times.
4. `explainer still <scene> --at <time> --dir <dir>` writes a PNG to `<dir>/out/<scene>-<ms>ms.png` (`--dir` defaults to `.`, so from inside the project omit it); open it and look at it. `--at`
   is a cue, `cue+0.3s`, `1.5s` or milliseconds. Check the first, middle and last moment of a scene.
5. `explainer voice <dir>` makes `takes/<id>.wav` and `.words.json` through the voice named in
   `video.toml`. `--dry-run` only reports missing or stale takes.
   - The config is found through `EXPLAINER_CONFIG`, `XDG_CONFIG_HOME` (absolute only) or
     `~/.config/explainer/config.toml`; the variables must be exported, not just set in the shell
     (`docs voice` has a sandbox example). `base_url` is literal, no `$VAR`.
   - `explainer doctor --install` keeps the browser in `$EXPLAINER_CACHE`, `$XDG_CACHE_HOME/explainer`
     or `~/.cache/explainer` (a browser installed under `~/Library/Caches` is downloaded again);
     `EXPLAINER_BROWSER` names one to use instead.
   - With no voice configured it exits 2 (usage) with "video.toml names no voice". Set up the config with `explainer docs voice`. `init` ships placeholder
     takes, so you can still render. Do not invent a voice or provider; say that no real narration
     was produced.
6. `explainer verify <dir>` renders sampled frames two ways and fails if they differ. It takes the
   project directory; there is no timing file to write. Each scene lasts its take plus `tail_ms`
   (default 500; set it per scene in `video.toml` when an animation outlasts the speech), narration
   plays where its scene starts, and transitions are accounted for (`docs timing`). Music and effect
   sounds are `[[music]]` and `[[effect]]` entries in `video.toml`.
7. `explainer render <dir>` writes `<dir>/out/video.mp4` (`--out` chooses the path and creates missing
   directories). With placeholder takes it warns that scenes have no narration. `explainer captions <dir>`
   writes an SRT, but only once real takes (wav files) exist, so it fails with placeholder takes.

## Layout

Numbers are for a 1280x720 canvas. `explainer layout <dir>` reports text overlap, clipping and off-canvas
elements at sampled times; `explainer docs layout` lists the findings and the `data-overlap-ok` attribute.

- Keep text and media at least 64px inside every edge: padding on the scene's root frame.
- Text beside media goes in one flex or grid container (`display: grid; grid-template-columns: 1fr 1fr; gap: 48px`),
  children in normal flow. Never use `position: absolute` or hand-set top/left for text next to an image,
  video, canvas or svg. Absolute is only for deliberate stacked layers; mark those `data-overlap-ok`.
- Captions and labels share the media's flow (a `figure` with `figcaption`, or a flex column) so they
  reserve space. Never float them over the media's box.
- Size media with width, max-width and `object-fit`, not fixed pixel offsets. Give text a `max-width` and
  let it wrap; a fixed height clips it.
- Animate with transform and opacity (`rise`, `fade`, `build`) so animation does not reflow neighbours.
- Run `explainer layout`, then `still` at several times (Loop step 4), before `render`.

Worked example (the init sample's `kit` scene):

```html
<div class="frame" style="position: absolute; inset: 0; padding: 64px; box-sizing: border-box;
     display: grid; grid-template-columns: 1fr 1fr; gap: 48px; align-items: center">
  <div><h2>The effect kit</h2><p style="max-width: 480px">Text and media share one grid.</p></div>
  <figure style="margin: 0"><svg width="360" height="160">...</svg>
    <figcaption>Caption reserves its own space</figcaption></figure>
</div>
```

## Exit codes

Every failure prints one error line on stderr: `error: <message>` as text, or
`{"error":{"code","message"}}` with `--json`. Warnings print as `warning: <message>` on stderr.

| Exit | Code | Meaning |
|---|---|---|
| 0 | | success |
| 1 | `failure` | a check found problems (check, layout, verify, voice --dry-run, doctor with ffmpeg or the browser missing), or something failed while rendering (a crashed browser, a failed encode) |
| 2 | `usage` | a bad flag or argument, an unknown cue or bad `--at`, no voice config or an unset API key variable |
| 3 | `not_found` | an unknown scene id |
| 4 | `invalid` | a project or timing file that cannot load, a scene that fails, a target that is not a directory (`init`) |
| 4 | `refused` | a sample file that already exists, or a symlink in the way (`init`) |
| 6 | `unavailable` | ffmpeg, the browser, the type checker or the voice provider is missing, cannot run or cannot be reached (see `explainer doctor`) |
| 8 | `storage` | an output cannot be written |

## Rules that matter

- A frame must be a pure function of time. No timers, `Date.now`, `Math.random` (use
  `scene.random()`), autoplay, or requestAnimationFrame loops. `check` rejects them.
- Start animations in `mount` with `scene.animate` or the kit, with `at` in milliseconds or a cue name.
- Done means `check` exits 0, `layout` exits 0 (or each remaining finding is marked `data-overlap-ok` on purpose), `verify` exits 0, and you looked at stills of every scene.
