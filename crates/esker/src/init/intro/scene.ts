// Colours, fonts and sizes come from the project's style (video.toml `style`, tokens in
// styles/<name>/tokens.css): write var(--token), never a raw colour.
// Times are milliseconds from the start of the scene. Named cues from narration.xml (the
// <mark> elements) work here too: `scene.animate` and the kit effects both take a cue string such
// as "subtitle+0.3s"; `scene.at("subtitle")` gives a cue's ms when you need the number.
import { fade, rise } from "/__kit.js";
import type { SceneModule } from "../../scene";

const scene: SceneModule = {
  mount(root, scene) {
    root.innerHTML = `
      <style>
        .frame { position: absolute; inset: 0; display: flex; flex-direction: column;
                 align-items: center; justify-content: center; gap: 24px;
                 background: var(--color-bg); color: var(--color-fg) }
        h1 { margin: 0; font: 700 var(--size-title) var(--font-display) }
        p { margin: 0; font: 400 var(--size-body) var(--font-body); color: var(--color-muted) }
      </style>
      <div class="frame"><h1>A sample esker</h1><p>Three scenes, one cue</p></div>`;
    fade(scene, root.querySelector("h1")!, { at: 200, duration: 600 });
    rise(scene, root.querySelector("p")!, { at: "subtitle", duration: 600, easing: "ease-out" });
  },
};

export default scene;
