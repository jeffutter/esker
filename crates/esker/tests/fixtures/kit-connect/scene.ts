import { connect } from "/__kit.js";
import type { SceneLike } from "/__kit.js";
export default {
  mount(root: ShadowRoot, scene: SceneLike) {
    root.innerHTML = `<style>:host { --color-fg: #222; --font-body: sans-serif; --size-label: 14px }</style><svg id="s" width="400" height="260" viewBox="0 0 400 260">
      <rect id="a" x="150" y="100" width="100" height="60" fill="#fe6"/>
      <rect id="t" x="180" y="20" width="40" height="30" fill="#8cf"/>
      <rect id="r" x="340" y="110" width="40" height="40" fill="#8cf"/>
      <rect id="b" x="170" y="220" width="60" height="30" fill="#8cf"/>
      <rect id="l" x="10" y="115" width="40" height="30" fill="#8cf"/>
    </svg>`;
    const q = (id: string) => root.getElementById(id)!;
    // Source a, one arrow per target side at two stroke widths.
    connect(scene, q("a"), q("r"), { side: "left", strokeWidth: 2, headSize: 18, label: "go" }).id = "c-r2";
    connect(scene, q("a"), q("r"), { side: "left", strokeWidth: 8 }).id = "c-r8";
    connect(scene, q("a"), q("l"), { side: "right", strokeWidth: 2 }).id = "c-l2";
    connect(scene, q("a"), q("l"), { side: "right", strokeWidth: 8, headSize: 30 }).id = "c-l8";
    connect(scene, q("a"), q("b"), { side: "top", strokeWidth: 2 }).id = "c-b2";
    connect(scene, q("a"), q("b"), { side: "top", strokeWidth: 8 }).id = "c-b8";
    connect(scene, q("a"), q("t"), { side: "bottom", strokeWidth: 2 }).id = "c-t2";
    connect(scene, q("a"), q("t"), { side: "bottom", strokeWidth: 8 }).id = "c-t8";
  },
};
