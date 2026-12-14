// Sample for the paper style: two boxes and an arrow. Boxes pop in, then the arrow draws
// between them; the second box carries the accent because it is the point of the scene.
import { draw, pop } from "/__kit.js";
import type { SceneModule } from "../../scene";

const scene: SceneModule = {
  mount(root, scene) {
    root.innerHTML = `
      <style>
        .frame { position: absolute; inset: 0; box-sizing: border-box; padding: var(--margin-safe);
                 display: flex; align-items: center; justify-content: center;
                 background: var(--color-bg); color: var(--color-fg) }
        svg { width: 100%; max-width: 1000px }
        text { font: 700 var(--size-heading) var(--font-display); fill: var(--color-fg);
               text-anchor: middle; dominant-baseline: central }
      </style>
      <div class="frame">
        <svg viewBox="0 0 1000 300">
          <g id="a"><rect x="40" y="80" width="300" height="140" rx="20"
            style="fill: var(--fill-green); stroke: var(--color-fg); stroke-width: var(--stroke)"/>
            <text x="190" y="150">heat</text></g>
          <path id="arrow" d="M 350 150 L 640 150 M 610 120 L 645 150 L 610 180"
            style="fill: none; stroke: var(--color-fg); stroke-width: var(--stroke)"/>
          <g id="b"><rect x="660" y="80" width="300" height="140" rx="20"
            style="fill: var(--fill-pink); stroke: var(--color-accent); stroke-width: var(--stroke)"/>
            <text x="810" y="150">steam</text></g>
        </svg>
      </div>`;
    pop(scene, root.querySelector("#a")!, { at: 200, duration: 500 });
    draw(scene, root.querySelector("#arrow")!, { at: 900, duration: 600 });
    pop(scene, root.querySelector("#b")!, { at: 1600, duration: 500 });
  },
};

export default scene;
