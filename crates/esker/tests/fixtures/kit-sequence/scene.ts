// Several animations on one element. In each case the first starts at 250 and the second at 1250,
// both 500 long (except "tie", where both start at 250).
import { fade, fadeOut, rise, swing } from "/__kit.js";
import type { SceneLike } from "/__kit.js";
export default {
  mount(root: ShadowRoot, scene: SceneLike) {
    const box = (id: string) => `<div id="${id}" style="width:80px;height:80px;background:#37c"></div>`;
    root.innerHTML = `<div style="display:flex;gap:20px;margin:60px 0">${["fades", "moves", "reversed", "mixed", "swung", "tie"].map(box).join("")}</div>`;
    const $ = (id: string) => root.getElementById(id)!;
    const x = (px: number) => `translateX(${px}px)`;
    const first = { at: 250, duration: 500 };
    const second = { at: 1250, duration: 500 };

    fade(scene, $("fades"), first);
    fadeOut(scene, $("fades"), second);

    scene.animate($("moves"), [{ transform: x(20) }, { transform: x(100) }], first);
    scene.animate($("moves"), [{ transform: x(200) }, { transform: x(300) }], second);
    scene.animate($("reversed"), [{ transform: x(200) }, { transform: x(300) }], second);
    scene.animate($("reversed"), [{ transform: x(20) }, { transform: x(100) }], first);

    // The later call also has a property that the earlier one does not.
    scene.animate($("mixed"), [{ opacity: 0.2 }, { opacity: 0.6 }], first);
    scene.animate(
      $("mixed"),
      [
        { opacity: 0.8, transform: "translateY(40px)" },
        { opacity: 1, transform: "translateY(0px)" },
      ],
      second,
    );

    // Two composite "add" transforms.
    rise(scene, $("swung"), first);
    swing(scene, $("swung"), second);

    scene.animate($("tie"), [{ transform: x(1) }, { transform: x(10) }], first);
    scene.animate($("tie"), [{ transform: x(2) }, { transform: x(50) }], first);
  },
};
