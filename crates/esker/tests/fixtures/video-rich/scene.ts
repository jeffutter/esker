// A ported-scene shape: a full-frame video seeked from the async hook, with a CSS progress
// bar and a SVG caption plate animated declaratively on top. The video file is not committed;
// the test generates a.webm next to this scene.
interface Scene { root: ShadowRoot; random(): number; animate(el: Element, kf: Keyframe[], o?: { at?: number; duration?: number }): Animation }
let v: HTMLVideoElement;
let ready: Promise<unknown>;
export default {
  mount(root: ShadowRoot, scene: Scene) {
    root.innerHTML = `
      <style>
        :host { display: block }
        .stage { position: relative; width: 100vw; height: 100vh; background: #000; overflow: hidden }
        video { position: absolute; inset: 0; width: 100%; height: 100%; object-fit: cover }
        .bar { position: absolute; left: 0; bottom: 0; height: 6%; width: 100%; background: #38bdf8; transform-origin: left; transform: scaleX(0) }
        svg { position: absolute; left: 5%; top: 6%; width: 60%; height: 22% }
        .caption { opacity: 0 }
      </style>
      <div class="stage">
        <video id="v" src="a.webm" muted preload="auto"></video>
        <div class="bar" id="bar"></div>
        <svg viewBox="0 0 300 80"><g class="caption" id="cap"><rect x="2" y="2" width="296" height="76" rx="12" fill="#0f172acc" stroke="#f8fafc" stroke-width="3"/><text x="150" y="50" text-anchor="middle" font-size="28" font-family="sans-serif" fill="#f8fafc">Seek only</text></g></svg>
      </div>`;
    v = root.getElementById("v") as HTMLVideoElement;
    // A pending requestVideoFrameCallback keeps Chromium presenting newly decoded video frames.
    // Without one, a seek on Linux headless was sometimes screenshotted one frame late (20 runs:
    // 5 failures without, 0 with). Keep one registered for the life of the scene.
    const keepalive = () => (v as any).requestVideoFrameCallback?.(keepalive);
    keepalive();
    ready = new Promise((r) => v.addEventListener("loadeddata", r, { once: true }));
    scene.animate(root.getElementById("bar")!, [{ transform: "scaleX(0)" }, { transform: "scaleX(1)" }], { at: 0, duration: 4000 });
    scene.animate(root.getElementById("cap")!, [{ opacity: 0 }, { opacity: 1 }], { at: 500, duration: 800 });
  },
  seek(t: number, scene: Scene) {
    return (async () => {
      await ready;
      const want = t / 1000 + 0.001;
      if (Math.abs(v.currentTime - want) > 1e-4) {
        const done = new Promise((r) => v.addEventListener("seeked", r, { once: true }));
        v.currentTime = want;
        await done;
      }
      await new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(r)));
    })();
  },
};
