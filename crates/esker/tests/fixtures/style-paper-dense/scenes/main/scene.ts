// A dense technical scene: a title, three columns with headings and body lines, and a labelled
// pipeline. It uses all four size tokens and is laid out to fit 1280x720 at compact density.
export default {
  mount(root: ShadowRoot) {
    root.innerHTML = `
      <style>
        .frame { position: absolute; inset: 0; box-sizing: border-box; padding: var(--margin-safe);
                 display: flex; flex-direction: column; justify-content: space-between;
                 background: var(--color-bg); color: var(--color-fg) }
        h1 { margin: 0; font: 700 var(--size-title)/1 var(--font-display) }
        .cols { display: grid; grid-template-columns: repeat(3, 1fr); gap: var(--space-3) }
        h2 { margin: 0 0 var(--space-1); font: 700 var(--size-heading)/1 var(--font-display) }
        p { margin: 0; font: 400 var(--size-body)/1.35 var(--font-body) }
        .pipe { display: flex; gap: var(--space-2) }
        .pipe span { flex: 1; padding: var(--space-1); text-align: center;
                     border: var(--stroke) solid var(--color-fg); background: var(--fill-blue);
                     font: 400 var(--size-label) var(--font-body) }
      </style>
      <div class="frame">
        <h1 id="title">How a write reaches disk</h1>
        <div class="cols">
          <div><h2 id="heading">Buffer</h2><p id="body">The call copies bytes into the page cache and returns before any I/O.</p></div>
          <div><h2>Journal</h2><p>Metadata is logged first, so a crash replays or drops the whole change.</p></div>
          <div><h2>Flush</h2><p>fsync waits until the device reports the blocks are on stable media.</p></div>
        </div>
        <div class="pipe">
          <span id="label">write()</span><span>page cache</span><span>journal</span><span>block layer</span><span>device</span>
        </div>
      </div>`;
  },
};
