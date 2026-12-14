# paper

mood: a notebook page. Warm off-white paper, graphite pencil lines, one pencil-blue accent,
handwritten headings.

good_for: concept walkthroughs, how-it-works diagrams, step-by-step flows, anything a teacher
would sketch on a whiteboard.

bad_for: dense data tables, dashboards, code walkthroughs, photographic or cinematic video.

identity: the page background is `--color-bg` and never changes between scenes. Text is
graphite (`--color-fg`). Headings use `--font-display` (handwritten, large); everything else
uses `--font-body`. Both fonts ship inside the style, so rendering needs no network.

## Tokens

- Colour: `--color-bg`, `--color-fg`, `--color-muted` (captions, leader lines), `--color-accent`.
- Fills, pastel only: `--fill-yellow`, `--fill-pink`, `--fill-green`, `--fill-blue`, `--fill-lilac`.
- Line width: `--stroke` for every outline, arrow and leader line.
- Type: `--font-display`, `--font-body`, `--font-mono`; sizes `--size-title`, `--size-heading`,
  `--size-body`, `--size-label`.
- Dense scene: `density = "compact"` in video.toml shrinks all four sizes; do not edit tokens.
- Space: `--space-1` to `--space-4`; keep content inside `--margin-safe` from every edge.

## Rules the tokens cannot say

- One accent per scene: `--color-accent` marks the one thing the narration is about.
- Shapes get a pastel fill and a graphite outline (`stroke: var(--color-fg)`). Never a dark fill.
- Label a shape with a short word and a leader line, not a paragraph inside the shape.
- Lines are graphite and `--stroke` wide; arrows are drawn with `draw`, boxes appear with `pop`.
- At most five words on screen per shape; the voice carries the rest.
- Take colours from the tokens only: no hex values in scenes.

## Sample scenes

Copy one into `scenes/` and edit it:

- `title`: a handwritten title with a subtitle.
- `labelled-diagram`: an SVG shape with leader-line labels.
- `two-box-flow`: two boxes joined by an arrow.
