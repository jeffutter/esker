import { page } from "/__kit.js";

export default {
  mount(_root: ShadowRoot, scene: Parameters<typeof page>[0]) {
    const content = page(scene, "Heading");
    content.innerHTML = `
      <style>.own { color: rgb(1, 2, 3); fill: rgb(1, 2, 3) }</style>
      <p id="html-label" class="label fill-pink">HTML label</p>
      <p id="html-own" class="label own">own colour</p>
      <svg viewBox="0 0 1152 300">
        <rect id="plain" x="0" y="0" width="80" height="60"/>
        <rect id="classed" class="fill-pink" x="100" y="0" width="80" height="60"/>
        <rect id="attr" fill="rgb(4, 5, 6)" x="200" y="0" width="80" height="60"/>
        <text id="plain-text" x="0" y="100">plain</text>
        <text id="svg-label" class="label fill-pink" x="200" y="100">label</text>
        <text id="attr-text" fill="rgb(7, 8, 9)" font-size="20" x="400" y="100">attributes</text>
        <text id="own-text" class="muted own" x="600" y="100">own</text>
        <g class="title"><text id="grouped-title" x="0" y="220">group</text></g>
        <g class="fill-pink">
          <rect id="grouped-rect" x="400" y="160" width="80" height="60"/>
          <text id="caption" x="500" y="200">caption</text>
        </g>
        <g class="accent">
          <rect id="accent-rect" x="700" y="160" width="80" height="60"/>
          <text id="accent-text" x="800" y="200">accent</text>
        </g>
      </svg>`;
  },
};
