// Sample for the paper style: a handwritten title and a subtitle. Colours, fonts and sizes all
// come from the style tokens, so the scene follows the style if its tokens change.
import { fade, rise } from "/__kit.js";
import type { SceneModule } from "../../scene";

const scene: SceneModule = {
  mount(root, scene) {
    root.innerHTML = `
      <style>
        .frame { position: absolute; inset: 0; box-sizing: border-box; padding: var(--margin-safe);
                 display: flex; flex-direction: column; align-items: center;
                 justify-content: center; gap: var(--space-2);
                 background: var(--color-bg); color: var(--color-fg) }
        h1 { margin: 0; font: 700 var(--size-title) var(--font-display) }
        p { margin: 0; font: 400 var(--size-body) var(--font-body); color: var(--color-muted) }
        .rule { width: 420px; height: 0; border-top: var(--stroke) solid var(--color-accent) }
      </style>
      <div class="frame">
        <h1>How a kettle works</h1>
        <div class="rule"></div>
        <p>A sketch in three steps</p>
      </div>`;
    fade(scene, root.querySelector("h1")!, { at: 200, duration: 600 });
    rise(scene, root.querySelector("p")!, { at: 900, duration: 600, easing: "ease-out" });
  },
};

export default scene;
