import { shape } from "/__kit.js";
import type { SceneLike } from "/__kit.js";
export default {
  mount(root: ShadowRoot, scene: SceneLike) {
    root.innerHTML = `<div style="position:absolute;inset:0;background:var(--color-bg)"><svg id="s" width="640" height="360" viewBox="0 0 640 360"></svg></div>`;
    shape(scene, "labelled-box", { x: 20, y: 20, w: 160, h: 80, fill: "yellow", label: "Pump" }).id = "box";
    shape(scene, "arrow", { x: 200, y: 60, len: 120 }).id = "arrow";
    shape(scene, "node", { x: 380, y: 60, fill: "blue", label: "Host" }).id = "node";
    shape(scene, "cells", { x: 20, y: 130, w: 40, h: 40, c1: "green" }).id = "cells";
    shape(scene, "cog", { x: 500, y: 90, scale: 0.6, fill: "pink" }).id = "cog";
    shape(scene, "lock-key", { x: 20, y: 200, fill: "yellow" }).id = "lock";
    shape(scene, "card", { x: 330, y: 160, w: 120, h: 150, fill: "lilac", label: "Doc" }).id = "card";
    shape(scene, "cable", { x: 480, y: 200, half: 60, step: 30 }).id = "cable";
  },
};
