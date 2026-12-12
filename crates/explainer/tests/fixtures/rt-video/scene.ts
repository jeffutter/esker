interface Scene { root: ShadowRoot; random(): number; animate(el: Element, kf: Keyframe[], o?: { at?: number; duration?: number }): Animation }
let v: HTMLVideoElement;
let await_ready: Promise<unknown>;
export default {
  mount(root: ShadowRoot, scene: Scene) {
    root.innerHTML = `<video id="v" src="a.webm" muted preload="auto" width="320"></video>`;
    v = root.getElementById("v") as HTMLVideoElement;
    await_ready = new Promise((r) => v.addEventListener("loadeddata", r, { once: true }));
  },
  seek(t: number, scene: Scene) {
    return (async () => {
      await await_ready;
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
