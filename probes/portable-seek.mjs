import { spawn } from "node:child_process";
import { createHash } from "node:crypto";

const BIN = "/nix/store/xsrddymgg12bq9gza3srqnxxxvvzi7s9-playwright-chromium/chrome-linux64/chrome";
const PORT = Number(process.env.PORT || 9411);
// No --enable-begin-frame-control, no --deterministic-mode, no virtual time.
const proc = spawn(BIN, ["--headless=new", "--no-sandbox", "--disable-gpu",
  "--hide-scrollbars", "--force-color-profile=srgb", "--font-render-hinting=none", "--disable-lcd-text",
  `--remote-debugging-port=${PORT}`, "--remote-allow-origins=*"],
  { stdio: ["ignore", "ignore", "pipe"] });
let stderr = ""; proc.stderr.on("data", (d) => (stderr += d));
let info;
for (let i = 0; i < 120; i++) { try { const r = await fetch(`http://127.0.0.1:${PORT}/json/version`); if (r.ok) { info = await r.json(); break; } } catch {} await new Promise((r) => setTimeout(r, 150)); }
if (!info) throw new Error("no devtools\n" + stderr.slice(-1500));
console.log("browser:", info["Browser"]);

const ws = new WebSocket(info.webSocketDebuggerUrl);
await new Promise((res, rej) => { ws.onopen = res; ws.onerror = rej; });
let id = 0; const pending = new Map();
ws.onmessage = (m) => { const msg = JSON.parse(m.data); if (msg.id && pending.has(msg.id)) { const p = pending.get(msg.id); pending.delete(msg.id); msg.error ? p.reject(new Error(JSON.stringify(msg.error))) : p.resolve(msg.result); } };
ws.onerror = (e) => console.log("WS ERROR", e?.message || e);
const send = (method, params = {}, sessionId) => { const mid = ++id; const pr = new Promise((resolve, reject) => pending.set(mid, { resolve, reject })); ws.send(JSON.stringify({ id: mid, method, params, ...(sessionId ? { sessionId } : {}) })); return Promise.race([pr, new Promise((_, rej) => setTimeout(() => rej(new Error("TIMEOUT " + method)), 8000))]); };
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

const SHIM = `(() => {
  const EPOCH = Date.UTC(2023, 10, 14, 22, 13, 20);
  let vt = 0, rafId = 1, timerId = 1;
  const rafs = new Map(), timers = new Map();
  Object.defineProperty(performance, 'now', { value: () => vt, configurable: true });
  const RealDate = Date;
  class FakeDate extends RealDate {
    constructor(...a) { a.length ? super(...a) : super(EPOCH + vt); }
    static now() { return EPOCH + vt; }
  }
  window.Date = FakeDate;
  window.performance.timeOrigin = EPOCH;
  window.requestAnimationFrame = (fn) => { const i = rafId++; rafs.set(i, fn); return i; };
  window.cancelAnimationFrame = (i) => rafs.delete(i);
  window.setTimeout = (fn, ms = 0, ...args) => { const i = timerId++; timers.set(i, { at: vt + Math.max(0, ms | 0), fn, args }); return i; };
  window.clearTimeout = (i) => timers.delete(i);
  window.setInterval = (fn, ms = 0, ...args) => { const i = timerId++; timers.set(i, { at: vt + Math.max(0, ms | 0), every: Math.max(1, ms | 0), fn, args }); return i; };
  window.clearInterval = (i) => timers.delete(i);
  window.__seek = (t) => {
    vt = t;
    for (let guard = 0; guard < 1000; guard++) {
      const due = [...timers.entries()].filter(([, x]) => x.at <= t).sort((a, b) => a[1].at - b[1].at || a[0] - b[0]);
      if (!due.length) break;
      for (const [i, x] of due) { if (!timers.has(i)) continue; x.every ? timers.set(i, { ...x, at: x.at + x.every }) : timers.delete(i); x.fn(...x.args); }
    }
    for (const a of document.getAnimations()) { try { a.pause(); a.currentTime = t; } catch (e) {} }
    const batch = [...rafs.entries()]; rafs.clear();
    for (const [, fn] of batch) fn(t);
    return t;
  };
})();`;

const PAGE = `<style>
#b{position:absolute;top:120px;width:80px;height:80px;background:green;animation:fade 2000ms linear forwards}
@keyframes fade{from{opacity:0}to{opacity:1}}
#c{position:absolute;top:240px;left:0;width:60px;height:60px;background:blue}
#d{position:absolute;top:300px;left:0;width:40px;height:40px;background:#800080}
</style><body style="margin:0;background:#fff">
<div id="a" style="position:absolute;width:80px;height:80px;background:red"></div><div id="b"></div><div id="c"></div><div id="d"></div>
<script>
document.getElementById('a').animate([{transform:'translateX(0)'},{transform:'translateX(800px)'}],{duration:2000,easing:'linear',fill:'forwards'});
setTimeout(()=>{document.getElementById('c').style.left='500px'},1000);
function loop(){ document.getElementById('d').style.left = (performance.now()/2)+'px'; requestAnimationFrame(loop); }
requestAnimationFrame(loop);
<\/script></body>`;

const { targetId } = await send("Target.createTarget", { url: "about:blank" });
const { sessionId } = await send("Target.attachToTarget", { targetId, flatten: true });
await send("Page.enable", {}, sessionId);
await send("Runtime.enable", {}, sessionId);
await send("Emulation.setDeviceMetricsOverride", { width: 1000, height: 400, deviceScaleFactor: 1, mobile: false }, sessionId);
await send("Page.addScriptToEvaluateOnNewDocument", { source: SHIM }, sessionId);
await send("Page.navigate", { url: "data:text/html," + encodeURIComponent(PAGE) }, sessionId);
await sleep(700); // real settle; frames are seeked afterwards

const marks = [0, 250, 500, 1000, 1500, 2000, 2500];
const out = [];
for (const t of marks) {
  await send("Runtime.evaluate", { expression: `__seek(${t})` }, sessionId);
  await sleep(120);
  const shot = await send("Page.captureScreenshot", { format: "png", captureBeyondViewport: false }, sessionId);
  const g = await send("Runtime.evaluate", { expression: `[document.getElementById('a').getBoundingClientRect().x|0, +getComputedStyle(document.getElementById('b')).opacity, document.getElementById('c').getBoundingClientRect().x|0, document.getElementById('d').getBoundingClientRect().x|0].join('|')`, returnByValue: true }, sessionId);
  out.push({ t, png: shot.data, dom: g.result.value });
}
console.log("t(ms) | expect a,d | a_x|b_op|c_x|d_x | sha256");
for (const s of out) console.log(`${String(s.t).padStart(5)} | ${Math.round(800 * Math.min(s.t, 2000) / 2000)},${Math.round(s.t / 2)}     | ${s.dom.padEnd(18)} | ${createHash("sha256").update(Buffer.from(s.png, "base64")).digest("hex").slice(0, 16)}`);
console.log("distinct:", new Set(out.map((s) => s.png)).size, "of", out.length);
ws.close(); proc.kill(); process.exit(0);
