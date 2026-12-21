# Esker

Use this skill to make or revise a narrated video with `esker`. A project directory becomes an MP4.
Scenes are HTML and TypeScript animated by time. Finish when `check`, `layout` and `verify` exit 0,
you have looked at stills of every scene, and `render` has written `<dir>/out/video.mp4`.

Fixed values:

- `<dir>` is the project directory, the one that holds `video.toml`.
- The canvas below is 1280×720.

## Steps

1. Run `esker doctor`. If `browser` is missing, run `esker doctor --install`. If it stays missing,
   report `layout`,
   `still`, `verify` and `render` as not run.
2. Run `esker init <dir> --blank`, outside any git repository unless the user names a place. It
   writes one empty scene, `main`, and the style `paper` in `styles/paper/`; `esker docs style terminal` (code), `esker docs style blueprint` (systems diagrams) `esker docs style ledger` (numbers) and `esker docs style poster` (talks) show the other built-ins.
3. Read `esker docs author`. It holds the scene and kit declarations and the style `paper`. Open
   another topic (`esker docs` lists them) or a schema (`esker schema`, such as
   `esker schema timing`) only when a step or an error needs it.
4. Plan each scene before writing code, following `esker docs readability`.
   - Write one sentence, "the viewer should understand ...", as a comment at the top of `scene.ts`.
   - Choose the visual that shows it:
     - the thing itself, or a cutaway of its parts;
     - movement, such as flowing (`flow()` along a path) or filling;
     - a before and after comparison;
     - amounts drawn to scale;
     - boxes and arrows (`box()` and `arrow()`), when the sentence is about connections.
5. Write the project.
   - `video.toml`: title, size, fps, `voice = "<name>"` and one `[[scene]]` with an `id` per scene.
     `<name>` is a table key in the voice config file. For `[voice.kokoro.speech]` it is `kokoro`.
   - Rename `scenes/main/` and `takes/main.words.json` to your first scene's id, and change the
     `id` in `video.toml` to match.
   - Add a directory under `scenes/` for each further scene and list it in `video.toml`. A scene
     with no take needs none: it loads with placeholder words until `esker voice` runs.
   - `scenes/<id>/index.html`: copy it unchanged from the first scene. `render` fails without it.
   - `scenes/<id>/narration.xml`: a `<speak>` element. `<mark name="x"/>` names a cue.
   - `scenes/<id>/scene.ts`: a default export with `mount(root, scene)`. Start from the kit's
     page and draw your own HTML, SVG and CSS into the element it returns, mostly inline SVG.
     Animate the part that changes. Draw the thing itself with your own SVG. For labelled boxes,
     arrows and things that move along a path, use the kit rather than your own geometry:
     `box(x, y, w, h, label)` and `arrow(from, to, { label })` return markup for the `<svg>` string,
     and `flow(scene, path)` keeps dots or arrowheads moving along a path or an arrow.

     ```ts
     import type { SceneModule } from "../../scene";
     import { arrow, box, flow, page } from "/__kit.js";

     const scene: SceneModule = {
       mount(_root, scene) {
         const content = page(scene, "How it heats"); // no heading: page(scene)
         content.innerHTML = `<svg viewBox="0 0 1152 460">
           <rect class="fill-pink" x="40" y="160" width="240" height="120"/>
           <text class="label" x="40" y="320">element</text>
           <path id="heat" d="M280 260 H800"/>
           ${arrow([280, 200], [800, 200], { label: "warms", id: "warms" })}
           ${box(800, 160, 240, 120, "water", { fill: "blue" })}
         </svg>`;
         flow(scene, content.querySelector("#heat"), { at: 500 });
         flow(scene, content.querySelector("#warms"), { at: 500 });
       },
     };

     export default scene;
     ```
   - `lib/<file>.ts`: code that scenes share. Import it with the full name, `"../lib/x.ts"`.
     A scene imports only from its own directory and `lib/`.
6. Animate by time alone. Start animations in `mount` with `scene.animate` or a kit effect, with `at`
   in milliseconds or a cue such as `"x+0.3s"`. Use `scene.random()` for randomness. Timers, the
   clock, autoplay and animation frame loops fail `check`.
7. Arrange each scene by the rules under Layout.
8. Style each scene with the classes of `page()` first: `title`, `heading`, `body`, `label`,
   `mono`, `muted`, `accent` and `fill-<name>`, one per `--fill-*` token. For anything else use
   tokens such as `var(--color-fg)`, `var(--fill-blue)`, `var(--font-display)` and `var(--stroke)`,
   never raw colors or fonts. Your own CSS overrides the classes.
   - Follow the style's meaning for each fill colour.
   - For a dense video, set `density = "compact"` in `video.toml`.
   - To change the look everywhere, edit `styles/<name>/tokens.css`.
9. Run `esker voice <dir>` to make the takes.
   - If it exits 2, read `esker docs voice`. If the user has no voice config, keep the placeholder
     takes and report that no real narration was made. Invent no voice or provider.
     The config path comes from `ESKER_CONFIG` or `XDG_CONFIG_HOME`, which must be exported.
   - A mark before new words fails until you run `esker voice`. With no voice, place marks before any word
     of a scene with no take; for a scene with a take file, only before words already in
     `takes/<id>.words.json`, and leave that file as it is.
   - Run it again after every narration change. `check` does not report an outdated take.
10. Run `esker check <dir>` after every edit. Fix each finding with its `use:` text. Exit 4 for a
    `<mark>` word missing from the take means run `esker voice` again.
    - A `speech level jumps` warning is a jump over 6 dB, which the mix cannot close. A new take of
      the same text does not remove it. Do what the warning names (change the narration near the
      boundary and run `esker voice`, or record again), then run `check` again. If the jump
      remains, report it.
11. Run `esker review <dir>`. It runs `check` and `layout` and writes `<dir>/out/sheet.png`, a
    tile of every scene at its start, every cue, midpoint and last frame, and with `[beats]` every
    bar downbeat (at most 32 per scene, evenly strided beyond that). Open the sheet.
    - Look at the frames at the reported times with one call,
      `esker still <scene>@<ms> <scene>@<ms> --dir <dir>`, then move or resize the elements.
    - Mark an intended overlap `data-overlap-ok` on the element. For a scene that is stacked or
      runs type off the canvas on purpose, set `allow_bleed = true` on its `[[scene]]` in
      video.toml instead: overlaps and off-canvas go in `allowed`, while small text and low
      contrast still fail. Do not put `data-overlap-ok` on a whole scene. An element that is still animating in can be
      reported early, so read the times.
    - Delete anything listed as `covered` that should not be in the scene.
    - For `stroke-text`, move the line or the label. For `overflowing-text`, widen the box,
      shorten the text or wrap it. For `small-text`, make the text at least 24px as drawn (after
      viewBox scaling) or shorten it.
      For `low-contrast`, change the text or background colour until the ratio is at least 4.5:1
      (3:1 for text of 24px or more, or 18.67px and bold).
    - `--min-area` (default 100 square pixels) sets the smallest overlap reported.
12. Read every tile of the sheet (`esker still --sheet --dir <dir>` writes it again). The pictures
    alone must show each scene's sentence. Where a tile is too small to judge, or a beat is still
    animating in at its cue, run `esker still <scene>@<time>... --dir <dir>` and open each PNG.
    `<time>` is a cue, `cue+0.3s`, `1.5s` or milliseconds. A tile's caption is such an argument.
13. From inside the project, run the three gates again. Each must exit 0.

    ```sh
    esker check .
    esker layout .
    esker verify .
    ```

14. Run `esker render <dir>`. If a frame looks stale, add `--no-cache`.
    - Raise a scene's `tail_ms` (default 700) when the scene is dense or an animation outlasts speech.
    - A scene with no narration (a title card, a silent demo) sets `duration = "2s"` in video.toml
      and has no narration.xml (or one with no words). `esker voice` and `esker captions` skip
      it. On a narrated scene `duration` is the length it lasts instead of take plus `tail_ms`;
      it fails when the take plus `tail_ms` does not fit, and never cuts speech. `duration`
      excludes the transition into the next scene.
    - For cuts on the beat, declare the tempo (`[beats]` with `bpm`, optional `beats_per_bar` and
      `offset_ms`) and give scenes `duration = "4 bars"` or `"2 beats"`. Run `esker docs timing`
      for how the grid is rounded. To land an animation or effect on a beat, write `beat:3` or
      `bar:2+0.1s` (counted from 1 from the scene's start) wherever a cue is accepted.
    - Music and sound effects are optional. A video with narration alone is complete. If the
      project suits them (a long talk, or a demo with a bed or a cue sound), esker can play a
      music bed under the whole video and place effects: add `[[music]]` (a `file` and an optional
      `gain_db`) and `[[effect]]` (a `file` and `at = "scene:cue+offset"`) entries to video.toml,
      with the audio files in the project. The bed loops for the video's length and ducks under
      narration. A bed can start at `at`, play a part of its file (`from_ms`, `to_ms`) and set its
      fades, so a song can change between sections. `esker preview` plays it with each scene (it needs ffmpeg, and
      does not draw transitions); `esker render` mixes the video. Read
      `esker docs timing` for the fields. Use only audio the user supplied or has the rights to.
    - With real takes, `esker captions <dir>` writes subtitles.
15. When the user has review comments, run `esker comments --dir <dir>`. For each one:
    1. Run `esker still <scene>@<ms>` at the comment's scene and time.
    2. Fix the project, run `esker check`, and look at the still again.
    3. Run `esker comments resolve <id> --note "what you changed"`. If you could not view a still,
       say in the note that the change was not visually confirmed.

## Music-led video

For a video that follows a song and has no narration, take this path instead of the narrated one
(the steps above still apply, except these):

1. Declare the tempo in `video.toml`: `[beats]` with `bpm`, and optionally `beats_per_bar` and
   `offset_ms`. The tempo is declared, never detected. `esker docs timing` has the rules.
2. Give every scene `duration = "4 bars"` (or `"2 beats"`) and no `narration.xml`. Skip step 9:
   there is nothing to voice, so `esker voice` and `esker captions` have nothing to do.
3. Put each animation or kit effect on the grid: `at: "beat:3"` or `"bar:2+0.1s"`, counted from 1
   from the scene's start, wherever a cue is accepted.
4. Place the songs with `[[music]]`: `at` (where it starts), `from_ms` and `to_ms` (the part of the
   file), `fade_in_ms` and `fade_out_ms`. For one song after another, give the first a `to_ms` and
   the second an `at`. Music ducks only under narration, so a music-only video is not ducked.
5. A scene with no `transition` is a hard cut. `"cut"` is not a value. Use `transition =
   "flash"`, `"whip"` or `"zoom"` for emphasis.
6. Set `allow_bleed = true` on a scene that runs type off the canvas or stacks layers on purpose.
7. Film grain and other post effects have no built-in stage. Draw them in the scene with an SVG
   or CSS filter. `esker docs author` shows film grain over a whole page.

## Layout

- Keep text and media 64px inside every edge. `page()` gives that margin and puts the heading in
  normal flow.
- Put a drawing's label in its `svg` as `<text>`, after the shapes, next to the part it names.
- Put text beside media in one flex or grid container, in normal flow.
- Keep a caption in that flow, such as a `figure` with a `figcaption`.
- Reserve `position: absolute` for deliberate layers, marked `data-overlap-ok`.
- Size media with `width`, `max-width` and `object-fit`.
- Give text a `max-width` and no fixed height.
- Leave `overflow` unset on an `svg`. Setting `hidden` cuts strokes and `layout` reports
  `clipped-shape`.
- Animate `transform` and `opacity`, so neighbors do not move.

## Command reference

{{reference}}

## Long text

{{input}}
