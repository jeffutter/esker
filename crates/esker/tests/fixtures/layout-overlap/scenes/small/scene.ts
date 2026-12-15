// Three texts drawn below 24px: a CSS size, an svg font scaled down by its viewBox and text
// shrunk by a CSS transform. The last one is exactly 24px and is not a finding.
export default {
  mount(root: ShadowRoot) {
    root.innerHTML = `
      <style>
        div { position: absolute; margin: 0; font-family: sans-serif; color: #fff }
      </style>
      <div id="css" style="left:40px;top:40px;font-size:18px">Eighteen pixels</div>
      <svg id="vb" viewBox="0 0 800 200" width="400" height="100" style="position:absolute;left:40px;top:200px">
        <text x="10" y="100" font-size="30" fill="#fff">Half size by viewBox</text>
      </svg>
      <div id="tf" style="left:40px;top:400px;font-size:40px;transform:scale(0.5);transform-origin:0 0">Half size by transform</div>
      <div id="exact" style="left:600px;top:40px;font-size:24px">Exactly 24</div>`;
  },
};
