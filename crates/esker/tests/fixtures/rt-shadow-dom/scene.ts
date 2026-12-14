interface Scene { root: ShadowRoot; random(): number; animate(el: Element, kf: Keyframe[], o?: { at?: number; duration?: number }): Animation }
export default {
  mount(root: ShadowRoot, scene: Scene) {
    const h = document.createElement("div");
    root.append(h);
    h.attachShadow({ mode: "open" }).innerHTML = `<style>@keyframes m{from{transform:translateX(0)}to{transform:translateX(600px)}}div{width:80px;height:80px;background:#c00;animation:m 2s linear both}</style><div></div>`;
  },
};
