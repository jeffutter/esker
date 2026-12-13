// Explainer in-page runtime. Embedded in the binary and served as /__runtime.js.
//
// A scene page loads this with <script type="module" src="/__runtime.js">. It imports
// scene.ts beside the page (types already stripped by the server), mounts the scene once into an open
// shadow root, waits for fonts and images, and only then defines window.__seek(ms).
// The Stage polls for __seek, so its existence means "ready". If loading fails the
// message is left in window.__sceneError and Stage reports it.
//
// Scene contract: export default { mount(root, scene), seek?(t, scene) }.
//   scene.animate(el, keyframes, { at, duration, easing }) - Web Animation, paused and persisted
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

// Hook for named cues. A number is milliseconds from scene start. Named cues
// ("two-hashes", "two-hashes+0.3s") are resolved by a later milestone (EXP-M3);
// until then they are an error rather than a silent zero.
function resolveAt(at) {
	if (at === undefined) return 0;
	if (typeof at === "number") return at;
	throw new Error(`named cue ${JSON.stringify(at)} is not supported yet; use milliseconds`);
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

async function boot() {
	const mod = await import(SCENE_URL);
	const def = mod.default ?? {};
	const host = document.createElement("div");
	host.id = "scene-root";
	document.body.append(host);
	const root = host.attachShadow({ mode: "open" });

	const created = [];
	const seekHooks = [];
	const scene = {
		root,
		onSeek(fn) {
			seekHooks.push(fn);
		},
		random: makeRandom(0x5eed),
		animate(el, keyframes, { at, duration, easing = "linear" } = {}) {
			const a = el.animate(keyframes, {
				delay: resolveAt(at),
				duration,
				easing,
				fill: "both",
			});
			a.pause();
			a.persist();
			created.push(a);
			return a;
		},
	};
	await def.mount?.(root, scene);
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
