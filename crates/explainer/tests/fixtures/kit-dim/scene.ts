import { dim } from "/__kit.js";
import type { SceneLike } from "/__kit.js";
export default {
  mount(root: ShadowRoot, scene: SceneLike) {
    root.innerHTML = `<div id="e" style="width:120px;height:120px;margin:40px;background:#37c"></div>`;
    dim(scene, root.getElementById("e")!, { at: 250, duration: 1000, to: 0.2 });
  },
};
