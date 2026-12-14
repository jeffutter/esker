import { connect, pop, rise } from "/__kit.js";
import type { SceneLike } from "/__kit.js";
export default {
  mount(root: ShadowRoot, scene: SceneLike) {
    // One row per case, each arrow level so that its head is axis aligned.
    root.innerHTML = `<style>:host { --color-fg: #222 }</style><svg id="s" width="400" height="260" viewBox="0 0 400 260">
      <rect id="a1" x="40" y="10" width="60" height="30" fill="#fe6"/><rect id="popped" x="300" y="10" width="60" height="30" fill="#8cf"/>
      <rect id="a2" x="40" y="60" width="60" height="30" fill="#fe6"/><rect id="risen" x="300" y="60" width="60" height="30" fill="#8cf"/>
      <rect id="a3" x="40" y="110" width="60" height="30" fill="#fe6"/><g id="parent"><rect id="inparent" x="300" y="110" width="60" height="30" fill="#8cf"/></g>
      <rect id="a4" x="40" y="160" width="60" height="30" fill="#fe6"/><g id="group"><rect id="child" x="300" y="160" width="60" height="30" fill="#8cf"/></g>
      <rect id="source" x="40" y="210" width="60" height="30" fill="#fe6"/><rect id="t5" x="300" y="210" width="60" height="30" fill="#8cf"/>
    </svg>`;
    const q = (id: string) => root.getElementById(id)!;
    // Every effect runs before connect() measures.
    for (const id of ["popped", "parent", "child", "source"]) pop(scene, q(id));
    rise(scene, q("risen"));
    connect(scene, q("a1"), q("popped"), { side: "left" }).id = "c-popped";
    connect(scene, q("a2"), q("risen"), { side: "left" }).id = "c-risen";
    connect(scene, q("a3"), q("inparent"), { side: "left" }).id = "c-inparent";
    connect(scene, q("a4"), q("group"), { side: "left" }).id = "c-group";
    connect(scene, q("source"), q("t5"), { side: "left" }).id = "c-source";
  },
};
