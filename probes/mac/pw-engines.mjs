// pw-clock + getAnimations seek, per engine, two launches each
import { chromium, webkit, firefox } from "playwright";
import { createHash } from "node:crypto";
import { readFileSync } from "node:fs";
const PAGE = readFileSync("pw-clock.mjs","utf8").match(/const PAGE = `([\s\S]*?)`;/)[1].replace("<\\/script>","</script>");
const T0 = new Date("2023-11-14T22:13:20Z");
for (const [name, eng] of Object.entries({ chromium, webkit, firefox })) {
  for (const seek of [false, true]) {
    const runs = [];
    for (let r = 0; r < 2; r++) {
      const b = await eng.launch(); const p = await b.newPage({ viewport: { width: 1000, height: 400 } });
      await p.clock.install({ time: new Date(T0 - 1000) }); await p.clock.pauseAt(T0); await p.setContent(PAGE);
      const rows = []; let prev = 0;
      for (const t of [0,250,500,1000,1500,2000]) {
        if (t > prev) await p.clock.runFor(t - prev); prev = t;
        const st = await p.evaluate(([t, seek]) => {
          if (seek) for (const a of document.getAnimations()) { a.pause(); a.currentTime = t; }
          const x = i => Math.round(document.getElementById(i).getBoundingClientRect().x);
          return [x("a"), (+getComputedStyle(document.getElementById("b")).opacity).toFixed(3), x("c"), x("d"), Math.round(performance.now())].join("|");
        }, [t, seek]);
        const png = await p.screenshot();
        rows.push(`${String(t).padStart(5)} | ${st.padEnd(26)} | ${createHash("sha256").update(png).digest("hex").slice(0,16)}`);
      }
      runs.push(rows.join("\n")); await b.close();
    }
    console.log(`== ${name} ${seek ? "clock+seek" : "clock only"}  (a_x|b_op|c_x|d_x|now)\n${runs[0]}\nrun1==run2: ${runs[0]===runs[1]}`);
    if (runs[0]!==runs[1]) console.log("run2:\n"+runs[1]);
  }
}
