// Times are milliseconds from the start of the scene. Named cues from narration.xml (the
// <mark> elements) work here too: `scene.at("subtitle+0.3s")` gives a cue's ms. Kit effects take
// numbers, so pass `{ at: scene.at("subtitle") }` (only `scene.animate` accepts a string itself).
import { fade, rise } from "/__kit.js";
import type { SceneModule } from "../../scene";

const scene: SceneModule = {
  mount(root, scene) {
    root.innerHTML = `
      <style>
        .frame { position: absolute; inset: 0; display: flex; flex-direction: column;
                 align-items: center; justify-content: center; gap: 24px;
                 background: #12263a; color: #f4f1de; font-family: system-ui, sans-serif }
        h1 { margin: 0; font-size: 72px }
        p { margin: 0; font-size: 36px; color: #9ec1d9 }
      </style>
      <div class="frame"><h1>A sample explainer</h1><p>Three scenes, one cue</p></div>`;
    fade(scene, root.querySelector("h1")!, { at: 200, duration: 600 });
    rise(scene, root.querySelector("p")!, { at: scene.at("subtitle"), duration: 600, easing: "ease-out" });
  },
};

export default scene;
