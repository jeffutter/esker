interface Scene { root: ShadowRoot; random(): number; animate(el: Element, kf: Keyframe[], o?: { at?: number; duration?: number }): Animation }
export default {
  mount(root: ShadowRoot, scene: Scene) {
    root.innerHTML = `<style>@keyframes m{from{transform:translateX(0)}to{transform:translateX(600px)}}#b{animation:m 0.8s linear infinite}</style><div id="b" style="width:80px;height:80px;background:#c00"></div>`;
  },
};
