// The viewer should understand that this scene follows a outro on the beat grid.
import type { SceneModule } from "../../scene";
import { page } from "/__kit.js";

const scene: SceneModule = {
  mount(_root, scene) {
    page(scene, "outro").innerHTML = `<p class="body">outro scene</p>`;
  },
};

export default scene;
