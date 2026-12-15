// The viewer should understand: a small change has three properties - it is reviewed in minutes,
// it deploys alone, and it can be rolled back.
// Sample for the poster style: a heading, a thick rule, and three numbered rows.
import type { SceneModule } from "../../scene";

const scene: SceneModule = {
  mount(root, scene) {
    root.innerHTML = `
      <style>
        .frame { position: absolute; inset: 0; box-sizing: border-box; padding: var(--margin-safe);
                 display: flex; flex-direction: column; justify-content: center;
                 gap: var(--space-2); color: var(--color-fg); background: var(--color-bg) }
        h2 { margin: 0; font: 400 var(--size-heading) / 1 var(--font-display);
             text-transform: uppercase }
        .rule { height: var(--stroke); background: var(--color-fg); transform-origin: left center }
        .rows { display: flex; flex-direction: column; gap: var(--space-1) }
        .row { display: grid; grid-template-columns: 120px 1fr; align-items: center;
               gap: var(--space-2) }
        .num { font: 400 var(--size-heading) / 1 var(--font-display); color: var(--color-accent) }
        .text { font: 700 var(--size-body) / 1.1 var(--font-body) }
      </style>
      <div class="frame">
        <h2>Why small wins</h2>
        <div class="rule"></div>
        <div class="rows">
          <div class="row"><div class="num">1</div><div class="text">Reviewed in minutes</div></div>
          <div class="row"><div class="num">2</div><div class="text">Deploys on its own</div></div>
          <div class="row"><div class="num">3</div><div class="text">Rolls back cleanly</div></div>
        </div>
      </div>`;
    scene.animate(
      root.querySelector(".rule")!,
      [{ transform: "scaleX(0)" }, { transform: "scaleX(1)" }],
      { at: 200, duration: 500 },
    );
    [...root.querySelectorAll(".row")].forEach((row, i) => {
      scene.animate(
        row,
        [
          { transform: "translateY(24px)", opacity: 0 },
          { transform: "translateY(0)", opacity: 1 },
        ],
        { at: 600 + i * 400, duration: 500 },
      );
    });
  },
};

export default scene;
