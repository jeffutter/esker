// The viewer should understand: this is about a kettle, and heat from below makes it steam.
// Sample for the paper style: a drawn subject under a handwritten title. Only the heat is filled;
// the accent marks the steam, which is what the title is asking about.
import { draw, fade, rise } from "/__kit.js";
import type { SceneModule } from "../../scene";

const scene: SceneModule = {
  mount(root, scene) {
    root.innerHTML = `
      <style>
        .frame { position: absolute; inset: 0; box-sizing: border-box; padding: var(--margin-safe);
                 display: flex; flex-direction: column; align-items: center;
                 justify-content: center; gap: var(--space-3);
                 background: var(--color-bg); color: var(--color-fg) }
        h1 { margin: 0; font: 700 var(--size-title) var(--font-display) }
        svg { fill: none; stroke: var(--color-fg); stroke-width: var(--stroke);
              stroke-linecap: round; stroke-linejoin: round }
        #heat { fill: var(--fill-pink) }
        #steam path { stroke: var(--color-accent) }
      </style>
      <div class="frame">
        <h1>How a kettle works</h1>
        <svg width="420" height="340" viewBox="0 0 420 340">
          <g id="kettle">
            <path d="M 120 280 L 140 140 Q 210 110 280 140 L 300 280 Z"/>
            <path d="M 126 240 L 60 160 L 84 148 L 134 186"/>
            <path d="M 275 150 C 370 140 370 260 295 250"/>
            <path d="M 190 124 L 194 104 L 226 104 L 230 124"/>
          </g>
          <rect id="heat" x="100" y="292" width="220" height="30" rx="10"/>
          <g id="steam">
            <path d="M 62 130 C 30 106 80 88 50 62"/>
            <path d="M 98 122 C 70 96 118 76 90 44"/>
          </g>
        </svg>
      </div>`;
    const $ = (selector: string) => root.querySelector(selector)!;
    fade(scene, $("h1"), { at: 200, duration: 600 });
    draw(scene, $("#kettle"), { at: 600, duration: 900 });
    rise(scene, $("#heat"), { at: 1500, duration: 500, easing: "ease-out" });
    draw(scene, $("#steam"), { at: 2100, duration: 900 });
  },
};

export default scene;
