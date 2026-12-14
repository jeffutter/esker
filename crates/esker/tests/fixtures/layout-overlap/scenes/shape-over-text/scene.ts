// A red circle is drawn after the label in the same svg and covers part of it: a text-media
// finding naming both. The circle is see-through, so it is not an opaque cover.
export default {
  mount(root: ShadowRoot) {
    root.innerHTML = `
      <svg width="400" height="300" style="position:absolute;left:100px;top:100px">
        <text id="label" x="50" y="150" font-size="40" fill="#fff">Label</text>
        <circle id="x" cx="100" cy="140" r="40" fill="#f00" fill-opacity="0.5"/>
      </svg>`;
  },
};
