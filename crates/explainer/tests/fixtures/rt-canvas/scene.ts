interface Scene { root: ShadowRoot; random(): number; animate(el: Element, kf: Keyframe[], o?: { at?: number; duration?: number }): Animation }
let ctx: CanvasRenderingContext2D;
export default {
  mount(root: ShadowRoot, scene: Scene) {
    root.innerHTML = `<canvas id="c" width="800" height="100"></canvas>`;
    ctx = (root.getElementById("c") as HTMLCanvasElement).getContext("2d")!;
  },
  seek(t: number, scene: Scene) {
    ctx.clearRect(0, 0, 800, 100);
    ctx.beginPath();
    ctx.arc(50 + t * 0.3, 50, 40, 0, 7);
    ctx.fill();
  },
};
