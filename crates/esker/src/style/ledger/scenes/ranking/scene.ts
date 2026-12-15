// The viewer should understand: every region improved from last year to this year, and the west
// improved the most.
// Sample for the ledger style: a pair of bars per row, the subject row in the accent.
import type { SceneModule } from "../../scene";

const scene: SceneModule = {
  mount(root, scene) {
    root.innerHTML = `
      <style>
        .frame { position: absolute; inset: 0; box-sizing: border-box; padding: var(--margin-safe);
                 display: flex; flex-direction: column; justify-content: center;
                 gap: var(--space-3); color: var(--color-fg); background: var(--color-bg) }
        h2 { margin: 0; font: 700 var(--size-heading) var(--font-display) }
        .rows { display: flex; flex-direction: column; gap: var(--space-3) }
        .row { display: grid; grid-template-columns: 200px 1fr; align-items: center;
               gap: var(--space-2) }
        .name { font: 400 var(--size-body) var(--font-body) }
        .pair { display: flex; flex-direction: column; gap: var(--space-1) }
        .track { display: flex; align-items: center; gap: var(--space-2) }
        .bar { height: 32px; background: var(--fill-bar); transform-origin: left center }
        .value { font: 400 var(--size-label) var(--font-body); color: var(--color-muted);
                 white-space: nowrap }
        .now .value { font-weight: 700; color: var(--color-fg) }
        .row.hot .now .bar { background: var(--color-accent) }
        .row.hot .name, .row.hot .now .value { color: var(--color-accent); font-weight: 700 }
        .note { margin: 0; font: 400 var(--size-label) var(--font-body); color: var(--color-muted) }
      </style>
      <div class="frame">
        <h2>The west gained the most</h2>
        <div class="rows">
          <div class="row"><div class="name">North</div><div class="pair">
            <div class="track before"><div class="bar" style="width:380px"></div><div class="value">3.1 M last year</div></div>
            <div class="track now"><div class="bar" style="width:440px"></div><div class="value">3.6 M</div></div></div></div>
          <div class="row"><div class="name">South</div><div class="pair">
            <div class="track before"><div class="bar" style="width:300px"></div><div class="value">2.5 M last year</div></div>
            <div class="track now"><div class="bar" style="width:350px"></div><div class="value">2.9 M</div></div></div></div>
          <div class="row hot"><div class="name">West</div><div class="pair">
            <div class="track before"><div class="bar" style="width:240px"></div><div class="value">2.0 M last year</div></div>
            <div class="track now"><div class="bar" style="width:470px"></div><div class="value">3.9 M</div></div></div></div>
        </div>
        <p class="note">Active users, millions. The upper bar is last year.</p>
      </div>`;
    const bars = [...root.querySelectorAll(".bar")];
    bars.forEach((bar, i) => {
      const at = 300 + i * 400;
      scene.animate(bar, [{ transform: "scaleX(0)" }, { transform: "scaleX(1)" }], {
        at,
        duration: 500,
      });
    });
  },
};

export default scene;
