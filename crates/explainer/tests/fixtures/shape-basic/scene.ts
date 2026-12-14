import { build, draw, shape } from "/__kit.js";
import type { SceneLike } from "/__kit.js";
export default {
  mount(root: ShadowRoot, scene: SceneLike) {
    root.innerHTML = `<style>:host { --fill-yellow: #fe6; --fill-blue: #8cf; --color-fg: #222; --stroke: 4px; --size-label: 24px; --font-body: sans-serif }</style><svg id="s" width="400" height="240" viewBox="0 0 400 240"></svg>`;
    const a = shape(scene, "labelled-box", { x: 20, y: 40, w: 160, h: 100, label: "Pump" });
    a.id = "a";
    draw(scene, a, { at: 250, duration: 1000 });
    const b = shape(scene, "labelled-box", { x: 220, y: 40, w: 160, h: 100, fill: "blue", label: "A & B" });
    b.id = "b";
    build(scene, b, { at: 250, duration: 1000 });
    const c = shape(scene, "arrow", { x: 20, y: 200, len: 300 });
    c.id = "c";
  },
};
