// Same box, but the scene's own `svg { overflow: hidden }` beats the zero-specificity base rule,
// so the stroke outside the svg's box is clipped.
export default {
  mount(root: ShadowRoot) {
    root.innerHTML = `
      <style>svg { overflow: hidden }</style>
      <svg width="200" height="200" style="position:absolute;left:100px;top:50px">
        <rect id="r" x="0" y="50" width="100" height="100" style="fill:rgb(0,0,255);stroke:rgb(0,255,0);stroke-width:20px"/>
      </svg>`;
  },
};
