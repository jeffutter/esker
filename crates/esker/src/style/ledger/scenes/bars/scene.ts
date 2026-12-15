// The viewer should understand: the new build is the fastest of four, at 42 ms against 118 ms for
// the slowest.
// Sample for the ledger style: horizontal bars with labelled values, the subject in the accent.
import type { SceneModule } from "../../scene";

const scene: SceneModule = {
  mount(root, scene) {
    root.innerHTML = `
      <style>
        .frame { position: absolute; inset: 0; box-sizing: border-box; padding: var(--margin-safe);
                 display: flex; flex-direction: column; justify-content: center;
                 gap: var(--space-3); color: var(--color-fg); background: var(--color-bg) }
        h2 { margin: 0; font: 700 var(--size-heading) var(--font-display) }
        .rows { display: flex; flex-direction: column; gap: var(--space-2) }
        .row { display: grid; grid-template-columns: 360px 1fr; align-items: center;
               gap: var(--space-2) }
        .name { font: 400 var(--size-body) var(--font-body) }
        .track { display: flex; align-items: center; gap: var(--space-2) }
        .bar { height: 56px; background: var(--fill-bar); transform-origin: left center }
        .value { font: 700 var(--size-body) var(--font-body); white-space: nowrap }
        .row.hot .bar { background: var(--color-accent) }
        .row.hot .name, .row.hot .value { color: var(--color-accent); font-weight: 700 }
        .note { margin: 0; font: 400 var(--size-label) var(--font-body); color: var(--color-muted) }
      </style>
      <div class="frame">
        <h2>The new build answers in 42 ms</h2>
        <div class="rows">
          <div class="row"><div class="name">Build 1.0</div>
            <div class="track"><div class="bar" style="width:640px"></div><div class="value">118 ms</div></div></div>
          <div class="row"><div class="name">Build 1.1</div>
            <div class="track"><div class="bar" style="width:520px"></div><div class="value">97 ms</div></div></div>
          <div class="row"><div class="name">Build 1.2</div>
            <div class="track"><div class="bar" style="width:350px"></div><div class="value">65 ms</div></div></div>
          <div class="row hot"><div class="name">Build 2.0</div>
            <div class="track"><div class="bar" style="width:228px"></div><div class="value">42 ms</div></div></div>
        </div>
        <p class="note">Median response time, lower is better</p>
      </div>`;
    const rows = [...root.querySelectorAll(".row")];
    rows.forEach((row, i) => {
      const at = 300 + i * 500; // the value is always shown; only the bar grows
      scene.animate(
        row.querySelector(".bar")!,
        [{ transform: "scaleX(0)" }, { transform: "scaleX(1)" }],
        { at, duration: 600 },
      );
    });
  },
};

export default scene;
