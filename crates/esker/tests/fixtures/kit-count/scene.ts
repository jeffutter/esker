import { count } from "/__kit.js";
import type { SceneLike } from "/__kit.js";
export default {
  mount(root: ShadowRoot, scene: SceneLike) {
    root.innerHTML = `<p id="e" style="font:64px monospace;margin:40px"></p>`;
    count(scene, root.getElementById("e")!, { at: 250, duration: 1000, from: 0, to: 1000, prefix: "$" });
  },
};
