# poster

mood: a printed event poster. A hot red-orange page, near-black ink, huge condensed uppercase
lines, one cream accent. Loud and short. Follow `esker docs readability`.

good_for: talk openings and closings, announcements, one-line claims, big numbers, section
breaks, a few short points.

bad_for: code listings, dense tables, systems diagrams, long sentences, small print.

identity: the page background is `--color-bg`, the red-orange, in every scene. Display lines are
`--font-display` (Anton), always uppercase; everything else is `--font-body` (Archivo). The fonts
ship inside the style, so rendering needs no network.

## Tokens

The kit's `page()` and its classes apply these; start a scene there.

- Colour: `--color-bg`, `--color-fg` (all text), `--color-muted` (the same ink as fg: this ground
  has no mid-tone), `--color-accent` (cream). Fg passes 4.5:1 on `--color-bg`; the accent is about
  3.5:1, so it passes only the 3:1 rule for large text.
- Line width: `--stroke`. Type: the three fonts; sizes `--size-title`, `--size-heading`,
  `--size-body`, `--size-label`.
- Sizes (normal / compact): title 144 / 112px, heading 96 / 72px, body 44 / 36px, label 28 / 24px.
- Dense scene: `density = "compact"` in video.toml shrinks the sizes; never below 24px.
- Space: `--space-1` to `--space-4`; keep content inside `--margin-safe` from every edge.

## Rules the tokens cannot say

- Title and closing scenes are one to three huge lines, uppercase, in `--font-display` at
  `--size-title`, with tight line height (0.95). Leave out any other text but a short line under.
- Use `--color-accent` for large text only: display lines and numerals at `--size-heading` or
  larger. Never for body text or labels; they are `--color-fg`.
- Content layout: a heading at `--size-heading` in uppercase `--font-display`, then up to three
  rows. Each row is a big numeral in `--color-accent` at `--size-heading` on the left, and one
  short line at `--size-body` in `--font-body` bold, in `--color-fg`, on the right. A thick
  `--stroke` rule in `--color-fg` separates the heading from the rows. No more than three rows.
- Keep every line short: a title of at most six words, a row of at most eight.
- Take colours from the tokens only: no hex values in scenes.

## Sample scenes

Read them with `esker docs style poster --scenes`; copy one into `scenes/<id>/` to start:

- `title`: a huge three-line title, one line in the accent, sliding in line by line.
- `content`: a heading and three numbered rows, the layout described above.
- `closing`: a huge closing line with a short line under it.
