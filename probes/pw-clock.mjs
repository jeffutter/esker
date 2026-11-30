import { chromium } from "playwright-core";
import { createHash } from "node:crypto";

const EXE = "/nix/store/xsrddymgg12bq9gza3srqnxxxvvzi7s9-playwright-chromium/chrome-linux64/chrome";
const PAGE = `<style>
#b{position:absolute;top:110px;width:80px;height:80px;background:green;animation:fade 2000ms linear forwards}
@keyframes fade{from{opacity:0}to{opacity:1}}
#c{position:absolute;top:220px;left:0;width:60px;height:60px;background:blue}
#d{position:absolute;top:300px;left:0;width:40px;height:40px;background:#800080}
</style><body style="margin:0;background:#fff">
<div id="a" style="position:absolute;width:80px;height:80px;background:red"></div><div id="b"></div><div id="c"></div><div id="d"></div>
<script>
document.getElementById('a').animate([{transform:'translateX(0)'},{transform:'translateX(800px)'}],{duration:2000,easing:'linear',fill:'forwards'});
setTimeout(()=>{document.getElementById('c').style.left='500px'},1000);
(function loop(){ document.getElementById('d').style.left=(performance.now()/2)+'px'; requestAnimationFrame(loop); })();
<\/script></body>`;

const browser = await chromium.launch({ executablePath: EXE, headless: true });
const page = await browser.newPage({ viewport: { width: 1000, height: 400 }, deviceScaleFactor: 1 });
await page.clock.install({ time: new Date("2023-11-14T22:13:20Z") });
await page.setContent(PAGE);            // content loads with the clock frozen at t=0
await page.clock.pauseAt(new Date("2023-11-14T22:13:20Z"));

const marks = [0, 250, 500, 1000, 1500, 2000];
const rows = [];
for (const t of marks) {
  if (t > 0) await page.clock.runFor(t - rows.at(-1).t);
  const state = await page.evaluate(() => ({
    waapi_x: Math.round(document.getElementById("a").getBoundingClientRect().x),
    css_opacity: +getComputedStyle(document.getElementById("b")).opacity,
    timer_x: Math.getElementById("c").getBoundingClientRect().left | 0,
    raf_x: Math.round(document.getElementById("d").getBoundingClientRect().x),
    now: Math.round(performance.now()),
    timeline: Math.round(document.timeline.currentTime),
  }));
  const png = await page.screenshot({ type: "png" });
  rows.push({ t, state, hash: createHash("sha256").update(png).digest("hex").slice(0, 16) });
}
console.log("t(ms) | waapi_x | css_op | timer_x | raf_x | perf_now | timeline | sha256");
for (const r of rows) console.log(`${String(r.t).padStart(5)} | ${String(r.state.waapi_x).padStart(7)} | ${String(r.state.css_opacity).padStart(6)} | ${String(r.state.timer_x).padStart(7)} | ${String(r.state.raf_x).padStart(5)} | ${String(r.state.now).padStart(8)} | ${String(r.state.timeline).padStart(8)} | ${r.hash}`);
console.log("distinct frames:", new Set(rows.map((r) => r.hash)).size, "of", rows.length);
await browser.close();
