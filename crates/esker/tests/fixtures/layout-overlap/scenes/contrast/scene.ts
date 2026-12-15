// Low contrast: normal text (also small), large text, bold large text, svg text on a rect, text
// over a translucent layer that composites to a low ratio. Each fails its own threshold.
export default {
  mount(root: ShadowRoot) {
    root.innerHTML = `
      <style>
        div { position: absolute; margin: 0; font-family: sans-serif }
      </style>
      <div id="normal" style="left:40px;top:40px;font-size:20px;color:#777;background:#888">Grey on grey</div>
      <div id="large" style="left:40px;top:100px;font-size:40px;color:#999;background:#aaa">Large grey</div>
      <div id="bold" style="left:40px;top:180px;font-size:20px;font-weight:700;color:#999;background:#aaa">Bold grey</div>
      <div id="layered" style="left:40px;top:240px;background:#fff">
        <div style="position:static;background:rgba(0,0,0,0.1);font-size:40px;color:#ccc">Layered</div>
      </div>
      <svg id="s" viewBox="0 0 400 100" width="400" height="100" style="position:absolute;left:600px;top:40px">
        <rect x="0" y="0" width="400" height="100" fill="#336"/>
        <text x="10" y="60" font-size="30" fill="#447">Svg on rect</text>
      </svg>`;
  },
};
