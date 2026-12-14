import { pop, rise, shape, swing } from "/__kit.js";
import type { SceneLike } from "/__kit.js";
export default {
  mount(root: ShadowRoot, scene: SceneLike) {
    root.innerHTML = `<style>:host { --fill-yellow: #fe6; --color-fg: #222; --stroke: 4px; --size-label: 24px; --font-body: sans-serif }</style><svg width="400" height="240" viewBox="0 0 400 240"></svg>`;
    const a = shape(scene, "labelled-box", { x: 20, y: 40, w: 160, h: 100, label: "Rise" });
    a.id = "a";
    rise(scene, a, { at: 250, duration: 600 });
    const b = shape(scene, "labelled-box", { x: 220, y: 40, w: 160, h: 100, label: "Pop" });
    b.id = "b";
    pop(scene, b, { at: 250, duration: 600 });
    const c = shape(scene, "labelled-box", { x: 20, y: 160, w: 90, h: 60, label: "Swing" });
    c.id = "c";
    swing(scene, c, { at: 250, duration: 600 });
    // d, e and f are placed by their own transform attribute, with no shape() wrapper.
    const svg = root.querySelector("svg")!;
    for (const [id, x, effect] of [["d", 130, pop], ["e", 220, rise], ["f", 310, swing]] as const) {
      svg.insertAdjacentHTML("beforeend", `<g id="${id}" transform="translate(${x} 160)"><rect width="70" height="60"/></g>`);
      effect(scene, svg.querySelector(`#${id}`)!, { at: 250, duration: 600 });
    }
  },
};
