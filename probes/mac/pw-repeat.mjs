import { chromium, webkit } from "playwright";
import { createHash } from "node:crypto";
import { readFileSync, writeFileSync } from "node:fs";
const PAGE = readFileSync("pw-clock.mjs","utf8").match(/const PAGE = `([\s\S]*?)`;/)[1].replace("<\\/script>","</script>");
const T0 = new Date("2023-11-14T22:13:20Z"); const N = 10;
for (const [name, eng, opts] of [["chromium-shell",chromium,{}],["chromium-new",chromium,{channel:"chromium"}],["webkit",webkit,{}]]) {
  const seen = {};
  for (let r = 0; r < N; r++) {
    const b = await eng.launch(opts); const p = await b.newPage({ viewport: { width: 1000, height: 400 } });
    await p.clock.install({ time: new Date(T0 - 1000) }); await p.clock.pauseAt(T0); await p.setContent(PAGE);
    let prev = 0;
    for (const t of [0,250,500,1000,1500,2000]) {
      if (t > prev) await p.clock.runFor(t - prev); prev = t;
      await p.evaluate(t => { for (const a of document.getAnimations()) { a.pause(); a.currentTime = t; } }, t);
      const png = await p.screenshot(); const h = createHash("sha256").update(png).digest("hex").slice(0,8);
      (seen[t] ??= new Map()); if (!seen[t].has(h)) writeFileSync(`${name}-${t}-${seen[t].size}.png`, png); seen[t].set(h, (seen[t].get(h)||0)+1);
    }
    await b.close();
  }
  console.log(name, Object.entries(seen).map(([t,m]) => `${t}:${[...m.values()].join("/")}`).join("  "));
}
