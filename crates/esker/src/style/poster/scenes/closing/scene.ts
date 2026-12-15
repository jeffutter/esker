// The viewer should understand: the talk is over, and the one thing to remember is "small ships".
// Sample for the poster style: a huge closing line in the accent with a short line under it.
import type { SceneModule } from "../../scene";

const scene: SceneModule = {
  mount(root, scene) {
    root.innerHTML = `
      <style>
        .frame { position: absolute; inset: 0; box-sizing: border-box; padding: var(--margin-safe);
                 display: flex; flex-direction: column; justify-content: center;
                 gap: var(--space-2); color: var(--color-fg); background: var(--color-bg) }
        h1 { margin: 0; display: flex; flex-direction: column;
             font: 400 var(--size-title) / 0.95 var(--font-display); text-transform: uppercase }
        h1 span { display: block }
        h1 .hot { color: var(--color-accent) }
        .sub { margin: 0; font: 700 var(--size-body) var(--font-body) }
      </style>
      <div class="frame">
        <h1><span>Small</span><span class="hot">ships</span></h1>
        <p class="sub">Thank you</p>
      </div>`;
    scene.animate(
      root.querySelector("h1")!,
      [
        { transform: "scale(0.9)", opacity: 0 },
        { transform: "scale(1)", opacity: 1 },
      ],
      { at: 200, duration: 600 },
    );
    scene.animate(root.querySelector(".sub")!, [{ opacity: 0 }, { opacity: 1 }], {
      at: 900,
      duration: 400,
    });
  },
};

export default scene;
