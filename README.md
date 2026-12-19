# Esker

Esker turns a project directory into a narrated, timed, animated MP4. You write scenes as HTML and TypeScript that are animated by time alone. Any frame can be rendered, in any order. The same project renders the same frames on the same machine. A narration script gives each scene its length and its cues, and `esker` renders the frames in a headless browser and mixes the audio with ffmpeg.

It is for people and for AI coding agents. Every command prints text on a terminal and JSON in a pipe or an agent session, and the tool documents itself, so an agent can author a video by reading `esker`'s own output.

## Demo

https://github.com/user-attachments/assets/78f09140-a6f5-41b4-b8a2-f7c0c07ce566

A narrated, minute-long video made with esker: Claude Code reads the esker skill, writes a project, runs the checks and renders it. [`demo/`](demo/README.md) says how it is rebuilt.

## Features

- A project is a directory: `video.toml` lists the scenes, each scene has a `scene.ts`, an `index.html` and a `narration.xml` with timed cues.
- Voices: a speech provider (an OpenAI-compatible speech server, a command or recorded files) plus an optional aligner gives word-accurate timing. `esker voice` makes only the takes that are missing or stale.
- Styles and an effect kit: a style is a directory of CSS tokens plus a `STYLE.md`, and the kit covers the common animations. Scenes draw their own SVG; `box()`, `arrow()` and `flow()` cover labelled boxes, arrows and movement along a path.
- `check`, `layout` and `verify` catch problems before a render: banned scene code, overlapping, clipped or off-canvas boxes, lines through text, text that spills out of its box, text smaller than 24px, low-contrast text, and frames that differ between two rendering paths.
- `still` writes frames as PNGs, or tiles every scene into one contact sheet; `review` runs `check` and `layout` and writes that sheet. `preview` plays the scenes in your browser and lets you pin review comments to a scene and time.
- `render` caches finished frames and renders in parallel workers. It also brings each narration take to one speech loudness, evens out drift inside a take (`speech_leveller = false` turns that off for recorded takes), mixes music with ducking under the narration and normalises loudness with one linear gain. `check` reports take loudness and jumps between scenes. Music `gain_db` is relative to narration at -20 LUFS, so the balance of a project made with an earlier version can shift; effects have no `gain_db` and play at their file's own level.
- Music-led videos: declare a tempo, give scenes lengths in bars, put animations on beats and place or change music beds, with no narration at all. Scenes with no transition are hard cuts, and `flash`, `whip` and `zoom` add emphasis.
- Frames are identical on one machine and browser build. They are not promised to match across machines.

## Install

Required: `esker`, ffmpeg and a headless Chrome. Optional: a TypeScript checker (`check` skips the type check without one) and a voice config (only `esker voice` needs it).

From a checkout of <https://github.com/jeffutter/esker>, the Nix flake builds `esker` with ffmpeg, `tsc` and the browser wired in:

```sh
git clone https://github.com/jeffutter/esker
cd esker
nix run . -- doctor      # or: nix build, then ./result/bin/esker
```

Without Nix, build with `cargo build -p esker` (the binary is `target/debug/esker`), and install ffmpeg yourself. On macOS, `esker doctor --install` downloads a pinned chrome-headless-shell into the cache directory. On Linux there is no download: point `ESKER_BROWSER` at a chrome-headless-shell binary, or use `nix develop`.

`esker doctor` reports what is found and what is missing, and starts the browser once to prove it can run here (a sandbox can block that). Check it first.

Tested: macOS on Apple Silicon (aarch64) with the Nix flake and with the downloaded browser. Linux x86_64 (Ubuntu) runs the whole test suite, browser tests included, in CI on every push to `main`. Intel macOS and Linux on ARM are built by the flake and were not run.

## Quick start

```sh
esker init demo          # writes a three-scene sample project; refuses to overwrite files
                         # (--blank writes one empty scene instead)
esker check demo         # validate scene code
esker layout demo        # measure boxes at sampled times
esker still --dir demo intro@1s         # one frame, written to demo/out/intro-1000ms.png
esker review demo        # check, layout and a sheet of every scene in demo/out/sheet.png
esker render demo        # writes demo/out/video.mp4
esker verify demo        # renders sampled frames two ways and compares them
```

On Apple Silicon this renders 312 frames (a 10.4 second, 1280 × 720, 30 fps H.264 video) in about 6 seconds, and a second render reuses all 312 frames from the cache. The sample's scenes play without narration, because `init` writes placeholder word times and no audio. `render` and `verify` say so with a warning.

To get real narration, configure a voice (see below), name it in `video.toml` with `voice = "narrator"`, then run `esker voice demo`. `esker captions demo` writes an SRT file from the narration and its word times. Both need real takes, so they fail on the untouched sample. The voice step was not run for this README, because it needs a speech server.

Edit and watch with `esker preview demo`, which prints a `http://127.0.0.1:<port>/` address and reloads when files change. Add a review comment with `esker comments add --dir demo intro --at 1000 "Title is too small"` (the time is in milliseconds), list the open ones with `esker comments --dir demo`, and close one with `esker comments resolve`.

## Commands

```
skill        Print the agent skill, or check an installed copy
completions  Print the completions of this tool for a shell
init         Write a new project into a directory, refusing to overwrite any file
doctor       Report whether ffmpeg, a browser that launches and a TypeScript checker are available
render       Render a project to an MP4 (or a PNG sequence with --frames)
preview      Serve a project on 127.0.0.1 and play its scenes in your browser; reloads when files change
captions     Write captions (SRT or WebVTT) from the narration text and word times
verify       Render sampled frames in two different ways and fail if any differ
still        Write frames of scenes as PNGs, or tile them into one contact sheet
check        Validate scene code against the authoring deny list; exit 1 on findings
layout       Measure each scene's boxes at sampled times; report overlaps, strokes through text, spilling or clipped text, text under 24px, low-contrast text and off-canvas elements; exit 1 on findings
review       Run check and layout and write a contact sheet of every scene; exit 1 on findings
voice        Generate `takes/<id>.wav` and .words.json for missing or stale scenes
comments     List review comments (open and reopened; --all for every one), or add, resolve or reopen one
schema       Print a JSON schema (or TypeScript declarations) for a file or output format
docs         Print authoring documentation. Omit the topic to list the topics
help         Print this message or the help of the given subcommand(s)
```

Every command takes `--json` and `--text` (or `ESKER_FORMAT=json` or `text`). Run `esker <command> --help` for its options.

## Use it with an agent

Agents learn `esker` from a skill file that the binary generates, so it matches the version you installed:

```sh
mkdir -p ~/.claude/skills/esker
esker skill > ~/.claude/skills/esker/SKILL.md
esker skill --check ~/.claude/skills/esker/SKILL.md    # exit 1 means regenerate it
```

Any agent that reads Markdown instructions can use the same file. `esker docs author` is the one read before writing a first video. `esker docs` lists all the authoring topics (`author`, `scene`, `rules`, `kit`, `types`, `preview`, `timing`, `timing-file`, `voice`, `layout`, `layout-measure`, `style`, `shapes`, `comments`, `readability`), and `esker docs <topic>` prints one. `esker schema` prints the JSON schema of each file and output format. For design notes and the internals, start with `esker docs`.

## Configuration

Voices live in a user config, outside the project. The file is the first of `$ESKER_CONFIG`, `$XDG_CONFIG_HOME/esker/config.toml` and `~/.config/esker/config.toml`:

```toml
[voice.narrator]
speech = { kind = "openai-speech", base_url = "http://localhost:8080", model = "kokoro", voice = "af_heart" }
align  = { kind = "audiocpp-align", base_url = "http://localhost:8080", model = "qwen3-align" }
```

`speech` is required and `align` is optional: add it when the speech provider returns no word times. A key is named with `api_key_env = "OPENAI_API_KEY"`, the variable's name and never its value. `esker docs voice` has the other provider kinds (`command`, `file`) and the details.

HTTP providers and the browser download honour `HTTP_PROXY`, `HTTPS_PROXY`, `ALL_PROXY` and `NO_PROXY`; HTTPS goes through a CONNECT tunnel.

| Variable | Meaning |
| --- | --- |
| `ESKER_CONFIG` | The voice config file. |
| `ESKER_BROWSER` | The headless Chrome to use instead of the installed one. |
| `ESKER_BROWSER_URL`, `ESKER_BROWSER_SHA256` | Together, a mirror for `doctor --install`. |
| `ESKER_CACHE` | The cache directory, which holds the browser and the frame cache. Default `$XDG_CACHE_HOME/esker`, then `~/.cache/esker`. |
| `ESKER_FORMAT` | `json` or `text`, as `--json` and `--text`. |
| `ESKER_DB` | The database file, as `--db`. |
| `ESKER_PROFILE` | `1` prints per-phase render timing, as `render --profile`. |

## Known limits

- Frames are identical on one machine and one browser build. Across machines they differ: a macOS and a Linux render of the same project did not match frame for frame.
- A long render takes minutes. The frame cache makes a re-render after a small edit much faster, and `--workers` sets how many browsers run in parallel.
- `doctor --install` downloads the browser on macOS only.

Report problems at <https://github.com/jeffutter/esker/issues>.
