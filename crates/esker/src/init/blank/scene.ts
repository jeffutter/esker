// The viewer should understand ... (say what this scene shows).
import type { SceneModule } from "../../scene";

const scene: SceneModule = {
  mount(root) {
    // Draw inside .frame. Use the style's tokens, var(--token), never a raw colour.
    root.innerHTML = `
      <style>
        .frame { position: absolute; inset: 0; background: var(--color-bg) }
      </style>
      <div class="frame"></div>`;
  },
};

export default scene;
