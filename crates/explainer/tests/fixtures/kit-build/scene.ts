import { build } from "/__kit.js";
import type { SceneLike } from "/__kit.js";
export default {
  mount(root: ShadowRoot, scene: SceneLike) {
    root.innerHTML = `<svg width="400" height="240" viewBox="0 0 400 240"><g id="g"><circle cx="100" cy="120" r="70" fill="#2a6" stroke="#036" stroke-width="8"/><rect x="220" y="50" width="140" height="140" fill="#e83" stroke="#620" stroke-width="8"/></g></svg>`;
    build(scene, root.getElementById("g")!, { at: 250, duration: 1000 });
  },
};
