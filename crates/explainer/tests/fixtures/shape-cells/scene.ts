import { draw, shape } from "/__kit.js";
import type { SceneLike } from "/__kit.js";
export default {
  mount(root: ShadowRoot, scene: SceneLike) {
    root.innerHTML = `<style>:host { --fill-yellow: #fe6; --fill-blue: #8cf; --fill-pink: #fbc; --fill-lilac: #cbf; --color-fg: #222; --color-bg: #fff; --stroke: 4px; --size-label: 24px; --font-body: sans-serif }</style><svg id="s" width="400" height="260" viewBox="0 0 400 260"></svg>`;
    const a = shape(scene, "cells", { x: 20, y: 60, w: 40, h: 40, c2: "blue", c5: "pink" });
    a.id = "a";
    draw(scene, a, { at: 250, duration: 1000 });
  },
};
