interface Scene { root: ShadowRoot; random(): number; animate(el: Element, kf: Keyframe[], o?: { at?: number; duration?: number }): Animation }
export default {
  mount(root: ShadowRoot, scene: Scene) {
    root.innerHTML = `<style>#b{transition:transform 2s linear}</style><div id="b" style="width:80px;height:80px;background:#c00"></div>`;
    const b = root.getElementById("b") as HTMLElement;
    b.offsetWidth;
    b.style.transform = "translateX(600px)";
  },
};
