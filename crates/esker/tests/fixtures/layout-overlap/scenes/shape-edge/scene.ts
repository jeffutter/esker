// The same geometry with the default overflow (visible): nothing is cut, so nothing is reported.
export default {
  mount(root: ShadowRoot) {
    root.innerHTML = `
      <svg width="400" height="300" style="position:absolute;left:100px;top:100px">
        <rect id="edge" x="0" y="50" width="100" height="150" fill="#fff" stroke="#f00" stroke-width="8"/>
        <rect id="inside" x="200" y="50" width="100" height="150" fill="#fff" stroke="#f00" stroke-width="8"/>
      </svg>`;
  },
};
