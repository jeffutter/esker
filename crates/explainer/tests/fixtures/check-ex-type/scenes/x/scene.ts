// A deliberate type error: `at` is a number of milliseconds, not a string.
import { fade } from "/__kit.js";
import type { SceneModule } from "../../scene";

const scene: SceneModule = {
  mount(root, ctx) {
    root.innerHTML = `<h1>Title</h1>`;
    fade(ctx, root.querySelector("h1")!, { at: "soon" });
  },
};

export default scene;
