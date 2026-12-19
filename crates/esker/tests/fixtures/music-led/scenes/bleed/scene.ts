// The viewer should understand that type may run off the canvas on purpose: `allow_bleed = true`.
export default {
  mount(root: ShadowRoot) {
    root.innerHTML = `
      <style>
        div { position: absolute; margin: 0; font-family: sans-serif; color: #fff; font-size: 96px; white-space: nowrap }
      </style>
      <div style="left:40px;top:60px">BIG TYPE BLEEDS</div>
      <div style="left:140px;top:170px">OFF THE EDGE</div>`;
  },
};
