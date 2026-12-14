interface Scene { root: ShadowRoot; random(): number; animate(el: Element, kf: Keyframe[], o?: { at?: number; duration?: number }): Animation }
let sc: HTMLElement;
export default {
  mount(root: ShadowRoot, scene: Scene) {
    root.innerHTML = `<style>@keyframes m{from{transform:translateX(0)}to{transform:translateX(600px)}}#sc{height:200px;overflow:auto}#b{position:sticky;top:0;animation:m linear both;animation-timeline:scroll()}</style><div id="sc"><div id="b" style="width:80px;height:80px;background:#c00"></div><div style="height:800px"></div></div>`;
    sc = root.getElementById("sc") as HTMLElement;
  },
  seek(t: number, scene: Scene) {
    sc.scrollTop = t * 0.3;
  },
};
