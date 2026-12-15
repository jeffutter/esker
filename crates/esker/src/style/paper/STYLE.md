# paper

mood: a notebook page. Warm off-white paper, graphite pencil lines, one pencil-blue accent,
handwritten headings. Follow `esker docs readability`.

good_for: concept walkthroughs, how-it-works diagrams, step-by-step flows, anything a teacher
would sketch on a whiteboard.

bad_for: dense data tables, dashboards, code walkthroughs, photographic or cinematic video.

identity: the page background is `--color-bg` and never changes between scenes. Text is
graphite (`--color-fg`). Headings use `--font-display` (handwritten, large); everything else
uses `--font-body`. Both fonts ship inside the style, so rendering needs no network.

## Tokens

The kit's `page()` and its classes apply these; start a scene there.

- Colour: `--color-bg`, `--color-fg`, `--color-muted` (captions, leader lines), `--color-accent`.
- Fills, pastel only: `--fill-yellow`, `--fill-pink`, `--fill-green`, `--fill-blue`, `--fill-lilac`.
  Each stands for one concept; see below.
- Line width: `--stroke` for every outline, arrow and leader line.
- Type: `--font-display`, `--font-body`, `--font-mono`; sizes `--size-title`, `--size-heading`,
  `--size-body`, `--size-label`.
- Sizes (normal / compact): title 120 / 80px, heading 72 / 48px, body 36 / 28px, label 32 / 24px.
- Set lines at least 1.2 x the font size apart: svg `<text>` `y` steps of 44 for body and 88 for
  heading (compact 34 and 58).
- Dense scene: `density = "compact"` in video.toml shrinks all four sizes; do not edit tokens.
- Space: `--space-1` to `--space-4`; keep content inside `--margin-safe` from every edge.

## Rules the tokens cannot say

- Colour means a concept. Pick the few concepts the video is about and give each one `--fill-*`
  (heat is pink, cold is blue). A concept keeps its colour in every scene.
- Everything else is unfilled: `fill: none` with a graphite outline (`stroke: var(--color-fg)`).
  A moving line or particle that is the concept may take the fill as its colour. Never a dark fill.
- One accent per scene: `--color-accent` marks the one thing the narration is about now.
- Draw the subject itself. Label parts with a short word and a leader line, not a paragraph.
- Lines are graphite and `--stroke` wide; `draw` them on, then animate the part that changes.
- At most five words on screen per part; the voice carries the rest.
- Take colours from the tokens only: no hex values in scenes.

## Sample scenes

Read them with `esker docs style paper --scenes`; each shows a mechanism, and heat is pink in all three:

- `before-after`: a bimetal switch, flat and then bent, cutting the power.
- `cutaway`: a kettle opened up, with the element heating, water rising and labels in the svg.
- `title`: a drawn kettle that starts to steam under a handwritten title.
