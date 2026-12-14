// The viewer should understand: steam warms a two-metal strip, the strip bends, and the bend
// opens the contact that feeds the element.
// Sample for the paper style: the same part twice, before and after, and the second one changes
// in front of the viewer. Heat is pink; the accent marks the part that moves.
import { fade, fadeOut, rise } from "/__kit.js";
import type { SceneModule } from "../../scene";

const FLAT = "M 90 150 Q 210 150 330 150";
const BENT = "M 90 150 Q 210 150 330 70";

const COIL = "M 100 290 q 17 -34 34 0 t 34 0 t 34 0 t 34 0 t 34 0 t 30 0";

// One switch: a wire in, the strip fixed at its left end, the contact under its free end, and the
// element on the other side of the contact.
const circuit = (x: number) => `
  <g transform="translate(${x} 0)">
    <path d="M 20 150 L 90 150 M 90 118 L 90 178"/>
    <path d="M 330 170 L 330 290 L 300 290"/>
    <circle cx="330" cy="164" r="8"/>
    <path d="M 100 290 L 40 290"/>
    <path d="${COIL}"/>
  </g>`;
// Two metals bonded face to face. `.layer` paths are the ones that bend.
const strip = (x: number, id: string) => `
  <g id="${id}" transform="translate(${x} 0)">
    <path class="layer upper" transform="translate(0 -10)" d="${FLAT}"/>
    <path class="layer lower" d="${FLAT}"/>
  </g>`;
// The element while it is hot: a graphite line with the heat colour inside.
const hot = (x: number, id: string) => `
  <g id="${id}" transform="translate(${x} 0)">
    <path class="outline" d="${COIL}"/>
    <path class="core" d="${COIL}"/>
  </g>`;

const scene: SceneModule = {
  mount(root, scene) {
    root.innerHTML = `
      <style>
        .frame { position: absolute; inset: 0; box-sizing: border-box; padding: var(--margin-safe);
                 display: flex; flex-direction: column; align-items: center; gap: var(--space-3);
                 background: var(--color-bg); color: var(--color-fg) }
        h2 { margin: 0; font: 700 var(--size-heading) var(--font-display) }
        svg { flex: 1; min-height: 0; width: 100%; fill: none; stroke: var(--color-fg);
              stroke-width: var(--stroke); stroke-linecap: round; stroke-linejoin: round }
        .layer { stroke-width: calc(var(--stroke) * 2) }
        .upper { stroke: var(--color-muted) }
        .lower { stroke: var(--color-accent) }
        .outline { stroke-width: calc(var(--stroke) * 5) }
        .core { stroke: var(--fill-pink); stroke-width: calc(var(--stroke) * 3) }
        .heat { fill: var(--fill-pink) }
        text { font: 400 var(--size-label) var(--font-body); fill: var(--color-fg); stroke: none;
               text-anchor: middle }
      </style>
      <div class="frame">
        <h2>The strip that switches it off</h2>
        <svg viewBox="0 0 1000 420">
          ${circuit(40)}
          ${circuit(560)}
          ${strip(40, "still")}
          ${strip(560, "bending")}
          ${hot(40, "on")}
          ${hot(560, "off")}
          <g id="steam" transform="translate(560 0)">
            <path class="heat" d="M 170 180 l 18 22 h -10 v 30 h -16 v -30 h -10 z"/>
            <path class="heat" d="M 240 180 l 18 22 h -10 v 30 h -16 v -30 h -10 z"/>
          </g>
          <text x="250" y="380">on: the contact is closed</text>
          <text id="after" x="770" y="380">off: the strip has bent away</text>
        </svg>
      </div>`;
    const $ = (selector: string) => root.querySelector(selector)!;
    rise(scene, $("#steam"), { at: 1200, duration: 700 });
    root.querySelectorAll("#bending .layer").forEach((layer) => {
      scene.animate(layer, [{ d: `path("${FLAT}")` }, { d: `path("${BENT}")` }], {
        at: 2000,
        duration: 700,
        easing: "ease-in-out",
      });
    });
    fadeOut(scene, $("#off"), { at: 2700, duration: 600 });
    fade(scene, $("#after"), { at: 2900, duration: 500 });
  },
};

export default scene;
