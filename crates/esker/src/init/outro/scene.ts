import { fade, mark } from "/__kit.js";
import type { SceneModule } from "../../scene";

const scene: SceneModule = {
  mount(root, scene) {
    root.innerHTML = `
      <style>
        .frame { position: absolute; inset: 0; display: flex; align-items: center;
                 justify-content: center; background: var(--color-bg); color: var(--color-fg) }
        h2 { margin: 0; font: 700 var(--size-heading) var(--font-display) }
      </style>
      <div class="frame"><h2>Edit, <span id="verbs">check, render</span></h2></div>`;
    fade(scene, root.querySelector("h2")!, { at: 100, duration: 500 });
    mark(scene, root.querySelector("#verbs")!, { at: 1400, duration: 600, color: "var(--fill-yellow)" });
  },
};

export default scene;
