// Full-frame scene designed at 1920x1080. Every length is multiplied by k = width / 1920
// and the canvas is drawn at its device size, so the small fixture needs no CSS scaling
// (a scaled canvas is resampled in ways that are not stable from run to run).
interface Scene {
  root: ShadowRoot;
  random(): number;
  animate(
    el: Element,
    keyframes: Keyframe[],
    options?: { at?: number; duration?: number },
  ): Animation;
}

const k = innerWidth / 1920;
let ctx: CanvasRenderingContext2D;
let dots: { x: number; y: number; r: number }[] = [];

export default {
  mount(root: ShadowRoot, scene: Scene): void {
    const px = (n: number) => `${n * k}px`;
    root.innerHTML = `
      <style>
        @keyframes slide { from { transform: translateX(0) } to { transform: translateX(${px(1500)}) } }
        #bg { position: absolute; inset: 0; background: #1b4965 }
        #css { position: absolute; left: ${px(100)}; top: ${px(120)}; width: ${px(300)}; height: ${px(120)};
               background: #ef476f; animation: slide 2s linear both }
        #w { position: absolute; left: ${px(100)}; top: ${px(300)}; width: ${px(300)}; height: ${px(120)}; background: #f2c14e }
        svg, canvas { position: absolute; left: 0; }
      </style>
      <div id="bg"></div><div id="css"></div><div id="w"></div>
      <svg style="top:${px(460)}" width="${1920 * k}" height="${80 * k}"><rect width="${80 * k}" height="${80 * k}" fill="#fff">
        <animate attributeName="x" from="0" to="${1840 * k}" dur="2s" fill="freeze"/></rect></svg>
      <canvas id="c" style="top:${px(560)}" width="${Math.round(1920 * k)}" height="${Math.round(480 * k)}"></canvas>`;
    const w = root.getElementById("w") as HTMLElement;
    scene.animate(
      w,
      [{ transform: "none" }, { transform: `translateX(${px(1500)}) rotate(20deg)` }],
      { at: 200, duration: 1600 },
    );
    ctx = (root.getElementById("c") as HTMLCanvasElement).getContext("2d")!;
    dots = Array.from({ length: 40 }, () => ({
      x: scene.random() * 1920,
      y: 240 + scene.random() * 100,
      r: 10 + scene.random() * 14,
    }));
  },
  seek(t: number): void {
    ctx.clearRect(0, 0, ctx.canvas.width, ctx.canvas.height);
    ctx.fillStyle = "#ef476f";
    for (const d of dots) {
      ctx.beginPath();
      ctx.arc(d.x * k, (d.y + 120 * Math.sin(t / 250 + d.x / 90)) * k, d.r * k, 0, Math.PI * 2);
      ctx.fill();
    }
  },
};
