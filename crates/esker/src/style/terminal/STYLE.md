# terminal

mood: a dark editor window. Near-black background, light text, one amber accent, a single
monospace face. Follow `esker docs readability`.

good_for: code walkthroughs, diffs, command-line sessions, step-by-step changes to a file.

bad_for: photographic or cinematic video, data-heavy charts, hand-drawn concept sketches.

identity: the page background is `--color-bg` and never changes between scenes. Everything is set
in `--font-display` / `--font-body` / `--font-mono`, which are all JetBrains Mono and ship inside
the style, so rendering needs no network.

## Tokens

The kit's `page()` and its classes apply these; start a scene there.

- Colour: `--color-bg`, `--color-fg`, `--color-muted` (line numbers, comments), `--color-accent`.
  Muted passes 4.5:1 on bg and panel only; never put it on an added or removed line.
- Fills: `--fill-panel` (code panel), `--fill-added` (green), `--fill-removed` (red).
- Line width: `--stroke`. Type: the three fonts; sizes `--size-title`, `--size-heading`,
  `--size-body`, `--size-label`.
- Sizes (normal / compact): title 44 / 40px, heading 44 / 40px, body 32 / 28px, label 24 / 24px.
- Set code lines at least 1.2 x the font size apart: `line-height: 1.5` on a `--size-body` line.
- Dense scene: `density = "compact"` in video.toml shrinks the sizes; never below 24px.
- Space: `--space-1` to `--space-4`; keep content inside `--margin-safe` from every edge.

## Rules the tokens cannot say

- Code sits on a `--fill-panel` panel; one line per element, `white-space: pre`, at most about
  45 characters a line at body size.
- Added lines take `--fill-added`, removed lines `--fill-removed`; text stays `--color-fg`.
- Mark the current line with a bar 4 to 6px wide in `--color-accent` at the panel's left edge,
  and move it as the narration moves. One accent per scene.
- No ligatures: tokens.css turns them off on the host, but the `font` shorthand resets them, so
  set `font-variant-ligatures: none` after it on code.
- Put no footnote or caption under the code; the heading states the claim and the voice the rest.
- Highlighting is hand-marked: wrap a token in a `<span>` and colour it from the tokens, never hex.
- Take colours from the tokens only: no hex values in scenes.

## Sample scenes

Read them with `esker docs style terminal --scenes`; copy one into `scenes/<id>/` to start:

- `diff`: a removed line and an added line on their fills, the accent bar landing on the change.
- `walkthrough`: the accent bar steps down four lines of a function.
