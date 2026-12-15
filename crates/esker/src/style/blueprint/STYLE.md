# blueprint

mood: a drafting sheet. Deep blue background, white outlines, a faint 40px grid, one amber accent,
condensed headings. Follow `esker docs readability`.

good_for: systems diagrams, pipelines, architecture, layers, data flow between named parts.

bad_for: code listings, photographic or cinematic video, hand-drawn concept sketches.

identity: the page background is `--color-bg` with a 40px grid of `--color-grid` lines that never
changes between scenes. Headings are `--font-display` (IBM Plex Sans Condensed Bold); everything
else is `--font-body` (IBM Plex Sans). The fonts ship inside the style, so rendering needs no
network.

## Tokens

The kit's `page()` and its classes apply these; start a scene there.

- Colour: `--color-bg`, `--color-fg` (lines and text), `--color-muted` (secondary labels),
  `--color-accent`, `--color-grid` (the grid lines only, never text).
- Fill: `--fill-box` for the inside of every box. Fg, accent and muted all pass 4.5:1 on it.
- Line width: `--stroke`. Type: the three fonts; sizes `--size-title`, `--size-heading`,
  `--size-body`, `--size-label`.
- Sizes (normal / compact): title 56 / 48px, heading 56 / 48px, body 32 / 28px, label 24 / 24px.
- Dense scene: `density = "compact"` in video.toml shrinks the sizes; never below 24px.
- Space: `--space-1` to `--space-4`; keep content inside `--margin-safe` from every edge.

## Rules the tokens cannot say

- A box is an outline of `--stroke` in `--color-fg` filled with `--fill-box`; line up box edges
  and centres on the 40px grid.
- Draw the grid as a `background-image` of two `linear-gradient`s of `--color-grid`, sized
  `40px 40px`, on the page background.
- Arrows are `--stroke` lines in `--color-fg` with an open head; they join box edges, not corners.
- Use `--color-accent` on one thing per scene: the box or arrow the narration is about.
- Name each box with one to three words at `--size-body`; put detail in the voice, not the box.
- Take colours from the tokens only: no hex values in scenes.

## Sample scenes

Read them with `esker docs style blueprint --scenes`; copy one into `scenes/<id>/` to start:

- `pipeline`: three boxes joined by arrows, the accent landing on the middle one.
- `layers`: three stacked layers, the accent on the one the narration names.
