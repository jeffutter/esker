// The viewer should understand: the retry loop stopped after the first timeout because of one
// word, and the fix swaps that word.
// Sample for the terminal style: code on a panel, the removed line on its red fill and the added
// line on its green fill, and the accent bar landing on the change.
import { fade, rise } from "/__kit.js";
import type { SceneModule } from "../../scene";

const scene: SceneModule = {
  mount(root, scene) {
    root.innerHTML = `
      <style>
        .frame { position: absolute; inset: 0; box-sizing: border-box; padding: var(--margin-safe);
                 display: flex; flex-direction: column; justify-content: center;
                 gap: var(--space-3); background: var(--color-bg); color: var(--color-fg) }
        h2 { margin: 0; font: 700 var(--size-heading) var(--font-display);
             font-variant-ligatures: none }
        .panel { background: var(--fill-panel); padding: var(--space-2) 0;
                 border-radius: var(--space-1) }
        .line { position: relative; padding: 0 var(--space-3); white-space: pre;
                font-family: var(--font-mono); font-size: var(--size-body); line-height: 1.5;
                font-variant-ligatures: none; font-feature-settings: "liga" 0, "calt" 0 }
        .added { background: var(--fill-added) }
        .removed { background: var(--fill-removed) }
        .bar { position: absolute; left: 0; top: 0; bottom: 0; opacity: 0;
               width: calc(var(--stroke) * 1.5); background: var(--color-accent) }
      </style>
      <div class="frame">
        <h2>One word ended the retries</h2>
        <div class="panel" id="code">
          <div class="line">for attempt in range(3):</div>
          <div class="line">    try:</div>
          <div class="line">        return fetch(url)</div>
          <div class="line">    except Timeout:</div>
          <div class="line removed" id="old">-       break<i class="bar" id="oldbar"></i></div>
          <div class="line added" id="new">+       continue<i class="bar" id="newbar"></i></div>
        </div>
      </div>`;
    const $ = (selector: string) => root.querySelector(selector)!;
    rise(scene, $("#code"), { at: 300, duration: 600 });
    fade(scene, $("#oldbar"), { at: 1500, duration: 300 });
    scene.animate($("#oldbar"), [{ opacity: 1 }, { opacity: 0 }], { at: 2600, duration: 300 });
    fade(scene, $("#newbar"), { at: 2600, duration: 300 });
    rise(scene, $("#new"), { at: 2600, duration: 500 });
  },
};

export default scene;
