// Esker in-page runtime. Embedded in the binary and served as /__runtime.js.
//
// A scene page loads this with <script type="module" src="/__runtime.js">. It imports
// scene.ts beside the page (types already stripped by the server), mounts the scene once into an open
// shadow root, waits for fonts and images, and only then defines window.__seek(ms).
// The Stage polls for __seek, so its existence means "ready". If loading fails the
// message is left in window.__sceneError and Stage reports it.
//
// Scene contract: export default { mount(root, scene), seek?(t, scene) }.
//   scene.animate(el, keyframes, { at, duration, easing }) - Web Animation, paused and persisted;
//                                                             `at` is ms or "cue", "cue+0.3s", "1.5s",
//                                                             "beat:3", "bar:2+0.1s" (needs [beats]).
//                                                             Calls made in mount combine per element and
//                                                             property in start order, see sequence()
//   scene.cues                                              - narration <mark> names to scene-local ms
//   scene.at(spec)                                          - resolve `at` to ms (for kit options)
//   scene.random()                                          - seeded PRNG, same sequence every run
//   scene.onSeek(fn)                                        - fn(t) runs on every seek before def.seek;
//                                                             a returned promise is awaited
//   scene.root                                              - the shadow root
// Everything a scene shows must be a pure function of the time passed to __seek.

// Relative to the page, so the same page works at /index.html and under /scene/<id>/ in preview.
const SCENE_URL = new URL("scene.ts", location.href).href;

// mulberry32: tiny seeded generator. The seed is fixed so renders repeat exactly.
function makeRandom(seed) {
	let a = seed >>> 0;
	return () => {
		a = (a + 0x6d2b79f5) >>> 0;
		let t = a;
		t = Math.imul(t ^ (t >>> 15), t | 1);
		t ^= t + Math.imul(t ^ (t >>> 7), t | 61);
		return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
	};
}

// Cue names ("two-hashes") and their scene-local times, from /__cues.json (the project's
// narration marks). `cuesError` is set when the project could not be loaded; it is thrown only
// when a scene names a cue, so a scene that uses plain times is unaffected.
let cues = {};
let cuesError = null;
// The beat grid as this scene sees it, from /__beats.json: null without a [beats] table.
// `beatsError` is set when the project could not be loaded.
let beats = null;
let beatsError = null;

// "1.5s" or "500ms" as whole milliseconds; digits and "." only, so cue names never parse.
function parseDuration(s) {
	const m = /^([0-9.]+)(ms|s)$/.exec(s);
	if (!m || Number.isNaN(Number(m[1]))) return null;
	return Math.round(Number(m[1]) * (m[2] === "s" ? 1000 : 1));
}

function cueMs(name) {
	if (name in cues) return cues[name];
	if (cuesError) throw new Error(cuesError);
	const known = Object.keys(cues);
	throw new Error(`unknown cue ${JSON.stringify(name)} (known: ${known.length ? known.join(", ") : "none"})`);
}

// "beat:3", "bar:2" or "bar:2+0.1s" (1-based) as scene-local ms, or null when `s` is not that
// form. Repeats BeatGrid::position in project.rs; keep the two in step.
function beatMs(s) {
	const m = /^(beat|bar):([0-9.]*)(?:([+-])(.*))?$/.exec(s);
	if (!m) {
		if (/^(beat|bar):/.test(s)) throw new Error(`${JSON.stringify(s)}: expected ${s.split(":")[0]}:<count> with an optional +/- offset`);
		return null;
	}
	if (!beats) {
		throw new Error(beatsError || `${JSON.stringify(s)} needs a [beats] table (bpm = ...) in video.toml`);
	}
	const n = Number(m[2]);
	if (m[2] === "" || Number.isNaN(n) || n < 1) {
		throw new Error(`${JSON.stringify(s)} needs a count of 1 or more, such as "${m[1]}:1"`);
	}
	let offset = 0;
	if (m[3] !== undefined) {
		const d = parseDuration(m[4]);
		if (d === null) throw new Error(`${JSON.stringify(s)}: the offset after the count must be like +0.1s or -200ms`);
		offset = m[3] === "+" ? d : -d;
	}
	const base = m[1] === "beat"
		? beats.first_beat_ms + (n - 1) * beats.beat_ms
		: beats.first_downbeat_ms + (n - 1) * beats.beats_per_bar * beats.beat_ms;
	const ms = Math.round(Math.max(0, base) + offset);
	if (ms < 0) throw new Error(`${JSON.stringify(s)} is before the start of the scene`);
	return ms;
}

// Scene-local milliseconds from a number or a string: a cue ("two-hashes"), a cue with an
// offset ("two-hashes+0.3s", "two-hashes-200ms"), "1.5s", "500ms" or plain milliseconds.
// The same grammar as the TIME of `esker still SCENE@TIME`. Cue names may contain "-"; a trailing
// "-<duration>" is an offset only when it parses as one.
function resolveAt(at) {
	if (at === undefined) return 0;
	if (typeof at === "number") return at;
	const s = String(at).trim();
	if (/^[0-9]+$/.test(s)) return Number(s);
	const b = beatMs(s);
	if (b !== null) return b;
	const d = parseDuration(s);
	if (d !== null) return d;
	if (s in cues) return cues[s];
	for (let i = s.length - 1; i > 0; i--) {
		const c = s[i];
		if (c !== "+" && c !== "-") continue;
		const offset = parseDuration(s.slice(i + 1));
		if (offset === null || !(s.slice(0, i) in cues)) continue;
		const ms = cues[s.slice(0, i)] + (c === "+" ? offset : -offset);
		if (ms < 0) throw new Error(`${JSON.stringify(s)} is before the start of the scene`);
		return ms;
	}
	return cueMs(s);
}

async function loadCues() {
	let res;
	try {
		res = await fetch(new URL("__cues.json", location.href));
	} catch {
		return;
	}
	if (res.ok) cues = await res.json();
	else if (res.status !== 404) cuesError = await res.text();
	try {
		res = await fetch(new URL("__beats.json", location.href));
	} catch {
		return;
	}
	if (res.ok) beats = await res.json();
	else if (res.status !== 404) beatsError = await res.text();
}

// The project's style, if video.toml names one: tokens as :host rules are adopted by the shadow
// root (it has no :root), @font-face blocks go in the document head (Chrome ignores them in a
// shadow tree). Both are rewritten by the server. 404 means no style; any other failure is
// reported, because the scene would silently render without its tokens.
async function loadStyle(root) {
	const get = async (name) => {
		const res = await fetch(new URL(name, location.href));
		if (res.status === 404) return null;
		if (!res.ok) throw new Error(await res.text());
		return res.text();
	};
	const tokens = await get("__style.css");
	if (tokens === null) return;
	const fonts = await get("__style-fonts.css");
	if (fonts) {
		const el = document.createElement("style");
		el.textContent = fonts;
		document.head.append(el);
	}
	// Adopted, not a <style> child: scenes commonly set root.innerHTML, which would remove one.
	const sheet = new CSSStyleSheet();
	sheet.replaceSync(tokens);
	root.adoptedStyleSheets = [...root.adoptedStyleSheets, sheet];
}

// Every open shadow root under `start`, found by walking the DOM.
function openShadowRoots(start, out = []) {
	for (const el of start.querySelectorAll("*")) {
		if (el.shadowRoot) {
			out.push(el.shadowRoot);
			openShadowRoots(el.shadowRoot, out);
		}
	}
	return out;
}

function documentOrRoots() {
	return [document, ...openShadowRoots(document)];
}

async function whenAssetsReady(roots) {
	await document.fonts.ready;
	const imgs = roots.flatMap((r) => [...r.querySelectorAll("img")]);
	await Promise.all(imgs.map((i) => i.decode().catch(() => {})));
}

function seekAnimations(t, created) {
	// Retain every animation ever seen. A finished or no-fill animation drops out of
	// getAnimations(), and a later seek to an earlier time must still reset it.
	for (const r of documentOrRoots()) {
		for (const a of r.getAnimations()) if (!created.includes(a)) created.push(a);
	}
	for (const a of created) {
		// Scroll- and view-driven animations have their own timeline and refuse a time.
		// Scenes drive those by setting scroll position from seek().
		if (a.timeline !== document.timeline) continue;
		a.pause();
		if (a.persist) a.persist();
		a.currentTime = t;
	}
}

// The names of the CSS properties that a keyframe from getKeyframes() sets.
function keyframeProperties(keyframe) {
	return Object.keys(keyframe).filter((k) => !["offset", "computedOffset", "easing", "composite"].includes(k));
}

// Turns the animations that mount started (`records`, in call order) into one timeline per
// element and property: before the earliest start its first keyframe shows, from then on the
// animation with the latest start that has begun wins, and a finished one holds its end state.
// Equal starts: the later call wins. composite "add" still adds, in start order.
//
// Web Animations alone gives neither: fill "backwards" lets a later animation cover earlier
// ones, and the composite order is creation order, not start order. Properties are matched by
// name, so a shorthand in one call and its longhand in another are not seen as the same one.
function sequence(records, created) {
	const live = records.filter((r) => r.animation.effect);
	// Array sort is stable, so equal starts stay in call order.
	const ordered = live.map((r) => ({ effect: r.animation.effect, start: r.start })).sort((a, b) => a.start - b.start);
	// Composite order belongs to the Animation object, so move the effects between the objects.
	// The handle that scene.animate returned may then drive another call's effect.
	if (ordered.some((o, i) => o.effect !== live[i].animation.effect)) {
		for (const r of live) r.animation.effect = null;
		live.forEach((r, i) => (r.animation.effect = ordered[i].effect));
	}

	// Backwards fill is per animation, not per property, so it is replaced by a "hold": an extra
	// animation over [0, start) of only the properties that this animation is the first to set.
	const earliest = new Map(); // element -> Map(property -> its earliest start)
	for (const { effect, start } of ordered) {
		effect.updateTiming({ fill: "forwards" });
		const frames = effect.getKeyframes();
		if (!earliest.has(effect.target)) earliest.set(effect.target, new Map());
		const first = earliest.get(effect.target);
		for (const p of frames.flatMap(keyframeProperties)) if (!first.has(p)) first.set(p, start);
		if (start <= 0) continue;
		// Without a keyframe at offset 0 the underlying value shows until the start.
		const held = {};
		for (const frame of frames) {
			if (frame.computedOffset !== 0) continue;
			for (const p of keyframeProperties(frame)) {
				if (first.get(p) !== start) continue;
				held[p] = frame[p];
				held.composite = frame.composite;
			}
		}
		if (Object.keys(held).length === 0) continue;
		const hold = effect.target.animate([held, held], { duration: start, fill: "none" });
		hold.pause();
		// A no-fill animation drops out of getAnimations(), so seekAnimations may never see it.
		created.push(hold);
	}
}

function seekSvg(t) {
	for (const r of documentOrRoots()) {
		for (const svg of r.querySelectorAll("svg")) {
			if (svg.pauseAnimations) {
				svg.pauseAnimations();
				svg.setCurrentTime(t / 1000);
			}
		}
	}
}

// The browser's error for a failed module import ("Failed to fetch dynamically imported
// module") names no specifier. Walk the scene's relative imports and name the first one the
// server cannot serve; fall back to the original error.
async function diagnoseImport(original) {
	const orig = String((original && original.stack) || original);
	const re = /(?:\bfrom\s*|\bimport\s*\(?\s*)["'](\.{1,2}\/[^"']+)["']/g;
	const seen = new Set();
	const queue = [[SCENE_URL, 0]];
	try {
		while (queue.length) {
			const [url, depth] = queue.shift();
			if (seen.has(url)) continue;
			seen.add(url);
			const res = await fetch(url);
			if (!res.ok) continue;
			const text = await res.text();
			for (const m of text.matchAll(re)) {
				const target = new URL(m[1], url).href;
				const r = await fetch(target);
				if (!r.ok) {
					return `failed to import "${m[1]}" (${target}, HTTP ${r.status}) from ${url}: ${orig}`;
				}
				if (depth < 4) queue.push([target, depth + 1]);
			}
		}
	} catch (_) {}
	return orig;
}

async function boot() {
	await loadCues();
	let mod;
	try {
		mod = await import(SCENE_URL);
	} catch (e) {
		throw new Error(await diagnoseImport(e));
	}
	const def = mod.default ?? {};
	const host = document.createElement("div");
	host.id = "scene-root";
	document.body.append(host);
	const root = host.attachShadow({ mode: "open" });

	const created = [];
	const records = [];
	const seekHooks = [];
	const scene = {
		root,
		cues,
		at: resolveAt,
		onSeek(fn) {
			seekHooks.push(fn);
		},
		random: makeRandom(0x5eed),
		animate(el, keyframes, { at, duration, easing = "linear" } = {}) {
			const start = resolveAt(at);
			// "both" until sequence() runs, so that mount measures elements at their start state.
			const a = el.animate(keyframes, {
				delay: start,
				duration,
				easing,
				fill: "both",
			});
			a.pause();
			a.persist();
			created.push(a);
			records.push({ animation: a, start });
			return a;
		},
	};
	// Base sheet for every scene, with or without a style. The UA default is
	// svg:not(:root) { overflow: hidden }, which cuts a stroke centred on the svg edge in half;
	// this also overrides an overflow="hidden" presentation attribute. :where keeps specificity
	// at 0 so a scene's own `svg { overflow: hidden }` or inline style still wins.
	const base = new CSSStyleSheet();
	base.replaceSync(":where(svg) { overflow: visible }");
	root.adoptedStyleSheets = [...root.adoptedStyleSheets, base];
	await loadStyle(root);
	await def.mount?.(root, scene);
	sequence(records, created);
	// Stop every animation at 0 before the first frame is drawn. One that runs in
	// real time for even a frame hands the compositor a start time that a later
	// seek does not always replace.
	seekAnimations(0, created);
	await whenAssetsReady(documentOrRoots());

	// Run hooks, then the scene's own seek, in order. Only hand back a promise when
	// something is async, so the common synchronous path stays synchronous.
	window.__seek = (t) => {
		seekAnimations(t, created);
		seekSvg(t);
		const pending = [];
		for (const fn of [...seekHooks, (x) => def.seek?.(x, scene)]) {
			const r = fn(t);
			if (r && typeof r.then === "function") pending.push(r);
		}
		return pending.length ? Promise.all(pending).then(() => undefined) : undefined;
	};
}

boot().catch((e) => {
	window.__sceneError = String((e && e.stack) || e);
});
