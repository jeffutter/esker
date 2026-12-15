# ledger

mood: a printed financial table. White page, near-black ink, serif headings, grey bars with one
burnt-orange bar for the subject. Follow `esker docs readability`.

good_for: numbers, rankings, before and after comparisons, benchmarks, anything shown as bars with
labelled values.

bad_for: code listings, systems diagrams, photographic or cinematic video, hand-drawn sketches.

identity: the page background is `--color-bg`, plain white, in every scene. Headings are
`--font-display` (Source Serif 4 Bold); everything else is `--font-body` (Inter). The fonts ship
inside the style, so rendering needs no network.

## Tokens

The kit's `page()` and its classes apply these; start a scene there.

- Colour: `--color-bg`, `--color-fg` (text), `--color-muted` (secondary labels), `--color-accent`
  (the subject). Fg, accent and muted all pass 4.5:1 on `--color-bg`.
- Fill: `--fill-bar` for every bar that is not the subject. It is decoration: never put text in it.
- Line width: `--stroke`. Type: the three fonts; sizes `--size-title`, `--size-heading`,
  `--size-body`, `--size-label`.
- Sizes (normal / compact): title 56 / 48px, heading 56 / 48px, body 32 / 28px, label 24 / 24px.
- Dense scene: `density = "compact"` in video.toml shrinks the sizes; never below 24px.
- Space: `--space-1` to `--space-4`; keep content inside `--margin-safe` from every edge.

## Rules the tokens cannot say

- Draw comparisons as horizontal bars, one row each: the name on the left at `--size-body`, the
  bar, and its value at the end of the bar, set in `--color-fg`.
- The bar the narration is about is `--color-accent`; every other bar is `--fill-bar`. One accent
  bar per scene, and its value text may also use `--color-accent`.
- Scale bar lengths from zero, on one shared scale, so lengths compare honestly.
- Put every value outside the bar, never inside it; the grey fill is too light for text.
- Order bars by value unless the order itself is the point.
- Take colours from the tokens only: no hex values in scenes.

## Sample scenes

Read them with `esker docs style ledger --scenes`; copy one into `scenes/<id>/` to start:

- `bars`: four horizontal bars with labelled values, the subject in the accent, growing in.
- `ranking`: a before and after pair of bars per row, the subject row in the accent.
