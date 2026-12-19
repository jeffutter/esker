// The same four problems in both scenes: two texts stacked (#a over #b), text past the right edge
// (#edge), 6px text (#tiny) and grey on grey (#grey). Only the `bleed` scene sets allow_bleed.
export default {
  mount(root: ShadowRoot) {
    root.innerHTML = `
      <style>
        div { position: absolute; margin: 0; font-family: sans-serif; color: #fff; font-size: 40px }
      </style>
      <div id="a" style="left:100px;top:100px">Stacked card one</div>
      <div id="b" style="left:120px;top:110px">Stacked card two</div>
      <div id="edge" style="left:1100px;top:300px;white-space:nowrap">Runs off the canvas</div>
      <div id="tiny" style="left:100px;top:500px;font-size:6px">Tiny</div>
      <div id="grey" style="left:100px;top:600px;color:#777;background:#888">Grey on grey</div>`;
  },
};
