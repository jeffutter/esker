// A gradient-filled rect is drawn after the label in the same svg and covers part of it: a
// text-media finding naming both. The computed fill is url(..), not a colour.
export default {
  mount(root: ShadowRoot) {
    root.innerHTML = `
      <svg width="400" height="300" style="position:absolute;left:100px;top:100px">
        <defs>
          <linearGradient id="g">
            <stop offset="0" stop-color="#f00"/>
            <stop offset="1" stop-color="#00f"/>
          </linearGradient>
        </defs>
        <text id="label" x="50" y="150" font-size="40" fill="#fff">Label</text>
        <rect id="x" x="60" y="100" width="80" height="80" fill="url(#g)"/>
      </svg>`;
  },
};
