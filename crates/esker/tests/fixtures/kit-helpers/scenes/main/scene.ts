// Every helper that places a label, in one frame that `esker layout` must find clean.
import { arrow, box, connect, flow, page } from "/__kit.js";
import type { SceneLike } from "/__kit.js";
export default {
  mount(_root: ShadowRoot, scene: SceneLike) {
    const content = page(scene, "Helpers");
    content.innerHTML = `<svg viewBox="0 0 1152 460">
      ${box(40, 40, 240, 100, "web server", { id: "web" })}
      ${box(760, 40, 240, 100, "database\n(primary) <1>", { fill: "blue", id: "db" })}
      ${arrow([280, 90], [760, 90], { id: "across", label: "query" })}
      ${arrow([160, 140], [160, 340], { id: "down", label: "writes a log line" })}
      ${box(40, 340, 240, 100, "disk", { class: "fill-pink", id: "disk" })}
      ${box(760, 340, 240, 100, "replica", { class: "muted", id: "replica" })}
      ${arrow([760, 140], [480, 340], { id: "diagonal", label: "a slanting label", class: "accent" })}
      ${box(360, 340, 240, 100, undefined, { id: "empty" })}
      <path id="wire" d="M280 120 H760"/>
    </svg>`;
    const q = (id: string) => content.querySelector(`#${id}`)!;
    connect(scene, q("db"), q("replica"), { label: "copies" }).id = "joined";
    flow(scene, q("wire"), { at: 0 });
  },
};
