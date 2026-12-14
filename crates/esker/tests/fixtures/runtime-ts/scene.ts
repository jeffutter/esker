// Typed scene covering every seekable surface at once: scene.animate (WAAPI), a CSS
// keyframe animation, SMIL, a canvas drawn from seek, and an open shadow root.
interface Scene {
  root: ShadowRoot;
  random(): number;
  animate(
    el: Element,
    keyframes: Keyframe[],
    options?: { at?: number; duration?: number },
  ): Animation;
}

type Dot = { x: number; r: number };

let ctx: CanvasRenderingContext2D;
let dots: Dot[] = [];

export default {
  mount(root: ShadowRoot, scene: Scene): void {
    root.innerHTML = `
      <style>
        @keyframes slide { from { transform: translateX(0) } to { transform: translateX(300px) } }
        #css { width: 60px; height: 30px; background: #c00; animation: slide 2s linear both }
        #w { width: 60px; height: 30px; background: #06c; margin-top: 6px }
      </style>
      <div id="css"></div>
      <div id="w"></div>
      <svg width="400" height="40"><rect width="30" height="30" fill="#080">
        <animate attributeName="x" from="0" to="360" dur="2s" fill="freeze"/></rect></svg>
      <canvas id="c" width="400" height="60"></canvas>
      <div id="host"></div>`;
    const w = root.getElementById("w") as HTMLElement;
    scene.animate(w, [{ transform: "none" }, { transform: "translateX(300px)" }], {
      at: 250,
      duration: 1500,
    });
    ctx = (root.getElementById("c") as HTMLCanvasElement).getContext("2d")!;
    dots = Array.from({ length: 6 }, (_, i) => ({ x: i * 60 + scene.random() * 20, r: 6 }));
    root.getElementById("host")!.attachShadow({ mode: "open" }).innerHTML = `
      <style>
        @keyframes grow { from { width: 0 } to { width: 300px } }
        div { height: 12px; background: #a0a; animation: grow 2s linear both }
      </style><div></div>`;
  },
  seek(t: number): void {
    ctx.clearRect(0, 0, 400, 60);
    for (const d of dots) {
      ctx.beginPath();
      ctx.arc(d.x, 30 + 20 * Math.sin(t / 300 + d.x), d.r, 0, Math.PI * 2);
      ctx.fill();
    }
  },
};
