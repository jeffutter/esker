// The viewer should understand: the element heats the water at the bottom, the warm water rises,
// and at boiling point bubbles of steam form there and float up.
// Sample for the paper style: a cutaway whose insides move. Heat is pink; everything else is an
// unfilled outline. The labels are text in the same svg, written after the shapes.
import { draw, fade } from "/__kit.js";
import type { SceneModule } from "../../scene";

const scene: SceneModule = {
  mount(root, scene) {
    // Each warm plume and bubble starts at the element and climbs towards the surface.
    const plumes = [360, 450, 540]
      .map((x) => `<path class="plume" d="M ${x} 330 l 18 22 h -10 v 24 h -16 v -24 h -10 z"/>`)
      .join("");
    const bubbles = Array.from({ length: 9 }, (_, i) => {
      const x = 345 + i * 27 + scene.random() * 12;
      return `<circle class="bubble" cx="${x}" cy="380" r="${7 + scene.random() * 7}"/>`;
    }).join("");
    root.innerHTML = `
      <style>
        .frame { position: absolute; inset: 0; box-sizing: border-box; padding: var(--margin-safe);
                 display: flex; flex-direction: column; align-items: center; gap: var(--space-3);
                 background: var(--color-bg); color: var(--color-fg) }
        h2 { margin: 0; font: 700 var(--size-heading) var(--font-display) }
        svg { flex: 1; min-height: 0; width: 100%; fill: none; stroke: var(--color-fg);
              stroke-width: var(--stroke); stroke-linecap: round; stroke-linejoin: round }
        .plume { fill: var(--fill-pink) }
        /* A pastel line reads weakly on paper, so the element is a graphite line with pink inside. */
        .outline { stroke-width: calc(var(--stroke) * 5) }
        .core { stroke: var(--fill-pink); stroke-width: calc(var(--stroke) * 3) }
        .leader { stroke: var(--color-muted) }
        text { font: 400 var(--size-label) var(--font-body); fill: var(--color-fg); stroke: none }
      </style>
      <div class="frame">
        <h2>Heat starts at the bottom</h2>
        <svg viewBox="0 0 1000 460">
          <g id="kettle">
            <path d="M 280 40 L 320 440 L 600 440 L 640 40"/>
            <path d="M 620 80 C 740 80 740 280 610 270"/>
            <path d="M 287 110 L 212 46 L 232 30 L 282 58"/>
          </g>
          <path id="water" d="M 292 150 q 42 -16 84 0 t 84 0 t 84 0 t 84 0"/>
          ${plumes}
          ${bubbles}
          <g id="element">
            <path class="outline" d="M 340 408 q 20 -30 40 0 t 40 0 t 40 0 t 40 0 t 40 0 t 40 0"/>
            <path class="core" d="M 340 408 q 20 -30 40 0 t 40 0 t 40 0 t 40 0 t 40 0 t 40 0"/>
          </g>
          <g id="labels">
            <path class="leader" d="M 250 405 L 325 405"/>
            <path class="leader" d="M 250 290 L 345 330"/>
            <path class="leader" d="M 750 190 L 570 210"/>
            <text x="240" y="415" text-anchor="end">element</text>
            <text x="240" y="290" text-anchor="end">warm water</text>
            <text x="762" y="200">steam bubbles</text>
          </g>
        </svg>
      </div>`;
    const $ = (selector: string) => root.querySelector(selector)!;
    draw(scene, $("#kettle"), { at: 200, duration: 900 });
    draw(scene, $("#water"), { at: 800, duration: 500 });
    draw(scene, $("#element"), { at: 1100, duration: 600 });
    root.querySelectorAll(".plume").forEach((plume, i) => {
      scene.animate(
        plume,
        [
          { transform: "translateY(0)", opacity: 0 },
          { opacity: 1, offset: 0.3 },
          { transform: "translateY(-130px)", opacity: 0 },
        ],
        { at: 1700 + i * 300, duration: 1600 },
      );
    });
    root.querySelectorAll(".bubble").forEach((bubble) => {
      const rise = 200 + scene.random() * 20;
      scene.animate(
        bubble,
        [
          { transform: "translateY(0)", opacity: 0 },
          { opacity: 1, offset: 0.2 },
          { transform: `translateY(-${rise}px)`, opacity: 1 },
        ],
        { at: 2400 + scene.random() * 900, duration: 1400, easing: "ease-in" },
      );
    });
    fade(scene, $("#labels"), { at: 1600, duration: 600 });
  },
};

export default scene;
