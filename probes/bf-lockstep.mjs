import { spawn } from "node:child_process";
import { writeFileSync } from "node:fs";

const BIN = "/nix/store/z7v51ypvc76w882312j2kcxpj7hnc2nl-playwright-chromium-headless-shell/chrome-headless-shell-linux64/chrome-headless-shell";
const PORT = 9366;
const proc = spawn(BIN, ["--headless", "--no-sandbox", "--disable-gpu", "--deterministic-mode",
  "--enable-begin-frame-control", "--run-all-compositor-stages-before-draw",
  "--disable-threaded-animation", "--disable-threaded-scrolling", "--disable-checker-imaging",
  "--disable-image-animation-resync", "--enable-surface-synchronization", "--hide-scrollbars",
  "--window-size=1200,300", `--remote-debugging-port=${PORT}`, "--remote-allow-origins=*"],
  { stdio: ["ignore", "ignore", "pipe"] });
let stderr = ""; proc.stderr.on("data", (d) => (stderr += d));
let info;
for (let i = 0; i < 100; i++) { try { const r = await fetch(`http://127.0.0.1:${PORT}/json/version`); if (r.ok) { info = await r.json(); break; } } catch {} await new Promise((r) => setTimeout(r, 150)); }
if (!info) throw new Error("no devtools\n" + stderr.slice(-1200));

const ws = new WebSocket(info.webSocketDebuggerUrl);
await new Promise((res, rej) => { ws.onopen = res; ws.onerror = rej; });
let id = 0; const pending = new Map(); let budgetWait = null;
ws.onmessage = (m) => {
  const msg = JSON.parse(m.data);
  if (msg.id && pending.has(msg.id)) { const p = pending.get(msg.id); pending.delete(msg.id); msg.error ? p.reject(new Error(JSON.stringify(msg.error))) : p.resolve(msg.result); }
  else if (msg.method === "Emulation.virtualTimeBudgetExpired") budgetWait?.(), budgetWait = null;
};
const send = (method, params = {}, sessionId) => { const mid = ++id; const pr = new Promise((resolve, reject) => pending.set(mid, { resolve, reject })); ws.send(JSON.stringify({ id: mid, method, params, ...(sessionId ? { sessionId } : {}) })); return Promise.race([pr, new Promise((_, rej) => setTimeout(() => rej(new Error("TIMEOUT " + method)), 6000))]); };
const untilBudget = (ms = 5000) => Promise.race([new Promise((res) => { budgetWait = res; }), new Promise((_, rej) => setTimeout(() => rej(new Error("no budget event")), ms))]);

const { targetId } = await send("Target.createTarget", { url: "about:blank", width: 1200, height: 300 });
const { sessionId } = await send("Target.attachToTarget", { targetId, flatten: true });
const html = `<body style="margin:0"><div id="a" style="width:100px;height:100px;background:red"></div><script>document.getElementById('a').animate([{transform:'translateX(0px)'},{transform:'translateX(900px)'}],{duration:2000,fill:'forwards',easing:'linear'});<\/script></body>`;
await send("Page.enable", {}, sessionId);
await send("Runtime.enable", {}, sessionId);
await send("Emulation.enableVirtualTimeBudgetEvents", {}, sessionId).catch(() => {});
await send("Emulation.setVirtualTimePolicy", { policy: "pause" }, sessionId);
await send("Page.navigate", { url: "data:text/html," + encodeURIComponent(html) }, sessionId).catch(() => {});
await send("Emulation.setVirtualTimePolicy", { policy: "pauseIfNetworkFetchesPending", budget: 1000 }, sessionId).catch(() => {});
await untilBudget().catch(() => {});

const INTERVAL = 1000 / 60;
const marks = [0, 500, 1000, 1500, 2000];
const shots = [];
for (let i = 0; i <= 120; i++) {
  const wantShot = marks.some((m) => Math.abs(i * INTERVAL - m) < INTERVAL / 2);
  if (i > 0) { await send("Emulation.setVirtualTimePolicy", { policy: "advance", budget: INTERVAL }, sessionId); await untilBudget(); }
  const r = await send("HeadlessExperimental.beginFrame", { frameTimeTicks: i * INTERVAL, interval: INTERVAL, ...(wantShot ? { screenshot: { format: "png" } } : {}) }, sessionId);
  if (wantShot && r.screenshotData) {
    const g = await send("Runtime.evaluate", { expression: "JSON.stringify([Math.round(document.getElementById('a').getBoundingClientRect().x), Math.round(document.timeline.currentTime)])", returnByValue: true }, sessionId);
    const n = shots.length; shots.push({ png: r.screenshotData, dom: JSON.parse(g.result.value), i });
    writeFileSync(`/tmp/h-${n}.png`, Buffer.from(r.screenshotData, "base64"));
  }
}
console.log("frame | expected_x | dom_x | timeline | damage");
shots.forEach((s, n) => console.log(`${String(s.i).padStart(5)} | ${String(Math.round(900 * (s.i * INTERVAL) / 2000)).padStart(10)} | ${String(s.dom[0]).padStart(5)} | ${String(s.dom[1]).padStart(6)} | ${n}`));
console.log("distinct:", new Set(shots.map((s) => s.png)).size, "of", shots.length);
ws.close(); proc.kill(); process.exit(0);
