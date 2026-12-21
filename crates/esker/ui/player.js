// The preview player. It keeps one piece of state, the time t of the current scene, and every
// scrub or playback tick puts the scene in the state for that t by calling the scene's
// window.__seek(t). Seeks are serialized and the newest request wins, so any order of seeks
// ends in the same picture.
"use strict";

const $ = (id) => document.getElementById(id);
const els = {
  title: $("title"), scene: $("scene"), error: $("error"), viewport: $("viewport"),
  frame: $("frame"), play: $("play"), scrub: $("scrub"), time: $("time"),
  cues: $("cues"), audio: $("audio"), mix: $("mix"), mixStatus: $("mix-status"),
  markers: $("markers"), add: $("comment-add"), box: $("comment-box"), text: $("comment-text"),
  at: $("comment-at"), save: $("comment-save"), cancel: $("comment-cancel"),
  detail: $("marker-detail"), dStatus: $("marker-status"), dTime: $("marker-time"),
  dText: $("marker-text"), dNote: $("marker-note"), dNoteInput: $("marker-note-input"),
  action: $("marker-action"), close: $("marker-close"),
};
const POLL_MS = 50;
const READY_TIMEOUT_MS = 30000;
const STORE = "esker-preview";

let project = null;      // /api/project, when it loaded
let sceneId = null;
let t = 0;               // ms, scene-local: the only state the picture depends on
let loaded = null;       // the scene whose iframe is loaded and ready
let playing = false;
let playClock = null;    // { wall, from } while playing; the take or the mix re-anchors it while it sounds
let played = 0;          // ms, the furthest this playback has shown
let mix = null;          // { version, starts } while /api/mix says the mix of what is on disk is ready
let wanted = null;       // the newest requested time not yet applied
let applying = null;     // the in-flight apply loop
let comments = [];       // /api/comments, every status
let selected = null;     // id of the comment whose detail is open
let draftAt = null;      // time of the comment being written

function showError(msg) {
  els.error.hidden = !msg;
  els.error.textContent = msg || "";
}

function save() {
  try { sessionStorage.setItem(STORE, JSON.stringify({ sceneId, t })); } catch {}
}

function fit() {
  if (!project) return;
  const [w, h] = project.size;
  const box = els.viewport.parentElement.getBoundingClientRect();
  const k = Math.min((box.width - 32) / w, (box.height - 32) / h, 1);
  els.viewport.style.width = `${w * k}px`;
  els.viewport.style.height = `${h * k}px`;
  els.frame.style.width = `${w}px`;
  els.frame.style.height = `${h}px`;
  els.frame.style.transform = `scale(${k})`;
}

const sceneInfo = () => project && project.scenes.find((s) => s.id === sceneId);

// Waits for the scene's __seek to exist, like the render Stage does; a failed load shows its error.
async function ready(win) {
  const deadline = performance.now() + READY_TIMEOUT_MS;
  while (performance.now() < deadline) {
    if (typeof win.__seek === "function") return true;
    if (win.__sceneError) { showError(`scene ${sceneId}: ${win.__sceneError}`); return false; }
    await new Promise((r) => setTimeout(r, POLL_MS));
  }
  showError(`scene ${sceneId} did not define window.__seek`);
  return false;
}

async function loadScene(id) {
  loaded = null;
  els.frame.src = `/scene/${encodeURIComponent(id)}/index.html`;
  await new Promise((r) => els.frame.addEventListener("load", r, { once: true }));
  if (id !== sceneId) return;
  if (await ready(els.frame.contentWindow) && id === sceneId) { showError(""); loaded = id; }
}

// Applies the newest wanted time; a time requested while one is applying replaces the older one.
function seek(ms) {
  t = Math.max(0, Math.round(ms));
  wanted = t;
  els.scrub.value = t;
  els.time.textContent = `${t} ms`;
  save();
  if (!applying) {
    applying = (async () => {
      await null; // let `applying` be assigned before the loop can finish
      while (wanted !== null) {
        const ms = wanted;
        wanted = null;
        if (loaded === sceneId) {
          try { await els.frame.contentWindow.__seek(ms); }
          catch (e) { showError(`scene ${sceneId}: ${e && e.stack || e}`); }
        }
      }
      applying = null;
    })();
  }
  return applying || Promise.resolve();
}

async function selectScene(id, at) {
  pause();
  sceneId = id;
  els.scene.value = id;
  const info = sceneInfo();
  els.scrub.max = info.duration_ms;
  els.cues.length = 1;
  for (const [name, ms] of Object.entries(info.cues).sort((a, b) => a[1] - b[1])) {
    els.cues.add(new Option(`${name} (${ms} ms)`, String(ms)));
  }
  closeDetail();
  renderMarkers();
  els.audio.src = info.take ? `/takes/${encodeURIComponent(id)}.wav` : "";
  await loadScene(id);
  await seek(Math.min(at, info.duration_ms));
}

// Review comments. The server owns comments.json; this only mirrors it and renders the markers
// of the current scene on the scrubber (left = time / duration).
async function api(path, body) {
  const res = await fetch(path, body === undefined ? {} : {
    method: "POST", headers: { "content-type": "application/json" }, body: JSON.stringify(body),
  });
  const json = await res.json();
  if (!res.ok) throw new Error(json.error || res.statusText);
  return json;
}

async function loadComments() {
  try { comments = (await api("/api/comments")).comments; renderMarkers(); }
  catch (e) { showError(String(e.message || e)); }
}

function renderMarkers() {
  els.markers.replaceChildren();
  const info = sceneInfo();
  if (!info) return;
  for (const c of comments.filter((x) => x.scene === sceneId)) {
    const b = document.createElement("button");
    b.type = "button";
    b.className = "marker";
    b.dataset.id = String(c.id);
    b.dataset.status = c.status;
    b.title = `#${c.id} ${c.status}: ${c.text}`;
    b.style.left = `${Math.min(100, (c.time_ms / Math.max(1, info.duration_ms)) * 100)}%`;
    b.addEventListener("click", () => openDetail(c.id));
    els.markers.append(b);
  }
  if (selected !== null) openDetail(selected);
}

function openDetail(id) {
  const c = comments.find((x) => x.id === id);
  if (!c) { selected = null; els.detail.hidden = true; return; }
  selected = id;
  els.detail.hidden = false;
  els.dStatus.textContent = c.status;
  els.dTime.textContent = `#${c.id} at ${c.time_ms} ms`;
  els.dText.textContent = c.text;
  els.dNote.hidden = !c.note;
  els.dNote.textContent = c.note ? `Note: ${c.note}` : "";
  const open = c.status !== "addressed";
  els.action.textContent = open ? "Resolve" : "Reopen";
  els.action.dataset.do = open ? "resolve" : "reopen";
  els.dNoteInput.hidden = !open;
}

function closeDetail() { selected = null; els.detail.hidden = true; }

function openBox() {
  pause();
  draftAt = t;
  els.at.textContent = `${sceneId} at ${t} ms`;
  els.box.hidden = false;
  els.text.focus();
}

function closeBox() { els.box.hidden = true; els.text.value = ""; draftAt = null; }

async function saveComment() {
  if (draftAt === null) return;
  try {
    await api("/api/comments", { scene: sceneId, time_ms: draftAt, text: els.text.value });
    closeBox();
    await loadComments();
  } catch (e) { showError(String(e.message || e)); }
}

async function toggleComment() {
  if (selected === null) return;
  const action = els.action.dataset.do;
  const body = action === "resolve" ? { note: els.dNoteInput.value } : {};
  try {
    await api(`/api/comments/${selected}/${action}`, body);
    els.dNoteInput.value = "";
    await loadComments();
  } catch (e) { showError(String(e.message || e)); }
}

els.add.addEventListener("click", openBox);
els.scrub.addEventListener("dblclick", openBox);
els.save.addEventListener("click", saveComment);
els.cancel.addEventListener("click", closeBox);
els.action.addEventListener("click", toggleComment);
els.close.addEventListener("click", closeDetail);
window.addEventListener("focus", loadComments);

function pause() {
  playing = false;
  playClock = null;
  els.play.textContent = "Play";
  els.audio.pause();
  els.mix.pause();
}

// The sound of the video: the server's mix of narration, music and effects, made with render's
// own code. Scene time t is video time mixStart() + t. Without a ready mix each scene plays its take.
const mixStart = () => (mix && sceneId in mix.starts ? mix.starts[sceneId] : null);

function startAudio(from) {
  const info = sceneInfo();
  const start = mixStart();
  if (start !== null) {
    els.audio.pause();
    els.mix.currentTime = (start + from) / 1000;
    els.mix.play().catch(() => {});
    return;
  }
  els.mix.pause();
  // Past the take's end the seek would clamp to it and drag the picture back. Negated so that
  // the audio still starts while its duration is unknown (NaN).
  if (info.take && !(from >= els.audio.duration * 1000)) {
    els.audio.currentTime = from / 1000;
    els.audio.play().catch(() => {});
  }
}

const MIX_NOTE = {
  building: "mixing music and effects - playing narration only until it is ready",
  unavailable: "ffmpeg not found - playing narration only",
};

// Takes the newest /api/mix answer. Whatever is not the ready mix of the current version is
// dropped at once, so a mix that is out of date is never played as current.
function applyMix(s) {
  const ready = s && s.state === "ready" ? { version: s.version, starts: s.starts } : null;
  if (!(ready && mix && mix.version === ready.version)) {
    const was = mix !== null;
    mix = ready;
    els.mix.pause();
    if (ready) els.mix.src = `/mix/${ready.version}`;
    else els.mix.removeAttribute("src");
    if (playing && (was || ready)) startAudio(t);
  }
  let note = "";
  if (!s) note = "";
  else if (s.state === "failed") note = `mix failed: ${s.message} - playing narration only`;
  else note = MIX_NOTE[s.state] || "";
  els.mixStatus.hidden = !note;
  els.mixStatus.textContent = note;
}

// Polled, not pushed: audio files outside scenes/ and takes/ are not watched.
async function pollMix() {
  let s = null;
  try { s = await (await fetch("/api/mix")).json(); } catch {}
  applyMix(s);
  setTimeout(pollMix, s && s.state === "building" ? 300 : 1000);
}

function tick() {
  if (!playing) return;
  const info = sceneInfo();
  // A take is shorter than its scene (tail and transition frames): past its end the wall clock
  // runs on from the last time the audio gave. The mix covers the whole video, so it always gives one.
  const start = mixStart();
  if (start !== null && !els.mix.paused) {
    playClock = { wall: performance.now(), from: els.mix.currentTime * 1000 - start };
  } else if (start === null && info.take && !els.audio.paused) {
    playClock = { wall: performance.now(), from: els.audio.currentTime * 1000 };
  }
  // An audio element's currentTime can step back a millisecond as its output starts; the picture
  // holds instead of following it.
  played = Math.max(played, playClock.from + (performance.now() - playClock.wall));
  const ms = played;
  if (ms >= info.duration_ms) { seek(info.duration_ms); pause(); return; }
  seek(ms);
  requestAnimationFrame(tick);
}

// The Play click is also the user gesture browsers require before audio may start.
function play() {
  const info = sceneInfo();
  if (!info) return;
  const from = t >= info.duration_ms ? 0 : t;
  playing = true;
  played = from;
  playClock = { wall: performance.now(), from };
  els.play.textContent = "Pause";
  startAudio(from);
  requestAnimationFrame(tick);
}

els.play.addEventListener("click", () => (playing ? pause() : play()));
els.scrub.addEventListener("input", () => { pause(); seek(Number(els.scrub.value)); });
els.scene.addEventListener("change", () => selectScene(els.scene.value, 0));
els.cues.addEventListener("change", () => {
  if (els.cues.value !== "") { pause(); seek(Number(els.cues.value)); }
  els.cues.selectedIndex = 0;
});
window.addEventListener("resize", fit);

async function init() {
  const res = await fetch("/api/project");
  const body = await res.json();
  if (body.error) { showError(body.error); return; }
  project = body;
  els.title.textContent = project.title;
  document.title = `${project.title} - preview`;
  for (const s of project.scenes) els.scene.add(new Option(s.id, s.id));
  fit();
  await loadComments();
  let saved = {};
  try { saved = JSON.parse(sessionStorage.getItem(STORE) || "{}"); } catch {}
  const id = project.scenes.some((s) => s.id === saved.sceneId) ? saved.sceneId : project.scenes[0]?.id;
  if (id) await selectScene(id, saved.sceneId === id ? saved.t || 0 : 0);
}

// Any change on disk reloads the page; init() restores the scene and time from sessionStorage.
const events = new EventSource("/events");
events.addEventListener("reload", () => location.reload());

// For tests and the curious: seek(sceneId, ms) resolves once the scene shows that time.
window.__preview = {
  seek: async (id, ms) => {
    if (id !== sceneId) await selectScene(id, ms);
    await seek(ms);
  },
  state: () => ({ sceneId, t, loaded }),
  comments: () => comments,
  play: () => play(),
  pause: () => pause(),
  mix: () => mix,
  // Which sound plays, and how far it is from where the picture is: ms the mix is ahead of
  // video time (scene start + t). Null offset unless the mix is the source.
  audio: () => {
    const start = mixStart();
    const source = start !== null ? "mix" : sceneInfo() && sceneInfo().take ? "take" : "none";
    return {
      source,
      playing: source === "mix" ? !els.mix.paused : !els.audio.paused,
      offsetMs: source === "mix" ? els.mix.currentTime * 1000 - (start + t) : null,
    };
  },
};

pollMix();
init().catch((e) => showError(String(e)));
