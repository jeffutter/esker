// The scene turns svg clipping back on, so the half of the 8px stroke outside the svg's box is
// lost: a clipped-shape finding for the box at x=0. The rect inside is fine.
export default {
  mount(root: ShadowRoot) {
    root.innerHTML = `
      <svg width="400" height="300" style="position:absolute;left:100px;top:100px;overflow:hidden">
        <rect id="edge" x="0" y="50" width="100" height="150" fill="#fff" stroke="#f00" stroke-width="8"/>
        <rect id="inside" x="200" y="50" width="100" height="150" fill="#fff" stroke="#f00" stroke-width="8"/>
      </svg>`;
  },
};
