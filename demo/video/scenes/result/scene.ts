// The viewer should understand: this is the video the agent just made, played back.
import type { SceneModule } from "../../scene";
import { page } from "/__kit.js";
import { pad, show } from "../lib/frames.ts";
import { COUNT } from "./count.ts";

const FPS = 15;
const START = 700;
let img: HTMLImageElement;

const scene: SceneModule = {
  mount(_root, _scene) {
    const content = page(_scene);
    content.innerHTML = `
      <h2 class="heading" style="margin: 0 0 24px">The video it made</h2>
      <img id="pic" alt="" style="display: block; width: 768px; border-radius: 8px; border: 2px solid var(--color-muted)">`;
    img = content.querySelector("#pic") as HTMLImageElement;
  },
  async seek(t) {
    const i = Math.max(0, Math.min(COUNT - 1, Math.floor(((t - START) / 1000) * FPS)));
    await show(img, `frames/${pad(i)}.png`);
  },
};

export default scene;
