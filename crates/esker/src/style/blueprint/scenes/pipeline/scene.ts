// The viewer should understand: an order passes through a validator before it reaches storage.
// Sample for the blueprint style: three outlined boxes on the 40px grid joined by arrows, with the
// accent on the middle box.
import { fade, rise } from "/__kit.js";
import type { SceneModule } from "../../scene";

const scene: SceneModule = {
  mount(root, scene) {
    root.innerHTML = `
      <style>
        .frame { position: absolute; inset: 0; box-sizing: border-box; padding: var(--margin-safe);
                 display: flex; flex-direction: column; justify-content: center;
                 gap: var(--space-4); color: var(--color-fg); background-color: var(--color-bg);
                 background-image:
                   linear-gradient(var(--color-grid) 2px, transparent 2px),
                   linear-gradient(90deg, var(--color-grid) 2px, transparent 2px);
                 background-size: 40px 40px }
        h2 { margin: 0; font: 700 var(--size-heading) var(--font-display) }
        .row { display: flex; align-items: center; justify-content: space-between }
        .box { box-sizing: border-box; width: 440px; height: 200px; display: flex;
               align-items: center; justify-content: center; text-align: center;
               border: var(--stroke) solid var(--color-fg); background: var(--fill-box);
               font: 400 var(--size-body) var(--font-body) }
        .box.hot { border-color: var(--color-accent); color: var(--color-accent);
                   font-weight: 700 }
        .arrow { flex: 1; height: var(--stroke); background: var(--color-fg); position: relative;
                 margin: 0 var(--space-2) }
        .arrow::after { content: ""; position: absolute; right: 0; top: calc(var(--stroke) / -2 - 9px);
                        width: 20px; height: 20px; box-sizing: border-box;
                        border-top: var(--stroke) solid var(--color-fg);
                        border-right: var(--stroke) solid var(--color-fg);
                        transform: translateX(-4px) rotate(45deg) }
        .label { font: 400 var(--size-label) var(--font-body); color: var(--color-muted) }
      </style>
      <div class="frame">
        <h2>Every order is checked before it is stored</h2>
        <div class="row">
          <div class="box" id="a">Order API</div>
          <div class="arrow" id="x1"></div>
          <div class="box hot" id="b">Validator</div>
          <div class="arrow" id="x2"></div>
          <div class="box" id="c">Storage</div>
        </div>
        <div class="label" id="note">Rejected orders stop at the validator.</div>
      </div>`;
    const $ = (selector: string) => root.querySelector(selector)!;
    rise(scene, $("#a"), { at: 300, duration: 500 });
    fade(scene, $("#x1"), { at: 900, duration: 300 });
    rise(scene, $("#b"), { at: 1300, duration: 500 });
    fade(scene, $("#x2"), { at: 1900, duration: 300 });
    rise(scene, $("#c"), { at: 2300, duration: 500 });
    fade(scene, $("#note"), { at: 3000, duration: 400 });
  },
};

export default scene;
