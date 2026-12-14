interface Scene { root: ShadowRoot; random(): number; animate(el: Element, kf: Keyframe[], o?: { at?: number; duration?: number }): Animation }
export default {
  mount(root: ShadowRoot, scene: Scene) {
    root.innerHTML = `<div id="b" style="width:80px;height:80px;background:#c00"></div>`;
    root.getElementById("b")!.animate([{ transform: "none" }, { transform: "translateX(600px)" }], { duration: 2000, fill: "both" });
  },
};
