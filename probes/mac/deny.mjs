// Which browser features follow a seek? Each case renders four instants twice, in two fresh
// browsers, in different orders with wall-clock gaps. "ok" needs motion and order independence.
import { createRequire } from "node:module";
import { createHash } from "node:crypto";
import { writeFileSync, mkdirSync, realpathSync } from "node:fs";
import { execFileSync } from "node:child_process";
const NM = "/path/to/node_modules";
const { chromium } = createRequire(realpathSync(NM + "/@playwright/test") + "/package.json")("@playwright/test");

const dir = new URL("deny/", import.meta.url);
mkdirSync(dir, { recursive: true });
const media = (name, args) =>
	execFileSync("ffmpeg", ["-v", "error", "-y", "-f", "lavfi", "-i", "testsrc=size=320x240:rate=10:duration=2", ...args, new URL(name, dir).pathname]);
media("a.gif", []);
media("a.webm", ["-c:v", "libvpx-vp9", "-g", "20"]);

const box = '<div id="b" style="width:80px;height:80px;background:#c00"></div>';
const kf = "@keyframes m{from{transform:translateX(0)}to{transform:translateX(600px)}}";
const smil = '<svg id="s" width="800" height="100"><rect width="80" height="80" fill="#c00"><animate attributeName="x" from="0" to="600" dur="2s" fill="freeze"/></rect></svg>';
const video = '<video id="v" src="a.webm" muted preload="auto" width="320"></video>';
const cases = {
	"css-animation": `<style>${kf}#b{animation:m 2s linear both}</style>${box}`,
	"css-animation-infinite": `<style>${kf}#b{animation:m 0.8s linear infinite}</style>${box}`,
	"css-transition-started-at-load": `<style>#b{transition:transform 2s linear}</style>${box}<script>b.offsetWidth;b.style.transform="translateX(600px)"</script>`,
	"waapi": `${box}<script>b.animate([{transform:"none"},{transform:"translateX(600px)"}],{duration:2000,fill:"both"})</script>`,
	"shadow-dom-css-animation": `<div id="h"></div><script>h.attachShadow({mode:"open"}).innerHTML='<style>${kf}div{width:80px;height:80px;background:#c00;animation:m 2s linear both}</style><div></div>'</script>`,
	"smil-untouched": smil,
	"smil-setCurrentTime": `${smil}<script>s.pauseAnimations();window.hook=t=>s.setCurrentTime(t/1000)</script>`,
	"raf-loop": `${box}<script>const f=n=>{b.style.marginLeft=(n%2000)*0.3+"px";requestAnimationFrame(f)};requestAnimationFrame(f)</script>`,
	"set-timeout": `${box}<script>for(let i=1;i<9;i++)setTimeout(()=>b.style.marginLeft=i*70+"px",i*200)</script>`,
	"date-now-in-hook": `${box}<script>const z=Date.now();window.hook=()=>b.style.marginLeft=(Date.now()-z)*0.2+"px"</script>`,
	"canvas-drawn-from-seek": `<canvas id="c" width="800" height="100"></canvas><script>const g=c.getContext("2d");window.hook=t=>{g.clearRect(0,0,800,100);g.beginPath();g.arc(50+t*0.3,50,40,0,7);g.fill()}</script>`,
	"animated-gif": '<img src="a.gif">',
	"video-autoplay": video.replace("<video ", "<video autoplay loop "),
	"video-seeked-in-hook": `${video}<script>window.hook=async t=>{if(v.readyState<2)await new Promise(r=>v.onloadeddata=r);const w=(t/1000)+0.001;if(Math.abs(v.currentTime-w)>1e-4){const p=new Promise(r=>v.onseeked=r);v.currentTime=w;await p}await new Promise(r=>requestAnimationFrame(()=>requestAnimationFrame(r)))}</script>`,
	"scroll-driven-untouched": `<style>${kf}#sc{height:200px;overflow:auto}#b{animation:m linear both;animation-timeline:scroll()}</style><div id="sc">${box}<div style="height:800px"></div></div>`,
	"shadow-dom-roots-also-seeked": `<div id="h"></div><script>h.attachShadow({mode:"open"}).innerHTML='<style>${kf}div{width:80px;height:80px;background:#c00;animation:m 2s linear both}</style><div></div>';window.roots=[h.shadowRoot]</script>`,
	"scroll-driven-scrolled-from-seek": `<style>${kf}#sc{height:200px;overflow:auto}#b{position:sticky;top:0;animation:m linear both;animation-timeline:scroll()}</style><div id="sc">${box}<div style="height:800px"></div></div><script>window.hook=t=>sc.scrollTop=t*0.3</script>`,
};

// Worker cases. Blob workers avoid the file:// origin rule; "worker-file-*" load a real file.
const wsrc = (body) => "URL.createObjectURL(new Blob([" + JSON.stringify(body) + "]))";
const echoT = 'onmessage=e=>postMessage(e.data*0.3)';
const apply = (v) => `b.style.marginLeft=${v}+"px"`;
Object.assign(cases, {
	"worker-reply-awaited-in-hook": `${box}<script>const w=new Worker(${wsrc("onmessage=e=>postMessage(50)")});window.hook=async t=>{const r=await new Promise(res=>{w.onmessage=e=>res(e.data);w.postMessage(t)});${apply("r+t*0.3")}}</script>`,
	"worker-pure-of-t-awaited-in-hook": `${box}<script>const w=new Worker(${wsrc(echoT)});window.hook=async t=>{const r=await new Promise(res=>{w.onmessage=e=>res(e.data);w.postMessage(t)});${apply("r")}}</script>`,
	"worker-free-running-interval": `${box}<script>const w=new Worker(${wsrc("let x=0;setInterval(()=>postMessage(x+=7),50)")});w.onmessage=e=>{${apply("e.data%600")}}</script>`,
	"worker-never-replies-awaited": `${box}<script>const w=new Worker(${wsrc("onmessage=()=>{}")});window.hook=async t=>{window.__p="before";await new Promise(res=>{w.onmessage=e=>res(e.data);w.postMessage(t)});window.__p="after"}</script>`,
	"worker-file-url-awaited-in-hook": `${box}<script>const w=new Worker("w.js");window.hook=async t=>{window.__p="before";const r=await new Promise(res=>{w.onmessage=e=>res(e.data);w.postMessage(t)});window.__p="after";${apply("r")}}</script>`,
});
writeFileSync(new URL("w.js", dir), echoT);

const times = [0, 500, 1000, 1500];
const LIMIT = 20000;
async function run(name, order) {
	const browser = await chromium.launch({ headless: true, executablePath: process.env.BIN, args: ["--disable-partial-raster"] });
	let timer;
	try {
		return await Promise.race([
			runIn(browser, name, order),
			new Promise((_, rej) => { timer = setTimeout(async () => {
				let p = "?";
				try { p = await Promise.race([browser.contexts()[0].pages()[0].evaluate(() => window.__p ?? "none"), new Promise((r) => setTimeout(() => r("page unresponsive"), 2000))]); } catch {}
				rej(new Error(`hang progress=${p}`));
			}, LIMIT); }),
		]);
	} finally { clearTimeout(timer); await browser.close().catch(() => {}); }
}
async function runIn(browser, name, order) {
	const page = await browser.newPage({ viewport: { width: 900, height: 300 } });
	await page.goto(new URL(`${name}.html`, dir).href);
	await page.waitForTimeout(200);
	const cdp = await page.context().newCDPSession(page);
	const out = {};
	for (const t of order) {
		await page.waitForTimeout(137 + order.indexOf(t) * 90); // real time passes between frames
		await page.evaluate(async (t) => {
			for (const a of [document, ...(window.roots ?? [])].flatMap((r) => r.getAnimations())) { if (a.timeline !== document.timeline) continue; a.pause(); a.currentTime = t; }
			if (window.hook) await window.hook(t);
		}, t);
		await cdp.send("Page.captureScreenshot", { format: "png" });
		out[t] = createHash("sha256").update((await cdp.send("Page.captureScreenshot", { format: "png" })).data).digest("hex");
	}
	return out;
}
for (const [name, html] of Object.entries(cases)) {
	writeFileSync(new URL(`${name}.html`, dir), `<!doctype html><meta charset="utf-8"><body style="margin:20px;background:#fff">${html}`);
	try {
		const a = await run(name, times);
		const b = await run(name, [1500, 500, 0, 1000]);
		const same = times.filter((t) => a[t] === b[t]).length;
		const distinct = new Set(times.map((t) => a[t])).size;
		console.log(`${name.padEnd(32)} same-across-orders=${same}/4 distinct-frames=${distinct}/4 ${same === 4 && distinct >= 3 ? "ok" : "FAILS"}`);
	} catch (e) {
		console.log(`${name.padEnd(32)} error ${e.message.split("\n")[0]}`);
	}
}
