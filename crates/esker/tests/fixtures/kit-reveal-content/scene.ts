import { build, draw } from "/__kit.js";
import type { SceneLike } from "/__kit.js";

// Everything a group can paint besides outlines: a filled rect, text, an element with its own
// opacity, an image, and a marker on a round-capped line.
const PIXEL = "data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' width='8' height='8'%3E%3Crect width='8' height='8' fill='%23c33'/%3E%3C/svg%3E";
const group = (id: string, x: number) => `<g id="${id}">
	<rect class="box" x="${x}" y="40" width="140" height="90" fill="#e83" fill-opacity="0.5" stroke="#620" stroke-width="8" stroke-linecap="round"/>
	<text class="label" x="${x + 70}" y="90" text-anchor="middle" font-size="24">Label</text>
	<text class="faint" x="${x + 70}" y="155" text-anchor="middle" font-size="24" opacity="0.7">Faint</text>
	<image x="${x + 10}" y="50" width="24" height="24" href="${PIXEL}"/>
	<line x1="${x}" y1="200" x2="${x + 120}" y2="200" stroke="#036" stroke-width="8" stroke-linecap="round" marker-end="url(#dot)"/>
</g>`;

export default {
	mount(root: ShadowRoot, scene: SceneLike) {
		root.innerHTML = `<svg width="400" height="240" viewBox="0 0 400 240"><defs><marker id="dot" viewBox="0 0 10 10" refX="5" refY="5" markerWidth="3" markerHeight="3"><circle cx="5" cy="5" r="5" fill="#2a6"/></marker></defs>${group("drawn", 20)}${group("built", 220)}</svg>`;
		draw(scene, root.getElementById("drawn")!, { at: 250, duration: 1000 });
		build(scene, root.getElementById("built")!, { at: 250, duration: 1000 });
	},
};
