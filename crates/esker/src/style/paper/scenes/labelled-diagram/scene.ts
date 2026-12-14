// Sample for the paper style: one shape, two labels on leader lines. The accent marks the one
// part the narration is about; every other colour is a pastel fill and graphite line.
import { draw, pop } from "/__kit.js";
import type { SceneModule } from "../../scene";

const scene: SceneModule = {
  mount(root, scene) {
    root.innerHTML = `
      <style>
        .frame { position: absolute; inset: 0; box-sizing: border-box; padding: var(--margin-safe);
                 display: flex; align-items: center; justify-content: center;
                 background: var(--color-bg); color: var(--color-fg) }
        svg { width: 100%; height: 100%; max-width: 900px }
        text { font: 400 var(--size-label) var(--font-body); fill: var(--color-fg); stroke: none }
        .line { fill: none; stroke: var(--color-muted); stroke-width: var(--stroke) }
      </style>
      <div class="frame">
        <svg viewBox="0 0 900 480">
          <rect id="body" x="300" y="140" width="300" height="240" rx="24"
                style="fill: var(--fill-blue); stroke: var(--color-fg); stroke-width: var(--stroke)"/>
          <circle id="lid" cx="450" cy="120" r="40"
                style="fill: var(--fill-yellow); stroke: var(--color-accent); stroke-width: var(--stroke)"/>
          <path id="l1" class="line" d="M 250 260 L 150 260"/>
          <text x="20" y="270">water</text>
          <path id="l2" class="line" d="M 490 100 L 690 60"/>
          <text x="700" y="70">steam</text>
        </svg>
      </div>`;
    pop(scene, root.querySelector("#body")!, { at: 200, duration: 500 });
    pop(scene, root.querySelector("#lid")!, { at: 700, duration: 400 });
    draw(scene, root.querySelector("#l1")!, { at: 1200, duration: 500 });
    draw(scene, root.querySelector("#l2")!, { at: 1800, duration: 500 });
  },
};

export default scene;
