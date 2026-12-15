# esker demo

A narrated video of about a minute, made with esker itself: [`exports/esker-demo.mp4`](exports/esker-demo.mp4). Headlines and a voice explain each part. The middle is a real Claude Code session (Haiku) that reads the esker skill, writes a project (a rainbow forming in a raindrop), runs `check`, `layout` and `verify`, and renders it. The video it made plays after the session.

The session runs in a throwaway folder, `/private/tmp/esker-demo`, so nothing in your own projects is touched.

## Rebuild

Needs `esker` (a build of `main`), ffmpeg, `claude` signed in, and nix (for `agg` and the JetBrains Mono font). Only `esker voice` needs a speech server; the narration takes are in `video/takes/`, so a render does not.

```sh
nix build . -o /private/tmp/esker-main                  # esker from this checkout
export PATH=/private/tmp/esker-main/bin:$PATH
demo/video/capture.sh                                   # records the Claude session, about two minutes
demo/video/prepare.sh                                   # copies its frames and the video it made into the scenes
# esker voice demo/video                                # only after changing a narration.xml; see Voice
esker check demo/video && esker layout demo/video && esker verify demo/video
esker render demo/video                                 # demo/video/out/video.mp4, then copy to demo/exports/
```

- `capture.sh` records the real session in a pseudo-terminal (`record.py`), renders it with `agg` and splits it into PNG frames. The captures are not committed; the rendered video is.
- The first run answers Claude Code's "trust this folder" prompt for `/private/tmp/esker-demo`, which adds that folder to your Claude Code trust list.
- Claude does not take the same path every time. After recording again, watch the result: the part times in `video/scenes/session/scene.ts` (`PARTS`) are fixed numbers in the recording's seconds, and a new session can drift from them.
- The `session` scene has no fixed times: its headlines start at the narration's `<mark>` cues, and each part plays the recording as fast as it needs to fit the words (the badge shows the speed).

## Voice

`video.toml` names `voice = "narrator"`. The voice here is Zonos 3 Mini's `rupert` voice through an OpenAI-compatible speech server, with `qwen3-align` for word times. Put this in `~/.config/esker/config.toml` (or point `ESKER_CONFIG` at it) with your own `base_url`, then run `esker voice demo/video`:

```toml
[voice.narrator]
speech = { kind = "openai-speech", base_url = "http://localhost:8080", model = "zonos3-mini", voice = "rupert" }
align  = { kind = "audiocpp-align", base_url = "http://localhost:8080", model = "qwen3-align" }
```

## Layout

- `seed.sh`, `env.sh`: the empty project with the esker skill installed, and the sandboxed `claude` shown on screen (Haiku, only Bash for `esker`, `mv`, `cp` and `mkdir`, plus file tools, no user settings or MCP servers).
- `video/`: the esker project. `scenes/session` plays the recording, `scenes/result` plays the video Claude made.
- `video/record.py`, `video/scripts/claude.py`, `video/capture.sh`, `video/prepare.sh`: recording and preparation.

## Publishing

GitHub does not play a video file from the repository inside a README. After a new render, drag `exports/esker-demo.mp4` into a comment box or the web editor, and put the `https://github.com/user-attachments/assets/...` URL it gives under "Demo" in the top-level README.
