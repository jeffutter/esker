// Explainer effect kit. Embedded in the binary and served as /__kit.js (types stripped).
//
// Every effect is a pure function of the seek time: it creates paused Web Animations
// through scene.animate, or registers a scene.onSeek callback that writes only from t.
// Nothing here reads Date, Math.random, requestAnimationFrame or earlier state.

export interface EffectOptions {
	/** Start time: milliseconds from scene start, or a cue name such as "intro" or "intro+0.3s". */
	at?: number | string;
	/** Length in milliseconds. */
	duration?: number;
	easing?: string;
}

export interface SceneLike {
	root: ShadowRoot;
	random(): number;
	animate(el: Element, keyframes: Keyframe[], o?: { at?: number; duration?: number; easing?: string }): Animation;
	at(spec: number | string): number;
	onSeek(fn: (t: number) => void | Promise<void>): void;
}

const SHAPES = "path,rect,circle,ellipse,polygon,polyline,line";

function opts(scene: SceneLike, o: EffectOptions, fallbackDuration: number) {
	return { at: o.at === undefined ? 0 : scene.at(o.at), duration: o.duration ?? fallbackDuration, easing: o.easing ?? "linear" };
}

/** The shapes an outline effect acts on: the element itself, or a group's shapes in document order. */
function shapesOf(el: Element): SVGGeometryElement[] {
	if (el.matches(SHAPES)) return [el as SVGGeometryElement];
	return [...el.querySelectorAll<SVGGeometryElement>(SHAPES)];
}

/** Hides the outline of `shape` and animates it into view over [at, at + duration]. */
function strokeReveal(scene: SceneLike, shape: SVGGeometryElement, at: number, duration: number, easing: string) {
	// pathLength=1 makes the dash unit "whole outline" for every shape, whatever its size.
	shape.setAttribute("pathLength", "1");
	shape.style.strokeDasharray = "1";
	scene.animate(shape, [{ strokeDashoffset: 1 }, { strokeDashoffset: 0 }], { at, duration, easing });
}

export function fade(scene: SceneLike, el: Element, o: EffectOptions = {}): void {
	const { at, duration, easing } = opts(scene, o, 500);
	scene.animate(el, [{ opacity: 0 }, { opacity: 1 }], { at, duration, easing });
}

export function rise(scene: SceneLike, el: Element, o: EffectOptions = {}): void {
	const { at, duration, easing } = opts(scene, o, 600);
	scene.animate(
		el,
		[
			{ opacity: 0, transform: "translateY(24px)" },
			{ opacity: 1, transform: "translateY(0)" },
		],
		{ at, duration, easing },
	);
}

export function pop(scene: SceneLike, el: Element, o: EffectOptions = {}): void {
	const { at, duration, easing } = opts(scene, o, 500);
	(el as HTMLElement).style.transformOrigin = "center";
	(el as HTMLElement).style.transformBox = "fill-box";
	scene.animate(
		el,
		[
			{ opacity: 0, transform: "scale(0.6)", offset: 0 },
			{ opacity: 1, transform: "scale(1.08)", offset: 0.6 },
			{ opacity: 1, transform: "scale(1)", offset: 1 },
		],
		{ at, duration, easing },
	);
}

export function swing(scene: SceneLike, el: Element, o: EffectOptions & { angle?: number } = {}): void {
	const { at, duration, easing } = opts(scene, o, 1200);
	const a = o.angle ?? 12;
	(el as HTMLElement).style.transformOrigin = "top center";
	(el as HTMLElement).style.transformBox = "fill-box";
	// Damped pendulum: each swing is smaller and opposite, ending at rest.
	const swings = [1, -0.6, 0.36, -0.2, 0];
	scene.animate(
		el,
		swings.map((k, i) => ({ transform: `rotate(${a * k}deg)`, offset: i / (swings.length - 1) })),
		{ at, duration, easing },
	);
}

/** Draws the outline of an SVG shape (or of every shape in a group). Fill is not touched. */
export function draw(scene: SceneLike, el: Element, o: EffectOptions = {}): void {
	const { at, duration, easing } = opts(scene, o, 800);
	for (const s of shapesOf(el)) strokeReveal(scene, s, at, duration, easing);
}

/**
 * Draws the outline over the first 60% of the duration, then fades the fill in over
 * the rest. Before the fill starts its opacity is 0.
 */
export function build(scene: SceneLike, el: Element, o: EffectOptions = {}): void {
	const { at, duration, easing } = opts(scene, o, 1000);
	const strokeMs = duration * 0.6;
	for (const s of shapesOf(el)) {
		strokeReveal(scene, s, at, strokeMs, easing);
		scene.animate(s, [{ fillOpacity: 0 }, { fillOpacity: 1 }], {
			at: at + strokeMs,
			duration: duration - strokeMs,
			easing,
		});
	}
}

/** Highlighter sweep behind text, left to right. */
export function mark(scene: SceneLike, el: Element, o: EffectOptions & { color?: string } = {}): void {
	const { at, duration, easing } = opts(scene, o, 600);
	const h = el as HTMLElement;
	h.style.backgroundImage = `linear-gradient(${o.color ?? "#ffe14d"}, ${o.color ?? "#ffe14d"})`;
	h.style.backgroundRepeat = "no-repeat";
	h.style.backgroundPosition = "left center";
	scene.animate(h, [{ backgroundSize: "0% 100%" }, { backgroundSize: "100% 100%" }], { at, duration, easing });
}

/** Fades to `to` (default 0.3) from `at` and stays there. */
export function dim(scene: SceneLike, el: Element, o: EffectOptions & { to?: number } = {}): void {
	const { at, duration, easing } = opts(scene, o, 400);
	const to = o.to ?? 0.3;
	scene.animate(el, [{ opacity: 1 }, { opacity: to }], { at, duration, easing });
}

/** Fades from 1 to 0 over [at, at + duration] and stays hidden. Visible before `at`. */
export function fadeOut(scene: SceneLike, el: Element, o: EffectOptions = {}): void {
	const { at, duration, easing } = opts(scene, o, 400);
	scene.animate(el, [{ opacity: 1 }, { opacity: 0 }], { at, duration, easing });
}

/** Counts the element's text from `from` to `to`. Written from t alone on every seek. */
export function count(
	scene: SceneLike,
	el: Element,
	o: EffectOptions & { from?: number; to: number; decimals?: number; prefix?: string; suffix?: string },
): void {
	const { at, duration } = opts(scene, o, 1000);
	const from = o.from ?? 0;
	const decimals = o.decimals ?? 0;
	const text = (t: number) => {
		const p = Math.min(1, Math.max(0, (t - at) / duration));
		const eased = 1 - (1 - p) ** 3;
		return `${o.prefix ?? ""}${(from + (o.to - from) * eased).toFixed(decimals)}${o.suffix ?? ""}`;
	};
	el.textContent = text(0);
	scene.onSeek((t) => {
		el.textContent = text(t);
	});
}
