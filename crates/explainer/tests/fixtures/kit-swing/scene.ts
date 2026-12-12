import { swing } from "/__kit.js";
import type { SceneLike } from "/__kit.js";
export default {
  mount(root: ShadowRoot, scene: SceneLike) {
    root.innerHTML = `<div style="height:20px"></div><div id="e" style="width:40px;height:160px;margin-left:200px;background:#37c"></div>`;
    swing(scene, root.getElementById("e")!, { at: 250, duration: 1000, angle: 30 });
  },
};
