// A product-mockup style canvas 2D scene: gradients, shadows, clipping, bezier paths,
// text, an animated bar chart, a drawing line and a particle field. Designed at
// 1920x1080 and drawn at device size (no CSS scaling). Everything drawn is a pure
// function of t; the only state is the particle seeds made once in mount.
interface Scene {
  root: ShadowRoot;
  random(): number;
}

const W = 1920;
const H = 1080;
const k = innerWidth / W;
let ctx: CanvasRenderingContext2D;
let particles: { x: number; y: number; r: number; speed: number; phase: number }[] = [];

const ease = (x: number) => {
  const c = Math.min(1, Math.max(0, x));
  return c * c * (3 - 2 * c);
};
const BARS = [0.45, 0.7, 0.35, 0.9, 0.6, 0.8];

function roundRect(x: number, y: number, w: number, h: number, r: number): void {
  ctx.beginPath();
  ctx.moveTo(x + r, y);
  ctx.arcTo(x + w, y, x + w, y + h, r);
  ctx.arcTo(x + w, y + h, x, y + h, r);
  ctx.arcTo(x, y + h, x, y, r);
  ctx.arcTo(x, y, x + w, y, r);
  ctx.closePath();
}

export default {
  mount(root: ShadowRoot, scene: Scene): void {
    root.innerHTML = `<canvas id="c" style="position:absolute;left:0;top:0"
      width="${Math.round(W * k)}" height="${Math.round(H * k)}"></canvas>`;
    ctx = (root.getElementById("c") as HTMLCanvasElement).getContext("2d")!;
    particles = Array.from({ length: 120 }, () => ({
      x: scene.random() * W,
      y: scene.random() * H,
      r: 2 + scene.random() * 6,
      speed: 20 + scene.random() * 60,
      phase: scene.random() * Math.PI * 2,
    }));
  },
  seek(t: number): void {
    const s = t / 1000;
    ctx.setTransform(k, 0, 0, k, 0, 0);
    ctx.clearRect(0, 0, W, H);

    const bg = ctx.createLinearGradient(0, 0, W, H);
    bg.addColorStop(0, "#0f172a");
    bg.addColorStop(1, "#312e81");
    ctx.fillStyle = bg;
    ctx.fillRect(0, 0, W, H);

    // Particle field, wrapping vertically.
    ctx.fillStyle = "rgba(165,180,252,0.55)";
    for (const p of particles) {
      const y = (((p.y - s * p.speed) % H) + H) % H;
      const x = p.x + 30 * Math.sin(s * 1.3 + p.phase);
      ctx.beginPath();
      ctx.arc(x, y, p.r, 0, Math.PI * 2);
      ctx.fill();
    }

    // Card with a shadow, sliding in.
    const slide = ease(s / 0.4);
    const cx = 160;
    const cy = 140 + (1 - slide) * 80;
    ctx.save();
    ctx.globalAlpha = slide;
    ctx.shadowColor = "rgba(0,0,0,0.5)";
    ctx.shadowBlur = 40;
    ctx.shadowOffsetY = 18;
    ctx.fillStyle = "#f8fafc";
    roundRect(cx, cy, 1600, 800, 36);
    ctx.fill();
    ctx.restore();

    ctx.save();
    ctx.globalAlpha = slide;
    roundRect(cx, cy, 1600, 800, 36);
    ctx.clip();

    // Header band with gradient.
    const head = ctx.createLinearGradient(cx, 0, cx + 1600, 0);
    head.addColorStop(0, "#6366f1");
    head.addColorStop(1, "#ec4899");
    ctx.fillStyle = head;
    ctx.fillRect(cx, cy, 1600, 120);
    ctx.fillStyle = "#ffffff";
    ctx.font = "bold 52px sans-serif";
    ctx.textBaseline = "middle";
    ctx.fillText("Weekly revenue", cx + 60, cy + 62);
    ctx.font = "32px sans-serif";
    ctx.textAlign = "right";
    ctx.fillText(`${Math.round(ease((s - 0.3) / 1.0) * 48210).toLocaleString("en-US")} USD`, cx + 1540, cy + 62);
    ctx.textAlign = "left";

    // Bar chart.
    const baseY = cy + 720;
    ctx.strokeStyle = "#cbd5e1";
    ctx.lineWidth = 2;
    for (let i = 0; i <= 4; i++) {
      ctx.beginPath();
      ctx.moveTo(cx + 60, baseY - i * 120);
      ctx.lineTo(cx + 1540, baseY - i * 120);
      ctx.stroke();
    }
    BARS.forEach((v, i) => {
      const grow = ease((s - 0.4 - i * 0.08) / 0.6);
      const h = v * 480 * grow;
      const x = cx + 100 + i * 140;
      const g = ctx.createLinearGradient(0, baseY - h, 0, baseY);
      g.addColorStop(0, "#818cf8");
      g.addColorStop(1, "#4338ca");
      ctx.fillStyle = g;
      roundRect(x, baseY - h, 90, Math.max(h, 0.01), 14);
      ctx.fill();
    });

    // Line chart drawn with a growing dash over a bezier path.
    const prog = ease((s - 0.6) / 0.8);
    ctx.save();
    ctx.beginPath();
    ctx.moveTo(cx + 980, baseY - 100);
    ctx.bezierCurveTo(cx + 1120, baseY - 420, cx + 1260, baseY - 40, cx + 1360, baseY - 300);
    ctx.bezierCurveTo(cx + 1420, baseY - 440, cx + 1480, baseY - 380, cx + 1520, baseY - 460);
    ctx.lineWidth = 10;
    ctx.lineCap = "round";
    ctx.strokeStyle = "#ec4899";
    ctx.setLineDash([prog * 900, 2000]);
    ctx.shadowColor = "rgba(236,72,153,0.5)";
    ctx.shadowBlur = 16;
    ctx.stroke();
    ctx.restore();

    // Pulsing marker.
    ctx.fillStyle = "#10b981";
    ctx.beginPath();
    ctx.arc(cx + 1500, cy + 62, 12 + 4 * Math.sin(s * 6), 0, Math.PI * 2);
    ctx.fill();
    ctx.restore();
    ctx.setTransform(1, 0, 0, 1, 0, 0);
  },
};
