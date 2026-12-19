// The viewer should understand that this video moves on the beat: the bar slides in on beat 3.
import type { SceneModule } from "../../scene";
import { page } from "/__kit.js";

const scene: SceneModule = {
  mount(_root, scene) {
    const content = page(scene, "Intro");
    content.innerHTML = `<p class="body">Bar one, beat three</p><div id="bar" style="width:160px;height:24px;background:var(--fill-blue)"></div>`;
    scene.animate(
      content.querySelector("#bar")!,
      [{ transform: "translateX(-200px)" }, { transform: "translateX(0)" }],
      { at: "beat:3", duration: 250 },
    );
  },
};

export default scene;
