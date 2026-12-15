// The viewer should understand: this is the opening of a talk called "Ship it small".
// Sample for the poster style: a huge uppercase title, one line in the accent, sliding in by line.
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
        <h1><span>Ship</span><span class="hot">it</span><span>small</span></h1>
        <p class="sub">A talk about changes you can undo</p>
      </div>`;
    [...root.querySelectorAll("h1 span")].forEach((line, i) => {
      scene.animate(
        line,
        [
          { transform: "translateX(-120px)", opacity: 0 },
          { transform: "translateX(0)", opacity: 1 },
        ],
        { at: 200 + i * 350, duration: 500 },
      );
    });
  },
};

export default scene;
