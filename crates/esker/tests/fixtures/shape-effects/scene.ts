import { pop, rise, shape } from "/__kit.js";
import type { SceneLike } from "/__kit.js";
export default {
  mount(root: ShadowRoot, scene: SceneLike) {
    root.innerHTML = `<style>:host { --fill-yellow: #fe6; --color-fg: #222; --stroke: 4px; --size-label: 24px; --font-body: sans-serif }</style><svg width="400" height="240" viewBox="0 0 400 240"></svg>`;
    const a = shape(scene, "labelled-box", { x: 20, y: 40, w: 160, h: 100, label: "Rise" });
    a.id = "a";
    rise(scene, a, { at: 250, duration: 600 });
    const b = shape(scene, "labelled-box", { x: 220, y: 40, w: 160, h: 100, label: "Pop" });
    b.id = "b";
    pop(scene, b, { at: 250, duration: 600 });
  },
};
