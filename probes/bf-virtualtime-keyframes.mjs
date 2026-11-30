import { spawn } from "node:child_process";
import { createHash } from "node:crypto";

const BIN = "/nix/store/z7v51ypvc76w882312j2kcxpj7hnc2nl-playwright-chromium-headless-shell/chrome-headless-shell-linux64/chrome-headless-shell";
const PORT = Number(process.env.PORT || 9377);
const proc = spawn(BIN, ["--headless", "--no-sandbox", "--disable-gpu", "--deterministic-mode",
  "--enable-begin-frame-control", "--run-all-compositor-stages-before-draw",
  "--disable-threaded-animation", "--disable-threaded-scrolling", "--disable-checker-imaging",
  "--disable-image-animation-resync", "--enable-surface-synchronization", "--hide-scrollbars",
  "--force-color-profile=srgb", "--font-render-hinting=none", "--disable-lcd-text",
  "--window-size=1000,400", `--remote-debugging-port=${PORT}`, "--remote-allow-origins=*"],
  { stdio: ["ignore", "ignore", "pipe"] });
let stderr = ""; proc.stderr.on("data", (d) => (stderr += d));
let info;
for (let i = 0; i < 100; i++) { try { const r = await fetch(`http://127.0.0.1:${PORT}/json/version`); if (r.ok) { info = await r.json(); break; } } catch {} await new Promise((r) => setTimeout(r, 150)); }
if (!info) throw new Error("no devtools\n" + stderr.slice(-1500));

const ws = new WebSocket(info.webSocketDebuggerUrl);
await new Promise((res, rej) => { ws.onopen = res; ws.onerror = rej; });
let id = 0; const pending = new Map(); let budgetWait = null;
ws.onmessage = (m) => {
  const msg = JSON.parse(m.data);
  if (msg.id && pending.has(msg.id)) { const p = pending.get(msg.id); pending.delete(msg.id); msg.error ? p.reject(new Error(JSON.stringify(msg.error))) : p.resolve(msg.result); }
  else if (msg.method === "Emulation.virtualTimeBudgetExpired") budgetWait?.(), (budgetWait = null);
};
const send = (method, params = {}, sessionId) => { const mid = ++id; const pr = new Promise((resolve, reject) => pending.set(mid, { resolve, reject })); ws.send(JSON.stringify({ id: mid, method, params, ...(sessionId ? { sessionId } : {}) })); return Promise.race([pr, new Promise((_, rej) => setTimeout(() => rej(new Error("TIMEOUT " + method)), 6000))]); };
const untilBudget = () => new Promise((res) => { budgetWait = res; });

const { targetId } = await send("Target.createTarget", { url: "about:blank", width: 1000, height: 400 });
const { sessionId } = await send("Target.attachToTarget", { targetId, flatten: true });

// Three mechanisms at once: WAAPI transform, CSS @keyframes opacity, and a DOM mutation from a timer.
const html = `<style>
#b{position:absolute;top:120px;width:80px;height:80px;background:green;animation:fade 2000ms linear forwards}
@keyframes fade{from{opacity:0}to{opacity:1}}
#c{position:absolute;top:240px;width:60px;height:60px;background:blue}
</style><body style="margin:0;background:#fff">
<div id="a" style="position:absolute;width:80px;height:80px;background:red"></div><div id="b"></div><div id="c"></div>
<script>
document.getElementById('a').animate([{transform:'translateX(0)'},{transform:'translateX(800px)'}],{duration:2000,easing:'linear',fill:'forwards'});
setTimeout(()=>{document.getElementById('c').style.left='500px'},1000);
<\/script></body>`;
await send("Page.enable", {}, sessionId);
await send("Runtime.enable", {}, sessionId);
await send("Emulation.setVirtualTimePolicy", { policy: "pause" }, sessionId);
await send("Page.navigate", { url: "data:text/html," + encodeURIComponent(html) }, sessionId).catch(() => {});
await send("Emulation.setVirtualTimePolicy", { policy: "pauseIfNetworkFetchesPending", budget: 500 }, sessionId).catch(() => {});
await untilBudget().catch(() => {});

const INTERVAL = 1000 / 60;
const marks = [0, 500, 1000, 1500, 2000];
const out = [];
for (let i = 0; i <= 120; i++) {
  if (i > 0) { await send("Emulation.setVirtualTimePolicy", { policy: "advance", budget: INTERVAL }, sessionId); await untilBudget(); }
  const wantShot = marks.some((m) => Math.abs(i * INTERVAL - m) < INTERVAL / 2);
  const r = await send("HeadlessExperimental.beginFrame", { frameTimeTicks: 1000 + i * INTERVAL, interval: INTERVAL, ...(wantShot ? { screenshot: { format: "png" } } : {}) }, sessionId);
  if (wantShot && r.screenshotData) {
    const g = await send("Runtime.evaluate", { expression: `[document.getElementById('a').getBoundingClientRect().x|0, getComputedStyle(document.getElementById('b')).opacity, document.getElementById('c').getBoundingClientRect().x|0].join('|')`, returnByValue: true }, sessionId);
    out.push({ t: Math.round(i * INTERVAL), png: r.screenshotData, dom: g.result.value, dmg: !!r.needsBeginFrame });
  }
}
console.log("t(ms) | expected | dom(a_x|b_opacity|c_x) | sha256");
out.forEach((s) => console.log(`${String(s.t).padStart(5)} | ${Math.round(800 * s.t / 2000)} | ${s.dom.padEnd(22)} | ${createHash("sha256").update(Buffer.from(s.png, "base64")).digest("hex").slice(0, 16)}`));
console.log("distinct:", new Set(out.map((s) => s.png)).size, "of", out.length);
ws.close(); proc.kill(); process.exit(0);
