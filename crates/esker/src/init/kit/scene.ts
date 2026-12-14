import { build, rise } from "/__kit.js";
import type { SceneModule } from "../../scene";

// Text beside media sits in one grid, in flow, inside a 64px margin;
// see the skill's Layout section / `esker docs layout`.
const scene: SceneModule = {
  mount(root, scene) {
    root.innerHTML = `
      <style>
        .frame { position: absolute; inset: 0; padding: 64px; box-sizing: border-box;
                 display: grid; grid-template-columns: 1fr 1fr; gap: 48px; align-items: center;
                 background: var(--color-bg); color: var(--color-fg) }
        h2 { margin: 0 0 var(--space-2); font: 700 var(--size-heading) var(--font-display) }
        p { margin: 0; max-width: 480px; font: 400 var(--size-body) var(--font-body) }
        figure { margin: 0; display: flex; flex-direction: column; align-items: center; gap: 16px }
        svg { max-width: 100%; height: auto }
        figcaption { font: 400 var(--size-label) var(--font-body); color: var(--color-muted) }
      </style>
      <div class="frame">
        <div>
          <h2>The effect kit</h2>
          <p>Text beside media sits in one grid.</p>
        </div>
        <figure>
          <svg width="360" height="220" viewBox="0 0 360 220" style="fill: none; stroke: var(--color-fg); stroke-width: var(--stroke); stroke-linecap: round; stroke-linejoin: round">
            <path d="M 90 90 L 105 200 Q 160 214 215 200 L 230 90 Z"/>
            <path d="M 228 115 C 290 110 290 180 220 170"/>
            <path d="M 130 70 c -18 -18 18 -28 0 -52 M 180 70 c -18 -18 18 -28 0 -52" style="stroke: var(--color-accent)"/>
          </svg>
          <figcaption>The caption reserves its own space</figcaption>
        </figure>
      </div>`;
    rise(scene, root.querySelector("h2")!, { at: 200, duration: 600, easing: "ease-out" });
    build(scene, root.querySelector("svg")!, { at: 2600, duration: 1200 });
  },
};

export default scene;
