import { chromium } from "playwright";
for (const [n, exe] of [["shell", process.env.SHELLB], ["chrome", process.env.CHROME]]) {
  const b = await chromium.launch({ executablePath: exe, args: ["--enable-begin-frame-control","--deterministic-mode","--run-all-compositor-stages-before-draw"] });
  const s = await b.newBrowserCDPSession();
  try { await s.send("Target.createTarget", { url: "about:blank", enableBeginFrameControl: true }); console.log(n, "createTarget ok"); }
  catch (e) { console.log(n, e.message.split("\n")[0]); }
  await b.close();
}
