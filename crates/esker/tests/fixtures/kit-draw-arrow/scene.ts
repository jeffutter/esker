import { arrow as markup, build, connect, draw } from "/__kit.js";
import type { SceneLike } from "/__kit.js";
export default {
  mount(root: ShadowRoot, scene: SceneLike) {
    root.innerHTML = `<style>:host { --color-fg: #222; --font-body: sans-serif; --size-label: 14px }</style><svg width="400" height="240" viewBox="0 0 400 240">
      <rect id="a" x="20" y="20" width="60" height="40" fill="#fe6"/><rect id="b" x="300" y="20" width="60" height="40" fill="#8cf"/>
      <rect id="c" x="20" y="100" width="60" height="40" fill="#fe6"/><rect id="d" x="300" y="100" width="60" height="40" fill="#8cf"/>
      <rect id="e" x="20" y="180" width="60" height="40" fill="#fe6"/><rect id="f" x="300" y="180" width="60" height="40" fill="#8cf"/>
      <g id="wrap"></g>
    </svg>`;
    const q = (id: string) => root.getElementById(id)!;
    const arrow = (id: string, from: string, to: string) => {
      const g = connect(scene, q(from), q(to), { strokeWidth: 6, label: "go" });
      g.id = id;
      return g;
    };
    const o = { at: 250, duration: 1000 };
    draw(scene, arrow("drawn", "a", "b"), o);
    build(scene, arrow("built", "c", "d"), o);
    q("wrap").appendChild(arrow("wrapped", "e", "f"));
    draw(scene, q("wrap"), o);
    root.querySelector("svg")!.insertAdjacentHTML("beforeend", markup([80, 70], [300, 70], { id: "markup", label: "go" }));
    draw(scene, q("markup"), o);
  },
};
