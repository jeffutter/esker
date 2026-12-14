// Nothing here is a finding: a label on the box drawn before it, a label beside a shape, and a
// label inside a ring with no fill.
export default {
  mount(root: ShadowRoot) {
    root.innerHTML = `
      <svg width="800" height="400" style="position:absolute;left:100px;top:100px">
        <rect x="0" y="0" width="200" height="80" fill="#345"/>
        <text x="20" y="50" font-size="30" fill="#fff">On box</text>
        <circle cx="300" cy="40" r="30" fill="#f00"/>
        <text x="350" y="50" font-size="30" fill="#fff">Beside</text>
        <text x="30" y="200" font-size="30" fill="#fff">Ringed</text>
        <rect x="10" y="160" width="160" height="60" fill="none" stroke="#f00" stroke-width="3"/>
      </svg>`;
  },
};
