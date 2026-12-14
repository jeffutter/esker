// Text hidden behind an opaque element is reported under `covered`, not as an overlap: SVG
// text under an opaque rect, and HTML text under an opaque, text-bearing box.
export default {
  mount(root: ShadowRoot) {
    root.innerHTML = `
      <style>
        div, p { position: absolute; margin: 0; font: 60px sans-serif; color: #fff }
      </style>
      <svg width="400" height="200" style="position:absolute;left:100px;top:100px">
        <text id="zero" x="20" y="120" font-size="80" fill="#fff">0</text>
        <text id="one" x="20" y="120" font-size="80" fill="#f00">1</text>
        <rect x="0" y="0" width="300" height="180" fill="#00c"/>
      </svg>
      <p id="hidden" style="left:600px;top:200px">Hidden</p>
      <p id="cover" style="left:580px;top:190px;width:400px;height:120px;background:#c00">Cover</p>`;
  },
};
