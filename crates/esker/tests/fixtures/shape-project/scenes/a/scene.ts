import { shape } from "/__kit.js";
import type { SceneLike } from "/__kit.js";
export default {
  mount(root: ShadowRoot, scene: SceneLike) {
    root.innerHTML = `<div style="position:absolute;inset:0;background:var(--color-bg)"><svg id="s" width="320" height="180" viewBox="0 0 320 180"></svg></div>`;
    shape(scene, "mine", { x: 20, y: 20, w: 100, h: 60 });
  },
};
