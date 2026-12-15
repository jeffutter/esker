// The viewer should understand: esker makes videos, and an agent can drive it.
import type { SceneModule } from "../../scene";
import { fade, page, rise } from "/__kit.js";

const scene: SceneModule = {
  mount(_root, scene) {
    const content = page(scene);
    content.innerHTML = `
      <h1 class="title" id="name" style="font-size: 120px; margin: 0">esker</h1>
      <p class="body" id="line" style="margin: 24px 0 0">Narrated videos from HTML scenes.</p>
      <p class="body accent" id="sub" style="margin: 16px 0 0">Your agent writes them. The CLI checks them.</p>`;
    const q = (id: string) => content.querySelector(id) as Element;
    rise(scene, q("#name"), { at: 200 });
    rise(scene, q("#line"), { at: 1100 });
    fade(scene, q("#sub"), { at: 4200, duration: 300 });
  },
};

export default scene;
