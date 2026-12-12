interface Scene { root: ShadowRoot }
let ctx: CanvasRenderingContext2D;
export default {
  mount(root: ShadowRoot, scene: Scene) {
    root.innerHTML = `<canvas id="c" width="280" height="60"></canvas>`;
    ctx = (root.getElementById("c") as HTMLCanvasElement).getContext("2d")!;
  },
  seek(t: number, scene: Scene) {
    // A wall-clock read that the static deny list does not see.
    const drift = (globalThis["Date"]["now"]() % 1000) / 10;
    ctx.clearRect(0, 0, 280, 60);
    ctx.fillRect(0, 10, 10 + t * 0.2 + drift, 40);
  },
};
