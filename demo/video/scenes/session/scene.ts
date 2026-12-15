// The viewer should understand: an agent with the esker skill writes, checks and renders a whole
// video by itself. This plays a real Claude Code session, cut and sped up, under a headline.
import type { SceneModule } from "../../scene";
import { page } from "/__kit.js";
import { frameIndex, pad, show } from "../lib/frames.ts";
import { LENGTH, MARKS, TIMES } from "./frames.ts";

// [cue, headline]. A part runs from its mark in the recording to the next one, and plays as fast as
// it needs to for the narration's cues to land on it: waiting is cut by playing it faster.
const PARTS: [string, string][] = [
  ["ask", "Ask for a video"],
  ["docs", "It reads the skill and docs"],
  ["write", "It writes each scene"],
  ["check", "It checks, then renders"],
  ["report", "Then it renders and reports"],
];
const FROM = PARTS.map(([name]) => MARKS[name]);
const TO = FROM.map((_, i) => (i + 1 < FROM.length ? FROM[i + 1] : LENGTH));

// A part never plays faster than this. When the recording of a part is longer than that allows,
// the part shows its first stretch (what it is about), and the last part its final one (the summary).
const MAX_SPEED = 10;
// The last part has no cue after it: it lasts the closing words and the scene's tail.
const LAST_MS = 5200;

// Scene time (ms) at which each part starts, the recording second it starts from, and its speed.
let starts: number[] = [];
let begins: number[] = [];
let speeds: number[] = [];

function where(t: number): { part: number; capture: number } {
  let part = 0;
  while (part + 1 < PARTS.length && t >= starts[part + 1]) part++;
  return { part, capture: Math.min(TO[part], begins[part] + ((t - starts[part]) / 1000) * speeds[part]) };
}

let img: HTMLImageElement;
let headline: HTMLElement;
let badge: HTMLElement;

const scene: SceneModule = {
  mount(_root, scene) {
    const content = page(scene);
    content.innerHTML = `
      <div style="display: flex; justify-content: space-between; align-items: baseline; width: 880px; margin-bottom: 8px">
        <h2 class="heading" id="hl" style="margin: 0"></h2>
        <span class="label accent" id="speed"></span>
      </div>
      <div style="width: 880px; border-radius: 12px; overflow: hidden; border: 2px solid var(--color-muted); background: var(--fill-panel)">
        <div style="display: flex; align-items: center; gap: 10px; height: 36px; padding: 0 14px; background: var(--color-bg); border-bottom: 2px solid var(--color-muted)">
          <svg width="14" height="14" viewBox="0 0 14 14"><circle cx="7" cy="7" r="7" fill="var(--color-muted)"/></svg>
          <svg width="14" height="14" viewBox="0 0 14 14"><circle cx="7" cy="7" r="7" fill="var(--color-muted)"/></svg>
          <svg width="14" height="14" viewBox="0 0 14 14"><circle cx="7" cy="7" r="7" fill="var(--color-accent)"/></svg>
          <span class="label muted" style="margin-left: 12px">claude - esker-demo</span>
        </div>
        <img id="pic" alt="" style="display: block; width: 876px">
      </div>`;
    starts = PARTS.map((p) => scene.cues[p[0]]);
    const lengths = starts.map((from, i) => (i + 1 < starts.length ? starts[i + 1] - from : LAST_MS));
    speeds = lengths.map((ms, i) => Math.min(MAX_SPEED, ((TO[i] - FROM[i]) * 1000) / ms));
    begins = lengths.map((ms, i) =>
      i + 1 < PARTS.length ? FROM[i] : Math.max(FROM[i], TO[i] - (speeds[i] * ms) / 1000));
    img = content.querySelector("#pic") as HTMLImageElement;
    headline = content.querySelector("#hl") as HTMLElement;
    badge = content.querySelector("#speed") as HTMLElement;
      },
  async seek(t) {
    const { part, capture } = where(t);
    headline.textContent = PARTS[part][1];
    headline.style.opacity = String(Math.min(1, (t - starts[part] + 200) / 300));
    const speed = Math.round(speeds[part]);
    badge.textContent = speed > 1 ? `${speed}x speed` : "";
    await show(img, `frames/${pad(frameIndex(TIMES, capture))}.png`);
  },
};

export default scene;
