import { build, rise } from "/__kit.js";
import type { SceneModule } from "../../scene";

const scene: SceneModule = {
  mount(root, scene) {
    root.innerHTML = `
      <style>
        .frame { position: absolute; inset: 0; display: flex; flex-direction: column;
                 align-items: center; justify-content: center; gap: 32px;
                 background: #1b4965; color: #f4f1de; font-family: system-ui, sans-serif }
        h2 { margin: 0; font-size: 56px }
      </style>
      <div class="frame">
        <h2>The effect kit</h2>
        <svg width="360" height="160" viewBox="0 0 360 160" fill="none" stroke="#f2c14e" stroke-width="8">
          <rect x="10" y="10" width="140" height="140" rx="12"/>
          <circle cx="260" cy="80" r="70"/>
        </svg>
      </div>`;
    rise(scene, root.querySelector("h2")!, { at: 200, duration: 600, easing: "ease-out" });
    build(scene, root.querySelector("svg")!, { at: 2600, duration: 1200 });
  },
};

export default scene;
