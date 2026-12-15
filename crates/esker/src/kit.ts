// Esker effect kit. Embedded in the binary and served as /__kit.js (types stripped).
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

import shapes from "/__shapes.js";

const SHAPES = "path,rect,circle,ellipse,polygon,polyline,line";
/** Everything draw() and build() hide and reveal: the shapes, and what has no outline to draw. */
const LEAVES = `${SHAPES},text,image,use,foreignObject`;
/** Their content is a definition, painted only where something refers to it. */
const DEFINITIONS = "defs,clipPath,mask,marker,pattern,symbol";

function opts(scene: SceneLike, o: EffectOptions, fallbackDuration: number) {
	return { at: o.at === undefined ? 0 : scene.at(o.at), duration: o.duration ?? fallbackDuration, easing: o.easing ?? "linear" };
}

/** Hides the outline of `shape` and animates it into view over [at, at + duration]. */
function strokeReveal(scene: SceneLike, shape: SVGGeometryElement, at: number, duration: number, easing: string) {
	// pathLength=1 makes the dash unit "whole outline" for every shape, whatever its size.
	shape.setAttribute("pathLength", "1");
	shape.style.strokeDasharray = "1";
	scene.animate(shape, [{ strokeDashoffset: 1 }, { strokeDashoffset: 0 }], { at, duration, easing });
}

/**
 * Keeps `el` unpainted until the effect has started: no fill, outline, marker or round-cap dot, and
 * `esker layout` skips it. The end keyframe is the element's own value, and visibility switches to it
 * as soon as progress is above 0. Always linear, so an overshooting easing cannot hide it again.
 */
function hideUntil(scene: SceneLike, el: Element, at: number, duration: number) {
	scene.animate(el, [{ visibility: "hidden", offset: 0 }], { at, duration, easing: "linear" });
}

/**
 * Animates every connect() arrow at or inside `el` as one arrow: the shaft is revealed from start
 * to tip over the first 80% of the duration, then the head and the label fade in over the rest.
 * Returns the arrows.
 */
function revealArrows(scene: SceneLike, el: Element, at: number, duration: number, easing: string): Element[] {
	const arrows = [...el.querySelectorAll("[data-arrow]")];
	if (el.matches("[data-arrow]")) arrows.push(el);
	const shaftMs = duration * 0.8;
	for (const arrow of arrows) {
		// connect() appends the shaft first.
		const [shaft, ...tip] = arrow.children;
		hideUntil(scene, shaft, at, duration);
		strokeReveal(scene, shaft as SVGGeometryElement, at, shaftMs, easing);
		// Opacity, not the outline: it hides the head's fill too, and the label has no outline.
		for (const part of tip) {
			scene.animate(part, [{ opacity: 0 }, { opacity: 1 }], { at: at + shaftMs, duration: duration - shaftMs, easing });
		}
	}
	return arrows;
}

/**
 * The reveal behind draw() and build(), over everything painted at or inside `el`. Nothing shows
 * before `at`. Outlines are drawn over [at, at + strokeMs]; fills, text and images fade in from
 * at + fillFromMs to the end of the effect. Each fade is a single from-keyframe, so it ends at the
 * element's own value.
 */
function reveal(
	scene: SceneLike,
	el: Element,
	{ at, duration, easing }: { at: number; duration: number; easing: string },
	strokeMs: number,
	fillFromMs: number,
) {
	const arrows = revealArrows(scene, el, at, duration, easing);
	const leaves = el.matches(LEAVES) ? [el] : [...el.querySelectorAll(LEAVES)];
	const fillIn = { at: at + fillFromMs, duration: duration - fillFromMs, easing };
	for (const leaf of leaves) {
		if (leaf.closest(DEFINITIONS) || arrows.some((arrow) => arrow.contains(leaf))) continue;
		hideUntil(scene, leaf, at, duration);
		if (leaf.matches(SHAPES)) {
			strokeReveal(scene, leaf as SVGGeometryElement, at, strokeMs, easing);
			scene.animate(leaf, [{ fillOpacity: 0, offset: 0 }], fillIn);
		} else if (leaf.matches("text")) {
			// Not opacity, which belongs to the scene's own fade() and dim() on the text.
			scene.animate(leaf, [{ fillOpacity: 0, strokeOpacity: 0, offset: 0 }], fillIn);
		} else {
			// fill-opacity does not apply to images, <use> content of its own colour or foreign content.
			scene.animate(leaf, [{ opacity: 0, offset: 0 }], fillIn);
		}
	}
}

export function fade(scene: SceneLike, el: Element, o: EffectOptions = {}): void {
	const { at, duration, easing } = opts(scene, o, 500);
	scene.animate(el, [{ opacity: 0 }, { opacity: 1 }], { at, duration, easing });
}

// rise, pop and swing add their transform to the element's own (composite "add"), so an element
// placed by a `transform` attribute stays put. Opacity is a separate animation because it must
// replace: added to the element's own 1, a fade from 0 would never show. pop and swing carry their
// pivot inside their keyframes, because the transform-origin and transform-box properties would
// also move the pivot of the element's own rotate and scale.
export function rise(scene: SceneLike, el: Element, o: EffectOptions = {}): void {
	const t = opts(scene, o, 600);
	scene.animate(el, [{ opacity: 0 }, { opacity: 1 }], t);
	scene.animate(
		el,
		[
			{ transform: "translateY(24px)", composite: "add" },
			{ transform: "translateY(0)", composite: "add" },
		],
		t,
	);
}

/**
 * Runs `measure` as if `animations` had no effect. Effects are paused at their start state while a
 * scene mounts; cancel() would instead reset the animation's play state.
 */
function atRest<T>(animations: Animation[], measure: () => T): T {
	const effects = animations.map((a) => a.effect);
	for (const a of animations) a.effect = null;
	const result = measure();
	animations.forEach((a, i) => (a.effect = effects[i]));
	return result;
}

/**
 * The point of the element's resting box at its horizontal centre and `ay` of its height (0 top,
 * 1 bottom), as coordinates for a translate() in a transform added to the element. They are relative
 * to the element's transform-origin, wherever the browser or the scene put it. transform(k) applied
 * between translate(point) and translate(-point) then leaves that point still.
 */
function pivot(el: Element, ay: number): { x: number; y: number } {
	const inSvg = el instanceof SVGElement && el.ownerSVGElement !== null;
	const h = el as HTMLElement;
	const box = inSvg
		? atRest(el.getAnimations({ subtree: true }), () => (el as SVGGraphicsElement).getBBox())
		: { x: 0, y: 0, width: h.offsetWidth ?? h.clientWidth, height: h.offsetHeight ?? h.clientHeight };
	const style = getComputedStyle(el);
	let [x, y] = style.transformOrigin.split(" ").map(parseFloat);
	// In SVG the origin is measured from the viewport unless transform-box names the element's box.
	if (inSvg && (style.transformBox === "fill-box" || style.transformBox === "content-box")) {
		x += box.x;
		y += box.y;
	}
	return { x: box.x + box.width / 2 - x, y: box.y + ay * box.height - y };
}

/** `transform` applied about `p`, as a keyframe value. */
function about(p: { x: number; y: number }, transform: string): string {
	return `translate(${p.x}px, ${p.y}px) ${transform} translate(${-p.x}px, ${-p.y}px)`;
}

export function pop(scene: SceneLike, el: Element, o: EffectOptions = {}): void {
	const t = opts(scene, o, 500);
	const p = pivot(el, 0.5);
	scene.animate(el, [{ opacity: 0, offset: 0 }, { opacity: 1, offset: 0.6 }, { opacity: 1, offset: 1 }], t);
	scene.animate(
		el,
		[
			{ transform: about(p, "scale(0.6)"), composite: "add", offset: 0 },
			{ transform: about(p, "scale(1.08)"), composite: "add", offset: 0.6 },
			{ transform: about(p, "scale(1)"), composite: "add", offset: 1 },
		],
		t,
	);
}

export function swing(scene: SceneLike, el: Element, o: EffectOptions & { angle?: number } = {}): void {
	const { at, duration, easing } = opts(scene, o, 1200);
	const a = o.angle ?? 12;
	const p = pivot(el, 0);
	// Damped pendulum: each swing is smaller and opposite, ending at rest.
	const swings = [1, -0.6, 0.36, -0.2, 0];
	scene.animate(
		el,
		swings.map((k, i) => ({ transform: about(p, `rotate(${a * k}deg)`), composite: "add", offset: i / (swings.length - 1) })),
		{ at, duration, easing },
	);
}

/**
 * Draws the outline of an SVG shape (or of every shape in a group), and fades the fills, text and
 * images in over the last 20% of the duration, as the outlines close. Nothing shows before `at`.
 * A connect() arrow draws its shaft first and shows its head and label when the shaft is there.
 */
export function draw(scene: SceneLike, el: Element, o: EffectOptions = {}): void {
	const t = opts(scene, o, 800);
	reveal(scene, el, t, t.duration, t.duration * 0.8);
}

/**
 * Draws the outline over the first 60% of the duration, then fades the fills, text and images in
 * over the rest. Nothing shows before `at`. A connect() arrow is revealed as draw() does it.
 */
export function build(scene: SceneLike, el: Element, o: EffectOptions = {}): void {
	const t = opts(scene, o, 1000);
	reveal(scene, el, t, t.duration * 0.6, t.duration * 0.6);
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

/** Parses the `<!-- params: a=1 b= -->` header of a shape definition into defaults and body. */
function parseShape(name: string, src: string): { defaults: Record<string, string>; body: string } {
	const m = /^\s*<!--\s*params:([^]*?)-->/.exec(src);
	const defaults: Record<string, string> = {};
	for (const pair of (m?.[1] ?? "").trim().split(/\s+/).filter(Boolean)) {
		const eq = pair.indexOf("=");
		if (eq < 0) throw new Error(`shape "${name}": bad params header entry "${pair}"`);
		defaults[pair.slice(0, eq)] = pair.slice(eq + 1);
	}
	return { defaults, body: m ? src.slice(m[0].length) : src };
}

function xmlEscape(v: string): string {
	return v.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;").replace(/"/g, "&quot;");
}

/**
 * Inserts a named shape definition as real SVG elements in a new <g> and returns the group.
 * `x` and `y` place it through a wrapper <g>, so a scene's own animation of the returned group's
 * `transform` does not move it back to the origin; `into` picks the SVG element to insert in
 * (default: the first <svg> in the scene). Other params fill the definition's {{slots}}. Call it
 * from mount.
 */
export function shape(
	scene: SceneLike,
	name: string,
	params: Record<string, string | number | Element | undefined> = {},
): SVGGElement {
	const defs = shapes as Record<string, string>;
	if (!Object.hasOwn(defs, name)) throw new Error(`unknown shape "${name}"; valid shapes: ${Object.keys(defs).join(", ")}`);
	const { defaults, body } = parseShape(name, defs[name]);
	const { x, y, into, ...slots } = params;
	for (const k of Object.keys(slots)) {
		if (!Object.hasOwn(defaults, k)) {
			throw new Error(`shape "${name}" has no param "${k}"; valid params: x, y, into, ${Object.keys(defaults).join(", ")}`);
		}
	}
	const values: Record<string, string> = { ...defaults };
	for (const [k, v] of Object.entries(slots)) if (v !== undefined) values[k] = String(v);
	const markup = body.replace(/\{\{(\w+)\}\}/g, (_, k: string) => xmlEscape(values[k] ?? ""));
	const target = (into as Element | undefined) ?? scene.root.querySelector("svg");
	if (!target) throw new Error(`shape "${name}": no <svg> in the scene to insert into; pass \`into\``);
	const g = document.createElementNS("http://www.w3.org/2000/svg", "g");
	g.innerHTML = markup;
	if (x === undefined && y === undefined) {
		target.appendChild(g);
	} else {
		const place = document.createElementNS("http://www.w3.org/2000/svg", "g");
		place.setAttribute("transform", `translate(${Number(x ?? 0)} ${Number(y ?? 0)})`);
		place.appendChild(g);
		target.appendChild(place);
	}
	return g;
}

const CONNECT_SIDES = ["top", "right", "bottom", "left", "auto"];

/**
 * The element's resting bounding box in its SVG's user space (viewBox units), robust to transforms.
 * Measured without every animation that can move the box: on the element, inside it, or between it
 * and the <svg>.
 */
function boxInSvg(el: SVGGraphicsElement, svg: SVGSVGElement): { x0: number; y0: number; x1: number; y1: number } {
	const animations = el.getAnimations({ subtree: true });
	for (let n = el.parentElement; n && n !== (svg as Element); n = n.parentElement) animations.push(...n.getAnimations());
	const { m, b } = atRest(animations, () => ({ m: svg.getScreenCTM()!.inverse().multiply(el.getScreenCTM()!), b: el.getBBox() }));
	const pts = [
		[b.x, b.y],
		[b.x + b.width, b.y],
		[b.x, b.y + b.height],
		[b.x + b.width, b.y + b.height],
	].map(([x, y]) => new DOMPoint(x, y).matrixTransform(m));
	const xs = pts.map((p) => p.x);
	const ys = pts.map((p) => p.y);
	return { x0: Math.min(...xs), y0: Math.min(...ys), x1: Math.max(...xs), y1: Math.max(...ys) };
}

/**
 * Draws an arrow from `fromEl` to `toEl` (SVG elements in the same <svg>) whose visible tip
 * lies on the border of `toEl`, whatever the stroke width. The head is a closed path drawn here
 * (no <marker>), so no refX or markerUnits is involved. `side` is the side of `toEl` the tip lands
 * on (default "auto": the side facing `fromEl`). Borders are the geometric bounding boxes (getBBox,
 * stroke excluded), measured at mount from the elements' resting geometry. Returns the new <g>,
 * marked data-arrow for draw() and build(); its head path carries data-tip="x,y", the visible tip in the SVG's user space.
 */
export function connect(
	scene: SceneLike,
	fromEl: Element,
	toEl: Element,
	o: { side?: string; label?: string; stroke?: string; strokeWidth?: number; headSize?: number } = {},
): SVGGElement {
	void scene;
	for (const [n, el] of [["fromEl", fromEl], ["toEl", toEl]] as const) {
		if (!(el instanceof SVGGraphicsElement) || !el.ownerSVGElement) {
			throw new Error(`connect: ${n} must be an SVG graphics element inside an <svg>`);
		}
	}
	const svg = (toEl as SVGGraphicsElement).ownerSVGElement!;
	if ((fromEl as SVGGraphicsElement).ownerSVGElement !== svg) throw new Error("connect: fromEl and toEl must be in the same <svg>");
	const side = o.side ?? "auto";
	if (!CONNECT_SIDES.includes(side)) throw new Error(`connect: unknown side "${side}"; valid sides: ${CONNECT_SIDES.join(", ")}`);
	const a = boxInSvg(fromEl as SVGGraphicsElement, svg);
	const b = boxInSvg(toEl as SVGGraphicsElement, svg);
	const ac = { x: (a.x0 + a.x1) / 2, y: (a.y0 + a.y1) / 2 };
	const bc = { x: (b.x0 + b.x1) / 2, y: (b.y0 + b.y1) / 2 };
	let s = side;
	if (s === "auto") {
		const dx = ac.x - bc.x;
		const dy = ac.y - bc.y;
		s = Math.abs(dx) / (b.x1 - b.x0 || 1) > Math.abs(dy) / (b.y1 - b.y0 || 1) ? (dx < 0 ? "left" : "right") : dy < 0 ? "top" : "bottom";
	}
	const end = { left: { x: b.x0, y: bc.y }, right: { x: b.x1, y: bc.y }, top: { x: bc.x, y: b.y0 }, bottom: { x: bc.x, y: b.y1 } }[s]!;
	const start = { left: { x: a.x1, y: ac.y }, right: { x: a.x0, y: ac.y }, top: { x: ac.x, y: a.y1 }, bottom: { x: ac.x, y: a.y0 } }[s]!;
	const sw = o.strokeWidth ?? 3;
	const size = o.headSize ?? 10 + 2 * sw;
	const stroke = o.stroke ?? "var(--color-fg)";
	const len = Math.hypot(end.x - start.x, end.y - start.y) || 1;
	const d = { x: (end.x - start.x) / len, y: (end.y - start.y) / len };
	// The head's round-joined outline extends sw/2 past its geometric tip, so pull the tip back.
	const tip = { x: end.x - (d.x * sw) / 2, y: end.y - (d.y * sw) / 2 };
	const base = { x: tip.x - d.x * size, y: tip.y - d.y * size };
	const hw = size * 0.45;
	const NS = "http://www.w3.org/2000/svg";
	const g = document.createElementNS(NS, "g");
	g.setAttribute("data-arrow", "");
	const line = document.createElementNS(NS, "line");
	line.setAttribute("x1", String(start.x));
	line.setAttribute("y1", String(start.y));
	line.setAttribute("x2", String(base.x));
	line.setAttribute("y2", String(base.y));
	line.setAttribute("stroke", stroke);
	line.setAttribute("stroke-width", String(sw));
	const head = document.createElementNS(NS, "path");
	head.setAttribute("d", `M${tip.x} ${tip.y}L${base.x - d.y * hw} ${base.y + d.x * hw}L${base.x + d.y * hw} ${base.y - d.x * hw}Z`);
	head.setAttribute("fill", stroke);
	head.setAttribute("stroke", stroke);
	head.setAttribute("stroke-width", String(sw));
	head.setAttribute("stroke-linejoin", "round");
	head.setAttribute("data-tip", `${end.x},${end.y}`);
	g.append(line, head);
	if (o.label !== undefined) {
		const t = document.createElementNS(NS, "text");
		t.setAttribute("x", String((start.x + base.x) / 2));
		t.setAttribute("y", String((start.y + base.y) / 2 - sw - 4));
		t.setAttribute("text-anchor", "middle");
		t.setAttribute("fill", "var(--color-fg)");
		t.setAttribute("style", "font-family:var(--font-body);font-size:var(--size-label)");
		t.textContent = o.label;
		g.appendChild(t);
	}
	svg.appendChild(g);
	return g;
}

/**
 * The class sheet of page(). All of it is in one cascade layer, so any rule of the scene's own wins
 * over it, although adopted sheets come after the scene's <style>. SVG presentation attributes lose
 * to every author rule, so each default for svg content is skipped where the attribute is set and
 * has no specificity (:where), which lets the classes win. The svg font is set on the outermost
 * <svg>, not on <text>, so that a class on a <g> reaches the text inside it. The var() fallbacks
 * keep drawings visible in a project without a style.
 */
const PAGE_CSS = `@layer esker {
	.page {
		position: absolute; inset: 0; box-sizing: border-box; display: flex; flex-direction: column;
		gap: var(--space-3); padding: var(--margin-safe); background-color: var(--color-bg);
		color: var(--color-fg); font: 400 var(--size-body) var(--font-body);
	}
	:where(.page) :where(h1, h2, h3, p, figure) { margin: 0 }
	.page > .content {
		flex: 1; min-height: 0; display: flex; flex-direction: column;
		align-items: center; justify-content: center; gap: var(--space-3);
	}
	.page > .content > svg:not([width]):not([height]) { width: 100%; flex: 1; min-height: 0 }

	:where(.page svg:not(svg svg):not([fill])) { fill: none }
	:where(.page svg:not(svg svg):not([stroke])) { stroke: var(--color-fg, currentColor) }
	:where(.page svg:not(svg svg):not([stroke-width])) { stroke-width: var(--stroke) }
	:where(.page svg:not(svg svg):not([stroke-linecap])) { stroke-linecap: round }
	:where(.page svg:not(svg svg):not([stroke-linejoin])) { stroke-linejoin: round }
	:where(.page svg:not(svg svg):not([font-family])) { font-family: var(--font-body) }
	:where(.page svg:not(svg svg):not([font-size])) { font-size: var(--size-label) }
	:where(.page text:not([fill])) { fill: var(--color-fg, currentColor) }
	:where(.page text:not([stroke])) { stroke: none }

	.title { font: 700 var(--size-title) var(--font-display) }
	.heading { font: 700 var(--size-heading) var(--font-display) }
	.body { font: 400 var(--size-body) var(--font-body) }
	.label { font: 400 var(--size-label) var(--font-body) }
	.mono { font-family: var(--font-mono) }
	.muted { color: var(--color-muted, currentColor); stroke: var(--color-muted, currentColor) }
	:is(text, tspan).muted, .muted :is(text, tspan) { fill: var(--color-muted, currentColor); stroke: none }
	.accent { color: var(--color-accent, currentColor); stroke: var(--color-accent, currentColor) }
	:is(text, tspan).accent, .accent :is(text, tspan) { fill: var(--color-accent, currentColor); stroke: none }
}`;

/** One `.fill-<name>` class for each --fill-<name> token the style's sheets declare. */
function fillClasses(root: ShadowRoot): string {
	const names = new Set<string>();
	const collect = (rules: CSSRuleList) => {
		for (const rule of rules) {
			for (const property of (rule as CSSStyleRule).style ?? []) {
				if (property.startsWith("--fill-")) names.add(property.slice("--fill-".length));
			}
			const nested = (rule as CSSGroupingRule).cssRules;
			if (nested) collect(nested);
		}
	};
	for (const sheet of root.adoptedStyleSheets) collect(sheet.cssRules);
	return [...names]
		.map((name) => {
			const value = `var(--fill-${CSS.escape(name)})`;
			return `.fill-${CSS.escape(name)} { fill: ${value}; background-color: ${value} }`;
		})
		.join("\n");
}

const paged = new WeakSet<ShadowRoot>();

/**
 * Appends a full-canvas page to the scene, with an optional heading, adopts the class sheet and
 * returns the empty content element to draw into.
 */
export function page(scene: SceneLike, heading?: string): HTMLDivElement {
	const root = scene.root;
	if (!paged.has(root)) {
		paged.add(root);
		const sheet = new CSSStyleSheet();
		sheet.replaceSync(`${PAGE_CSS}\n@layer esker {\n${fillClasses(root)}\n}`);
		root.adoptedStyleSheets = [...root.adoptedStyleSheets, sheet];
	}
	const frame = document.createElement("div");
	frame.className = "page";
	if (heading !== undefined) {
		const h1 = document.createElement("h1");
		h1.className = "heading";
		h1.textContent = heading;
		frame.append(h1);
	}
	const content = document.createElement("div");
	content.className = "content";
	frame.append(content);
	root.append(frame);
	return content;
}
