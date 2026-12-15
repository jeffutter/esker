// The viewer should understand ... (say what this scene shows).
import type { SceneModule } from "../../scene";
import { page } from "/__kit.js";

const scene: SceneModule = {
  mount(_root, scene) {
    // A titled full-canvas page in the style. Draw into `content` with your own HTML, SVG and CSS:
    //   content.innerHTML = `<svg viewBox="0 0 1152 460">
    //     <rect class="fill-blue" x="40" y="40" width="240" height="120"/>
    //     <text class="label" x="40" y="220">name the part</text>
    //   </svg>`;
    // Classes: title, heading, body, label, mono, muted, accent and fill-<name> (`esker docs author`).
    // For anything else use the style's tokens, var(--token), never a raw colour.
    const content = page(scene, "Heading");
  },
};

export default scene;
