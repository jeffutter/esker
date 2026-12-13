// Typed against the generated declarations: `schema scene` and `schema kit`.
import { build, fade } from "/__kit.js";
import type { SceneModule } from "../../scene";
import { greeting } from "./helper.ts";

const scene: SceneModule = {
  mount(root, ctx) {
    root.innerHTML = `<h1>${greeting}</h1><svg width="10" height="10"><rect width="10" height="10"/></svg>`;
    const h1 = root.querySelector("h1")!;
    fade(ctx, h1, { at: 100, duration: 300, easing: "ease-out" });
    build(ctx, root.querySelector("svg")!, { at: 400 });
    ctx.animate(h1, [{ opacity: 0 }, { opacity: 1 }], { at: 0, duration: 200 });
    ctx.onSeek((t) => {
      h1.dataset.t = String(t);
    });
  },
  seek(t, ctx) {
    ctx.random();
    void t;
  },
};

export default scene;
