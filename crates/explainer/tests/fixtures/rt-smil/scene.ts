interface Scene { root: ShadowRoot; random(): number; animate(el: Element, kf: Keyframe[], o?: { at?: number; duration?: number }): Animation }
export default {
  mount(root: ShadowRoot, scene: Scene) {
    root.innerHTML = `<svg width="800" height="100"><rect width="80" height="80" fill="#c00"><animate attributeName="x" from="0" to="600" dur="2s" fill="freeze"/></rect></svg>`;
  },
};
