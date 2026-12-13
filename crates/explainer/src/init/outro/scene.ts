import { fade, mark } from "/__kit.js";
import type { SceneModule } from "../../scene";

const scene: SceneModule = {
  mount(root, scene) {
    root.innerHTML = `
      <style>
        .frame { position: absolute; inset: 0; display: flex; align-items: center;
                 justify-content: center; background: #12263a; color: #f4f1de;
                 font-family: system-ui, sans-serif }
        h2 { margin: 0; font-size: 56px }
      </style>
      <div class="frame"><h2>Edit, <span id="verbs">check, render</span></h2></div>`;
    fade(scene, root.querySelector("h2")!, { at: 100, duration: 500 });
    mark(scene, root.querySelector("#verbs")!, { at: 1400, duration: 600, color: "#f2c14e" });
  },
};

export default scene;
