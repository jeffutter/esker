import { arrow, draw, flow } from "/__kit.js";
import type { SceneLike } from "/__kit.js";
export default {
  mount(root: ShadowRoot, scene: SceneLike) {
    root.innerHTML = `<style>:host { --color-fg: #222; --color-accent: #2f5fa8 }</style>
      <svg width="400" height="240" viewBox="0 0 400 240" fill="none" stroke="#222">
        <path id="open" d="M20 40 H220"/>
        <circle id="ring" cx="320" cy="70" r="40"/>
        <path id="drawn" d="M20 150 H220" transform="translate(0 10)"/>
        ${arrow([20, 200], [220, 200], { id: "arrow" })}
      </svg>`;
    const q = (id: string) => root.getElementById(id)!;
    draw(scene, q("drawn"), { at: 250, duration: 1000 });
    const o = { at: 250, speed: 100, spacing: 50 };
    flow(scene, q("open"), o).id = "f-open";
    flow(scene, q("ring"), { ...o, mark: "arrow" }).id = "f-ring";
    flow(scene, q("drawn"), o).id = "f-drawn";
    flow(scene, q("arrow"), o).id = "f-arrow";
  },
};
