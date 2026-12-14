// A half-transparent cover does not hide the text under it: still an overlap finding.
export default {
  mount(root: ShadowRoot) {
    root.innerHTML = `
      <style>
        div, p { position: absolute; margin: 0; font: 60px sans-serif; color: #fff }
      </style>
      <p id="under" style="left:600px;top:200px">Visible</p>
      <p id="glass" style="left:580px;top:190px;width:400px;height:120px;background:#c00;opacity:.5">Glass</p>
      <svg width="400" height="200" style="position:absolute;left:100px;top:100px">
        <text id="zero" x="20" y="120" font-size="80" fill="#fff">0</text>
        <text id="one" x="20" y="120" font-size="80" fill="#f00" fill-opacity=".5">1</text>
      </svg>`;
  },
};
