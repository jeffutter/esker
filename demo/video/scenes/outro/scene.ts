// The viewer should understand: how to start, and where to get esker.
import type { SceneModule } from "../../scene";
import { fade, page, rise } from "/__kit.js";

const scene: SceneModule = {
  mount(_root, scene) {
    const content = page(scene);
    content.innerHTML = `
      <h2 class="heading" style="margin: 0 0 32px">Make your first video</h2>
      <pre id="code" class="mono" style="margin: 0; padding: 32px 48px; background: var(--fill-panel); border-radius: 12px; font-size: 32px; line-height: 1.5; font-variant-ligatures: none; text-align: left"><span class="muted">$</span> esker init demo
<span class="muted">$</span> esker check demo
<span class="muted">$</span> esker render demo</pre>
      <p id="url" class="body accent" style="margin: 40px 0 0">github.com/jeffutter/esker</p>`;
    const q = (id: string) => content.querySelector(id) as Element;
    rise(scene, q("#code"), { at: 300 });
    fade(scene, q("#url"), { at: 1600 });
  },
};

export default scene;
