import { build, rise } from "/__kit.js";
import type { SceneModule } from "../../scene";

// Text beside media sits in one grid, in flow, inside a 64px margin;
// see the skill's Layout section / `explainer docs layout`.
const scene: SceneModule = {
  mount(root, scene) {
    root.innerHTML = `
      <style>
        .frame { position: absolute; inset: 0; padding: 64px; box-sizing: border-box;
                 display: grid; grid-template-columns: 1fr 1fr; gap: 48px; align-items: center;
                 background: #1b4965; color: #f4f1de; font-family: system-ui, sans-serif }
        h2 { margin: 0 0 16px; font-size: 56px }
        p { margin: 0; max-width: 480px; font-size: 28px }
        figure { margin: 0; display: flex; flex-direction: column; align-items: center; gap: 16px }
        svg { max-width: 100%; height: auto }
        figcaption { font-size: 24px }
      </style>
      <div class="frame">
        <div>
          <h2>The effect kit</h2>
          <p>Text beside media sits in one grid.</p>
        </div>
        <figure>
          <svg width="360" height="160" viewBox="0 0 360 160" fill="none" stroke="#f2c14e" stroke-width="8">
            <rect x="10" y="10" width="140" height="140" rx="12"/>
            <circle cx="260" cy="80" r="70"/>
          </svg>
          <figcaption>The caption reserves its own space</figcaption>
        </figure>
      </div>`;
    rise(scene, root.querySelector("h2")!, { at: 200, duration: 600, easing: "ease-out" });
    build(scene, root.querySelector("svg")!, { at: 2600, duration: 1200 });
  },
};

export default scene;
