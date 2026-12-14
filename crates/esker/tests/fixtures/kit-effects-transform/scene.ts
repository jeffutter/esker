import { pop, rise, swing } from "/__kit.js";
import type { SceneLike } from "/__kit.js";

// Each element with an effect has a twin without one, `<id>-still`, at the same place.
const at = { at: 250, duration: 600 };
const own = "rotate(20) scale(1.5)";
const centred = "transform-box: fill-box; transform-origin: center";

export default {
  mount(root: ShadowRoot, scene: SceneLike) {
    root.innerHTML = `<style>div { position: absolute; left: 260px; top: 150px; width: 80px; height: 40px; background: #999; transform: rotate(10deg) } i { position: absolute; left: 50%; top: 0 }</style><svg width="400" height="240" viewBox="0 0 400 240"></svg><div id="html-still"><i></i></div><div id="html"><i></i></div>`;
    const svg = root.querySelector("svg")!;
    const group = (id: string, x: number, y: number, style: string) =>
      svg.insertAdjacentHTML("beforeend", `<g id="${id}" transform="translate(${x} ${y}) ${own}" style="${style}"><rect x="10" y="6" width="60" height="40"/></g>`);
    for (const [id, x, y, effect, style] of [
      ["pop", 60, 20, pop, ""],
      ["swing", 220, 20, swing, ""],
      ["pop-css", 60, 130, pop, centred],
      ["swing-css", 180, 130, swing, centred],
    ] as const) {
      group(`${id}-still`, x, y, style);
      group(id, x, y, style);
      effect(scene, svg.querySelector(`#${id}`)!, at);
    }
    // The child is held at rise's start state while the group is measured for pop's pivot.
    for (const id of ["nested-still", "nested"]) {
      group(id, 300, 80, "");
      rise(scene, svg.querySelector(`#${id} rect`)!, at);
    }
    pop(scene, svg.querySelector("#nested")!, at);
    swing(scene, root.getElementById("html")!, at);
  },
};
