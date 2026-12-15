# Readability rules and four new styles

## Goal

`esker` has one built-in style, `paper`, which its `STYLE.md` calls a poor fit for code walkthroughs,
data-heavy scenes and cinematic video. Add four styles for other kinds of video, and put the rules that make any scene readable in one shared place.

## Readability rules

A new `esker docs readability` topic holds the rules every style follows:

- A heading states the claim ("Heat starts at the bottom"), and the scene shows the evidence.
- On-screen labels are short and sit next to what they name. The narration supplies the sentences.
- One accent marks what the narration is about, when it says it.
- Cut anything that does not serve the point.
- Compare amounts by position or length, not area or colour.

The sources are Mayer's multimedia principles (coherence, signaling, redundancy, contiguity),
Cleveland and McGill on graphical perception, and the assertion-evidence slide studies (small
samples, disputed).

## Layout checks

`esker layout` gains two findings, next to `clipped-text` and `off-canvas`:

- `small-text`: text rendered below 24px on the 720p canvas. Measure the size after `svg`
  viewBox scaling and transforms, not the CSS value.
- `low-contrast`: text below 4.5:1 against its background, or 3:1 for large text. Confirm the
  thresholds and the definition of large text against WCAG before building. Where the background
  cannot be resolved to one colour (an image, a gradient), don't report a finding.

Each finding has an opt-out attribute, like `data-overlap-ok`, for intended exceptions.

The 24px floor matches `paper`'s compact labels. A game accessibility guideline asks for about
31px, which would serve phone viewing better but fit less on dense scenes.

Existing projects may see new findings.

## Styles

`terminal`, `blueprint`, `ledger` and `poster` become built-ins beside `paper`. `paper` stays
the style `esker init` writes. Each has `tokens.css`, `compact.css`, `STYLE.md`, bundled OFL
fonts with their licenses, and up to three animated sample scenes. `STYLE.md` contains only the
guidance specific to its style. Compact sizes must respect the 24px floor.

Starting values, from the approved mockups:

| Style | For | Fonts (display / body) | Background, text, accent | Title or heading / body |
|---|---|---|---|---|
| `terminal` | code walkthroughs | JetBrains Mono | `#14171f` `#e6e9f0` `#ffb454` | 44 / 32px |
| `blueprint` | systems diagrams | IBM Plex Sans Condensed / IBM Plex Sans | `#10325c` `#eaf2fb` `#ffc44d` | 56 / 32px |
| `ledger` | numbers and comparisons | Source Serif 4 / Inter | `#ffffff` `#17181a` `#c2410c` | 56 / 32px |
| `poster` | talks and announcements | Anton / Archivo | `#e0431f` `#141414` `#fff4e0` | 144 / 44px |

- `terminal`: code on a panel (`#1c212c`), added lines on `#1f3d2f`, removed on `#4a2630`, a bar
  in the accent colour beside the current line. Turn font ligatures off, and leave out the footnote under the code.
- `blueprint`: outlined boxes (3px lines, filled `#163d6c`) on a 40px grid in `#1d426e`.
- `ledger`: horizontal bars with labelled values. The subject takes the accent colour and the
  other bars are `#c3c7cd`.
- `poster`: huge uppercase lines for title and closing scenes. It also needs a content layout,
  not yet designed. The `#fff4e0` accent is about 3.5:1 on the background, so large text only.

## Testing

- Every built-in sample scene passes `check`, `layout` and `verify`.
- Each new finding has a fixture that produces it and one that uses the opt-out.

## Later

- Code highlighting: consider a syntax highlighting library for `terminal` in place of
  hand-marked spans. It must give the same frames on every render.
  Evaluated in EXP-90 and rejected: every candidate (highlight.js, Prism, Shiki, syntect,
  tree-sitter-highlight) adds a bundle, grammars or an injection path that costs more than the
  few spans a 4 to 6 line scene needs. Keep hand-marked spans; revisit if scenes show long listings.
