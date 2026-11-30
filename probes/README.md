<!-- vale off -->

# Probes

Small scripts that produced the measurements in ../HANDOFF-explainer-maker.md §3.
Run with the Node binary named in the handoff; each prints a table of sampled states.

| Script | Mechanism tested | Shows |
| --- | --- | --- |
| bf-frozen-clock.mjs | beginFrame with no virtual time | Animation clock frozen; frameTimeTicks alone does nothing |
| bf-lockstep.mjs | grant one interval, then one beginFrame | Motion steps exactly; painted state lags DOM by one frame |
| bf-virtualtime-keyframes.mjs | virtual time + beginFrame | CSS @keyframes, WAAPI and timers all track engine virtual time; byte-identical reruns |
| portable-seek.mjs | JS shim + getAnimations seek + captureScreenshot | Deterministic on stock Chromium, no experimental APIs (the macOS-safe path) |
| pw-clock.mjs | Playwright page.clock | Virtualizes Date/timers/rAF/performance.now but NOT document.timeline |

Store paths are hardcoded and Nix will garbage-collect them eventually. Relocate with:

    find /nix/store -maxdepth 4 -name 'chrome-headless-shell' -o -maxdepth 4 -name chrome -type f
