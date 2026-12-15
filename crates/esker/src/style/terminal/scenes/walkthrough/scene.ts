// The viewer should understand: the function adds one price at a time into a running total, then
// returns it.
// Sample for the terminal style: the accent bar steps down the code, one line for each thing the
// narration says.
import { fade } from "/__kit.js";
import type { SceneModule } from "../../scene";

const LINES = [
  "def total(items):",
  "    result = 0",
  "    for item in items:",
  "        result += item.price",
  "    return result",
];
// Which lines the bar visits, and when.
const STEPS: [number, number][] = [
  [1, 800],
  [2, 2000],
  [3, 3200],
  [4, 4400],
];

const scene: SceneModule = {
  mount(root, scene) {
    root.innerHTML = `
      <style>
        .frame { position: absolute; inset: 0; box-sizing: border-box; padding: var(--margin-safe);
                 display: flex; flex-direction: column; justify-content: center;
                 gap: var(--space-3); background: var(--color-bg); color: var(--color-fg) }
        h2 { margin: 0; font: 700 var(--size-heading) var(--font-display);
             font-variant-ligatures: none }
        .panel { background: var(--fill-panel); padding: var(--space-2) 0;
                 border-radius: var(--space-1) }
        .line { position: relative; padding: 0 var(--space-3); white-space: pre;
                font-family: var(--font-mono); font-size: var(--size-body); line-height: 1.5;
                font-variant-ligatures: none; font-feature-settings: "liga" 0, "calt" 0 }
        .bar { position: absolute; left: 0; top: 0; bottom: 0; opacity: 0;
               width: calc(var(--stroke) * 1.5); background: var(--color-accent) }
      </style>
      <div class="frame">
        <h2>Add up each price</h2>
        <div class="panel">
          ${LINES.map((text) => `<div class="line">${text}<i class="bar"></i></div>`).join("")}
        </div>
      </div>`;
    const bars = [...root.querySelectorAll(".bar")];
    STEPS.forEach(([line, at], i) => {
      fade(scene, bars[line], { at, duration: 300 });
      if (i + 1 < STEPS.length) {
        scene.animate(bars[line], [{ opacity: 1 }, { opacity: 0 }], {
          at: STEPS[i + 1][1],
          duration: 300,
        });
      }
    });
  },
};

export default scene;
