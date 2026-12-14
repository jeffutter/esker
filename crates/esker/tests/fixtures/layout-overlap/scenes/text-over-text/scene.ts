// SVG text is never an opaque cover: it paints only its glyph ink, so small text inside the box
// of larger overlapping text still shows through the gaps. This is an overlap finding.
export default {
  mount(root: ShadowRoot) {
    root.innerHTML = `
      <svg width="600" height="200" style="position:absolute;left:100px;top:100px">
        <text id="a" x="20" y="120" font-size="40" fill="#fff">ill</text>
        <text id="b" x="20" y="120" font-size="80" fill="#f00">MMMMMM</text>
      </svg>`;
  },
};
