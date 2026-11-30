import { spawn } from "node:child_process";
import { writeFileSync } from "node:fs";

const BIN = "/nix/store/z7v51ypvc76w882312j2kcxpj7hnc2nl-playwright-chromium-headless-shell/chrome-headless-shell-linux64/chrome-headless-shell";
const PORT = 9355;
const FLAGS = ["--headless", "--no-sandbox", "--disable-gpu", "--deterministic-mode",
  "--enable-begin-frame-control", "--run-all-compositor-stages-before-draw",
  "--disable-threaded-animation", "--disable-threaded-scrolling", "--disable-checker-imaging",
  "--disable-image-animation-resync", "--enable-surface-synchronization", "--hide-scrollbars",
  "--window-size=1200,300", `--remote-debugging-port=${PORT}`, "--remote-allow-origins=*"];

const proc = spawn(BIN, FLAGS, { stdio: ["ignore", "pipe", "pipe"] });
let stderr = ""; proc.stderr.on("data", (d) => (stderr += d));
let info;
for (let i = 0; i < 100; i++) { try { const r = await fetch(`http://127.0.0.1:${PORT}/json/version`); if (r.ok) { info = await r.json(); break; } } catch {} await new Promise((r) => setTimeout(r, 150)); }
if (!info) throw new Error("no devtools\n" + stderr.slice(-1200));

const ws = new WebSocket(info.webSocketDebuggerUrl);
await new Promise((res, rej) => { ws.onopen = res; ws.onerror = rej; });
let id = 0; const pending = new Map();
ws.onmessage = (m) => { const msg = JSON.parse(m.data); if (msg.id && pending.has(msg.id)) { const p = pending.get(msg.id); pending.delete(msg.id); msg.error ? p.reject(new Error(JSON.stringify(msg.error))) : p.resolve(msg.result); } };
const send = (method, params = {}, sessionId) => { const mid = ++id; const pr = new Promise((resolve, reject) => pending.set(mid, { resolve, reject })); ws.send(JSON.stringify({ id: mid, method, params, ...(sessionId ? { sessionId } : {}) })); return Promise.race([pr, new Promise((_, rej) => setTimeout(() => rej(new Error("TIMEOUT " + method)), 6000))]); };

const { targetId } = await send("Target.createTarget", { url: "about:blank", width: 1200, height: 300 });
const { sessionId } = await send("Target.attachToTarget", { targetId, flatten: true });

// Red box: WAAPI translateX 0 -> 900px over 2000ms, linear.
const html = `<body style="margin:0"><div id="a" style="width:100px;height:100px;background:red"></div><script>document.getElementById('a').animate([{transform:'translateX(0px)'},{transform:'translateX(900px)'}],{duration:2000,fill:'forwards',easing:'linear'});<\/script></body>`;
await send("Page.enable", {}, sessionId);
await send("Emulation.setVirtualTimePolicy", { policy: "pause" }, sessionId);
await send("Page.navigate", { url: "data:text/html," + encodeURIComponent(html) }, sessionId).catch(() => {});
await send("Emulation.setVirtualTimePolicy", { policy: "pauseIfNetworkFetchesPending", budget: 50 }, sessionId).catch(() => {});
await new Promise((r) => setTimeout(r, 500));

const INTERVAL = 1000 / 60;
const rows = [];
for (let i = 0; i <= 120; i++) {
  const ticks = i * INTERVAL;
  let shot = null;
  try { shot = await send("HeadlessExperimental.beginFrame", { frameTimeTicks: ticks, interval: INTERVAL, screenshot: (i % 30 === 0) ? { format: "png" } : undefined }, sessionId); }
  catch (e) { console.log(`frame ${i} err ${e.message}`); break; }
  if (i % 30 === 0) {
    const g = await send("Runtime.evaluate", { expression: "JSON.stringify([Math.round(document.getElementById('a').getBoundingClientRect().x), Math.round(document.timeline.currentTime), Math.round(performance.now())])", returnByValue: true }, sessionId);
    rows.push({ i, ticks: Math.round(ticks), dom: JSON.parse(g.result.value), png: shot.screenshotData });
  }
}
rows.forEach((r, n) => {
  if (r.png) writeFileSync(`/tmp/g-${n}.png`, Buffer.from(r.png, "base64"));
  console.log(`frame ${String(r.i).padStart(3)} tick=${String(r.ticks).padStart(4)}ms  dom.x=${String(r.dom[0]).padStart(3)} timeline=${String(r.dom[1]).padStart(4)} perfnow=${String(r.dom[2]).padStart(4)}`);
});
ws.close(); proc.kill(); process.exit(0);
