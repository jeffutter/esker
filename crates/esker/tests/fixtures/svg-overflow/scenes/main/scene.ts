// A box at the svg's left edge with a 20px stroke. esker sets svg overflow visible, so the half
// of the stroke outside the svg's own box (x 90..100) is painted.
export default {
  mount(root: ShadowRoot) {
    root.innerHTML = `
      <svg width="200" height="200" style="position:absolute;left:100px;top:50px">
        <rect id="r" x="0" y="50" width="100" height="100" style="fill:rgb(0,0,255);stroke:rgb(0,255,0);stroke-width:20px"/>
      </svg>`;
  },
};
