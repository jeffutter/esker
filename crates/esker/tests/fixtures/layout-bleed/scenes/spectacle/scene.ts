// Stacked cards and text past the edge only, with allow_bleed: nothing here fails.
export default {
  mount(root: ShadowRoot) {
    root.innerHTML = `
      <style>
        div { position: absolute; margin: 0; font-family: sans-serif; color: #fff; font-size: 40px }
      </style>
      <div id="a" style="left:100px;top:100px">Stacked card one</div>
      <div id="b" style="left:120px;top:110px">Stacked card two</div>
      <div id="edge" style="left:1100px;top:300px;white-space:nowrap">Runs off the canvas</div>`;
  },
};
