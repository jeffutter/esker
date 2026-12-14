import { shape } from "/__kit.js";
import type { SceneLike } from "/__kit.js";
export default {
  mount(root: ShadowRoot, scene: SceneLike) {
    root.innerHTML = `<style>:host { --fill-yellow: #fe6; --fill-blue: #8cf; --fill-pink: #fbc; --fill-lilac: #cbf; --color-fg: #222; --color-bg: #fff; --stroke: 4px; --size-label: 24px; --font-body: sans-serif }</style><svg id="s" width="800" height="100" viewBox="0 0 800 100"></svg>`;
    shape(scene, "cells", { w: 96, h: 40 }).id = "a";
  },
};
