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
 * Animates every arrow() or connect() arrow at or inside `el` as one arrow: the shaft is revealed from start
 * to tip over the first 80% of the duration, then the head and the label fade in over the rest.
 * Returns the arrows.
 */
function revealArrows(scene: SceneLike, el: Element, at: number, duration: number, easing: string): Element[] {
	const arrows = [...el.querySelectorAll("[data-arrow]")];
	if (el.matches("[data-arrow]")) arrows.push(el);
	const shaftMs = duration * 0.8;
	for (const arrow of arrows) {
		// arrowMarkup() writes the shaft first.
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
 * An arrow() or connect() arrow draws its shaft first and shows its head and label when the shaft is there.
 */
export function draw(scene: SceneLike, el: Element, o: EffectOptions = {}): void {
	const t = opts(scene, o, 800);
	reveal(scene, el, t, t.duration, t.duration * 0.8);
}

/**
 * Draws the outline over the first 60% of the duration, then fades the fills, text and images in
 * over the rest. Nothing shows before `at`. An arrow() or connect() arrow is revealed as draw() does it.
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

// box() and arrow() return markup, so that they fit inside an innerHTML string. Their paint is
// presentation attributes with token fallbacks: it works without page() or a style, and any class
// or CSS rule overrides it. It sits on the outer <g> where possible, so that a class there reaches
// the parts.
const FG = "var(--color-fg, currentColor)";
const LABEL_FONT = `font-family="var(--font-body, sans-serif)" font-size="var(--size-label, 24px)"`;

function attributes(o: Record<string, string | undefined>): string {
	return Object.entries(o)
		.map(([name, value]) => (value === undefined ? "" : ` ${name}="${xmlEscape(value)}"`))
		.join("");
}

function finite(helper: string, values: unknown[]) {
	if (!values.every((v) => Number.isFinite(v))) {
		throw new Error(`${helper}: coordinates and sizes must be numbers, got ${values.map(String).join(", ")}`);
	}
}

/**
 * A rounded box with its top left corner at x,y and `label` centred in it, as SVG markup: a <g>
 * holding a <rect> and a <text>. "\n" in the label starts a new line. `fill` names a --fill-* token.
 */
export function box(
	x: number,
	y: number,
	w: number,
	h: number,
	label?: string,
	o: { fill?: string; class?: string; id?: string } = {},
): string {
	finite("box", [x, y, w, h]);
	const cx = x + w / 2;
	let text = "";
	if (label !== undefined) {
		const lines = String(label).split("\n");
		// Offsets are in em, because the font size is only known once the page is styled.
		const body =
			lines.length === 1
				? xmlEscape(lines[0])
				: lines.map((line, i) => `<tspan x="${cx}" dy="${i ? 1.2 : -0.6 * (lines.length - 1)}em">${xmlEscape(line)}</tspan>`).join("");
		text = `<text x="${cx}" y="${y + h / 2}" text-anchor="middle" dominant-baseline="central" fill="${FG}" stroke="none">${body}</text>`;
	}
	const group = attributes({ id: o.id, class: o.class, fill: o.fill === undefined ? "none" : `var(--fill-${o.fill}, none)` });
	const rect = `<rect x="${x}" y="${y}" width="${w}" height="${h}" rx="12"/>`;
	return `<g${group} stroke="${FG}" stroke-width="var(--stroke, 3px)" stroke-linejoin="round" ${LABEL_FONT}>${rect}${text}</g>`;
}

export interface ArrowOptions {
	label?: string;
	class?: string;
	id?: string;
	stroke?: string;
	strokeWidth?: number;
	headSize?: number;
}

/**
 * An arrow's label: beside the middle of the shaft along its normal, on the upper side, or on the
 * right of a vertical shaft. The text grows away from its anchor point on that side, so the shaft
 * does not run through it.
 */
function arrowLabel(label: string, mid: { x: number; y: number }, d: { x: number; y: number }, gap: number): string {
	let n = { x: d.y, y: -d.x };
	if (n.y > 1e-6 || (Math.abs(n.y) <= 1e-6 && n.x < 0)) n = { x: -n.x, y: -n.y };
	const anchor = n.x > 0.05 ? "start" : n.x < -0.05 ? "end" : "middle";
	// Beside a steep shaft the text is centred on the middle; otherwise it sits on its baseline.
	const baseline = Math.abs(n.y) < 0.25 ? ` dominant-baseline="central"` : "";
	const at = `x="${mid.x + n.x * gap}" y="${mid.y + n.y * gap}" text-anchor="${anchor}"${baseline}`;
	return `<text ${at} fill="${FG}" stroke="none" ${LABEL_FONT}>${xmlEscape(label)}</text>`;
}

/** The one arrow geometry, behind arrow() and connect(). Children: shaft, head, then the label. */
function arrowMarkup(start: { x: number; y: number }, end: { x: number; y: number }, o: ArrowOptions): string {
	const sw = o.strokeWidth ?? 3;
	const size = o.headSize ?? 10 + 2 * sw;
	const len = Math.hypot(end.x - start.x, end.y - start.y) || 1;
	const d = { x: (end.x - start.x) / len, y: (end.y - start.y) / len };
	// The head's round-joined outline extends sw/2 past its geometric tip, so pull the tip back.
	const tip = { x: end.x - (d.x * sw) / 2, y: end.y - (d.y * sw) / 2 };
	const base = { x: tip.x - d.x * size, y: tip.y - d.y * size };
	const hw = size * 0.45;
	const shaft = `<line x1="${start.x}" y1="${start.y}" x2="${base.x}" y2="${base.y}" stroke="currentColor" stroke-width="${sw}"/>`;
	const points = `M${tip.x} ${tip.y}L${base.x - d.y * hw} ${base.y + d.x * hw}L${base.x + d.y * hw} ${base.y - d.x * hw}Z`;
	const paint = `fill="currentColor" stroke="currentColor" stroke-width="${sw}" stroke-linejoin="round"`;
	const head = `<path d="${points}" ${paint} data-tip="${end.x},${end.y}"/>`;
	const mid = { x: (start.x + base.x) / 2, y: (start.y + base.y) / 2 };
	const label = o.label === undefined ? "" : arrowLabel(o.label, mid, d, sw + 6);
	const group = attributes({ id: o.id, class: o.class, color: o.stroke ?? FG });
	return `<g data-arrow=""${group}>${shaft}${head}${label}</g>`;
}

/**
 * An arrow from the point `from` to the point `to`, as SVG markup. The visible tip lies on `to`
 * whatever the stroke width. draw() and build() reveal it shaft first.
 */
export function arrow(from: [number, number], to: [number, number], o: ArrowOptions = {}): string {
	finite("arrow", [from?.[0], from?.[1], to?.[0], to?.[1]]);
	return arrowMarkup({ x: from[0], y: from[1] }, { x: to[0], y: to[1] }, o);
}

/**
 * Marks that keep moving along `path` (any SVG shape with an outline, or an arrow() or connect()
 * group, followed along its shaft), evenly spaced, for things that flow. They go in a new <g> right
 * after `path`, with its transform attribute. On an open path they fade in at the start and out at
 * the end.
 */
export function flow(
	scene: SceneLike,
	path: Element | null,
	o: { at?: number | string; speed?: number; spacing?: number; mark?: "dot" | "arrow"; class?: string } = {},
): SVGGElement {
	// The shaft is an arrow group's first child. The marks still go after the group, because draw()
	// reads its children by position.
	const route = path?.matches("[data-arrow]") ? path.firstElementChild : path;
	if (!path || !(route instanceof SVGGeometryElement) || !route.ownerSVGElement) {
		throw new Error("flow: path must be an arrow or an SVG path, line, polyline or other shape inside an <svg>");
	}
	const at = o.at === undefined ? 0 : scene.at(o.at);
	const speed = o.speed ?? 80;
	const spacing = o.spacing ?? 40;
	const mark = o.mark ?? "dot";
	if (!(spacing > 0) || !Number.isFinite(speed)) throw new Error("flow: spacing must be above 0 and speed a number");
	if (mark !== "dot" && mark !== "arrow") throw new Error(`flow: unknown mark "${mark}"; valid marks: dot, arrow`);
	// Real user units, also when draw() has set pathLength=1 for its dashes.
	const total = route.getTotalLength();
	const first = route.getPointAtLength(0);
	const last = route.getPointAtLength(total);
	const closed = Math.hypot(last.x - first.x, last.y - first.y) <= 1;
	// A whole number of marks, so the spacing stays even where they wrap round.
	const count = total > 0 ? Math.max(1, Math.round(total / spacing)) : 0;
	const fadeLength = Math.min(24, total / 4);

	const NS = "http://www.w3.org/2000/svg";
	const g = document.createElementNS(NS, "g");
	g.setAttribute("data-overlap-ok", "");
	if (o.class !== undefined) g.setAttribute("class", o.class);
	g.setAttribute("color", "var(--color-accent, currentColor)");
	g.setAttribute("fill", "currentColor");
	g.setAttribute("stroke", "none");
	const transform = path.getAttribute("transform");
	if (transform !== null) g.setAttribute("transform", transform);
	const marks = Array.from({ length: count }, () => {
		const el = document.createElementNS(NS, mark === "dot" ? "circle" : "path");
		el.setAttribute(mark === "dot" ? "r" : "d", mark === "dot" ? "6" : "M8 0L-6 -7L-6 7Z");
		g.appendChild(el);
		return el;
	});
	path.after(g);

	const write = (t: number) => {
		g.setAttribute("visibility", t < at ? "hidden" : "visible");
		const moved = (speed * Math.max(0, t - at)) / 1000;
		marks.forEach((el, i) => {
			const s = ((((i * total) / count + moved) % total) + total) % total;
			const p = route.getPointAtLength(s);
			let angle = 0;
			if (mark === "arrow") {
				const a = route.getPointAtLength(Math.max(0, s - 0.5));
				const b = route.getPointAtLength(Math.min(total, s + 0.5));
				angle = (Math.atan2(b.y - a.y, b.x - a.x) * 180) / Math.PI + (speed < 0 ? 180 : 0);
			}
			el.setAttribute("transform", `translate(${p.x} ${p.y}) rotate(${angle})`);
			el.setAttribute("opacity", String(closed ? 1 : Math.min(1, s / fadeLength, (total - s) / fadeLength)));
		});
	};
	write(0);
	scene.onSeek(write);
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
 * lies on the border of `toEl`, whatever the stroke width. It is the arrow() between those two
 * points. `side` is the side of `toEl` the tip lands
 * on (default "auto": the side facing `fromEl`). Borders are the geometric bounding boxes (getBBox,
 * stroke excluded), measured at mount from the elements' resting geometry. Returns the new <g>,
 * marked data-arrow for draw() and build(); its head path carries data-tip="x,y", the visible tip in the SVG's user space.
 */
export function connect(
	scene: SceneLike,
	fromEl: Element,
	toEl: Element,
	o: ArrowOptions & { side?: string } = {},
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
	// Parsed in the <svg>'s namespace.
	svg.insertAdjacentHTML("beforeend", arrowMarkup(start, end, o));
	return svg.lastElementChild as SVGGElement;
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
