// The viewer should understand: the application sits on a service layer, which sits on the
// database, and the service layer is where the rules live.
// Sample for the blueprint style: stacked outlined boxes on the 40px grid, the accent on one layer.
import { fade, rise } from "/__kit.js";
import type { SceneModule } from "../../scene";

const scene: SceneModule = {
  mount(root, scene) {
    root.innerHTML = `
      <style>
        .frame { position: absolute; inset: 0; box-sizing: border-box; padding: var(--margin-safe);
                 display: flex; flex-direction: column; justify-content: center;
                 gap: var(--space-3); color: var(--color-fg); background-color: var(--color-bg);
                 background-image:
                   linear-gradient(var(--color-grid) 2px, transparent 2px),
                   linear-gradient(90deg, var(--color-grid) 2px, transparent 2px);
                 background-size: 40px 40px }
        h2 { margin: 0; font: 700 var(--size-heading) var(--font-display) }
        .stack { display: flex; flex-direction: column; gap: var(--space-2) }
        .layer { box-sizing: border-box; height: 120px; display: flex; align-items: center;
                 justify-content: space-between; padding: 0 var(--space-3);
                 border: var(--stroke) solid var(--color-fg); background: var(--fill-box);
                 font: 700 var(--size-body) var(--font-body) }
        .layer span { font: 400 var(--size-label) var(--font-body); color: var(--color-muted) }
        .layer.hot { border-color: var(--color-accent); color: var(--color-accent) }
        .layer.hot span { color: var(--color-accent) }
      </style>
      <div class="frame">
        <h2>The rules live in the service layer</h2>
        <div class="stack">
          <div class="layer" id="l1">Application <span>screens and requests</span></div>
          <div class="layer hot" id="l2">Service <span>rules and checks</span></div>
          <div class="layer" id="l3">Database <span>tables and indexes</span></div>
        </div>
      </div>`;
    const $ = (selector: string) => root.querySelector(selector)!;
    rise(scene, $("#l1"), { at: 300, duration: 500 });
    rise(scene, $("#l2"), { at: 1100, duration: 500 });
    rise(scene, $("#l3"), { at: 1900, duration: 500 });
  },
};

export default scene;
