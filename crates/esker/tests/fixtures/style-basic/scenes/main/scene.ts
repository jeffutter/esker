export default {
  mount(root: ShadowRoot) {
    root.innerHTML = `
      <div id="bg" style="position:absolute;inset:0;background:var(--color-bg)"></div>
      <div id="box" style="position:absolute;left:20px;top:20px;width:100px;height:100px;background:var(--fill-blue)"></div>
      <svg width="400" height="300" style="position:absolute;left:0;top:0">
        <rect id="r" x="200" y="50" width="100" height="100" style="fill:var(--fill-blue);stroke:rgb(0,255,0);stroke-width:var(--stroke)"/>
      </svg>`;
  },
};
