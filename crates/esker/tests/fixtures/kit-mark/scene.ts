import { mark } from "/__kit.js";
import type { SceneLike } from "/__kit.js";
export default {
  mount(root: ShadowRoot, scene: SceneLike) {
    root.innerHTML = `<p id="e" style="font:48px sans-serif;margin:40px;display:inline-block">Highlight me</p>`;
    mark(scene, root.getElementById("e")!, { at: 250, duration: 1000 });
  },
};
