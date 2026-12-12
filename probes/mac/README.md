# Mac probes (M1 Pro, macOS 27, 2026-11)

Evidence for `PLAN-explainer-maker.md`. These are throwaway scripts: several expect to run
from the directory that holds their inputs, and paths to browsers are machine-specific.

| File | Question | Run |
| --- | --- | --- |
| `bf-explicit.mjs` | Is BeginFrame available on macOS? | `node bf-explicit.mjs` with `SHELLB` set |
| `portable-seek.mjs` | Does the handoff's seek recipe reproduce? | `node portable-seek.mjs` |
| `pw-clock.mjs`, `pw-engines.mjs`, `pw-repeat.mjs` | Page clock and cross-engine behaviour | needs `playwright` |
| `bench.mjs`, `scene.html`, `cmp.py` | Determinism and throughput on a synthetic 1080p scene | `node bench.mjs shell metal fast 4` |
| `deny.mjs` | Which browser features follow a seek? | needs `ffmpeg`; edit `NM` to a directory with `@playwright/test`; set `BIN` to a browser executable if Playwright has none installed; 20 s per-case timeout prints `hang` |
| `rust-capture/` | Can Rust drive the capture with identical frames? | `cargo run --release -- <browser> <url> <frames> <out.json>` |
| `hyperframes/` | HyperFrames 0.10.0 repeatability | render a scene twice, compare with `pix.py` |
| `align/` | Word-timing accuracy of two aligners | needs audio clips, not committed |

The port pilot lives in `examples/pilot/harness/` (untracked).
