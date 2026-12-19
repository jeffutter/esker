// The viewer should understand that this scene follows a drop on the beat grid.
import type { SceneModule } from "../../scene";
import { page } from "/__kit.js";

const scene: SceneModule = {
  mount(_root, scene) {
    page(scene, "drop").innerHTML = `<p class="body">drop scene</p>`;
  },
};

export default scene;
