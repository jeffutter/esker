import { chromium } from "playwright";
import { createHash } from "node:crypto";
import { execSync } from "node:child_process";
import { readFileSync, writeFileSync } from "node:fs";
const [,, channel, gpu, fmt, workers, frames="600", tag="a"] = process.argv;
const args = ["--hide-scrollbars","--force-color-profile=srgb","--font-render-hinting=none","--disable-lcd-text",
  ...(gpu==="metal" ? ["--use-angle=metal","--enable-gpu","--ignore-gpu-blocklist"] : gpu==="swiftshader" ? ["--use-angle=swiftshader","--enable-unsafe-swiftshader","--disable-gpu-compositing"] : ["--disable-gpu"])];
const rssMB = () => { let o; try { o = execSync("ps -axo pid=,ppid=,rss=",{stdio:["ignore","pipe","ignore"]}) } catch { return NaN } const rows = o.toString().trim().split("\n").map(l=>l.trim().split(/\s+/).map(Number));
  const tree = new Set([process.pid]); for (let i=0;i<8;i++) for (const [p,pp] of rows) if (tree.has(pp)) tree.add(p);
  return rows.filter(([p])=>tree.has(p)).reduce((s,r)=>s+r[2],0)/1024; };
const n=+frames, W=+workers, hashes=Array(n); let peak=0, webgl, bytes=0;
// one browser per worker: independent processes, contiguous frame ranges
const setup = await Promise.all([...Array(W)].map(async () => {
  const b = await chromium.launch({ ...(channel==="new"?{channel:"chromium"}:{}), args });
  const p = await b.newPage({ viewport:{width:1920,height:1080} }); await p.setContent(readFileSync("scene.html","utf8"));
  await p.evaluate(()=>document.fonts.ready); webgl = await p.evaluate(()=>window.__webgl);
  const s = await p.context().newCDPSession(p);
  await p.evaluate(()=>__seek(0)); await s.send("Page.captureScreenshot",{format:"png"}); // warm-up frame
  return { b,p,s }; }));
const t0=performance.now(); const timer=setInterval(()=>peak=Math.max(peak,rssMB()),500);
await Promise.all(setup.map(async ({p,s},w) => {
  for (let i=Math.floor(w*n/W); i<Math.floor((w+1)*n/W); i++) {
    await p.evaluate(t=>__seek(t), i*1000/60);
    const r = await s.send("Page.captureScreenshot",{format:fmt==="jpeg"?"jpeg":"png", ...(fmt==="jpeg"?{quality:92}:{}), ...(fmt==="fast"?{optimizeForSpeed:true}:{})});
    const buf=Buffer.from(r.data,"base64"); bytes+=buf.length; hashes[i]=createHash("sha256").update(buf).digest("hex");
    if (i%150===0) writeFileSync(`f-${channel}-${gpu}-${fmt}-${W}-${tag}-${i}.${fmt==="jpeg"?"jpg":"png"}`,buf);
  }}));
const secs=(performance.now()-t0)/1000; clearInterval(timer); peak=Math.max(peak,rssMB());
for (const {b} of setup) await b.close();
writeFileSync(`h-${channel}-${gpu}-${fmt}-${W}-${tag}.json`, JSON.stringify(hashes));
console.log(`${channel.padEnd(5)} ${gpu.padEnd(11)} ${fmt.padEnd(4)} w=${W} ${tag}: ${secs.toFixed(1)}s ${(n/secs).toFixed(1)}fps peakRSS=${Math.round(peak)}MB avgKB=${Math.round(bytes/n/1024)} webgl=${webgl}`);
