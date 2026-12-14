import { shape } from "/__kit.js";
import type { SceneLike } from "/__kit.js";
export default {
  mount(root: ShadowRoot, scene: SceneLike) {
    root.innerHTML = `<div style="position:absolute;inset:0;background:var(--color-bg)"><svg id="s" width="640" height="360" viewBox="0 0 640 360"></svg></div>`;
    shape(scene, "labelled-box", { x: 40, y: 60, label: "Pump" }).id = "box";
    shape(scene, "arrow", { x: 300, y: 120, len: 200 }).id = "arrow";
  },
};
