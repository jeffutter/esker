// Declarations for the effect kit that scenes import from "/__kit.js".
// Map the specifier to this file with tsconfig `paths`: { "/__kit.js": ["./kit.d.ts"] }.
// It imports scene.d.ts, so keep the two files in one directory.
//
// Several animations on one element (effects and scene.animate calls made in mount) combine per
// CSS property as a timeline, in any call order. Before the earliest start the earliest one's
// first keyframe shows. From then on the one with the latest start wins, and a finished one holds
// its end state until the next starts. With equal starts the later call wins; composite "add"
// still adds. Each begins from its own first keyframe, so fadeOut after dim jumps back to
// opacity 1 before it fades.
import type { SceneContext } from "./scene";

export interface EffectOptions {
	/** Start time: milliseconds from scene start, or a cue name such as "intro" or "intro+0.3s". */
	at?: number | string;
	/** Length in milliseconds. */
	duration?: number;
	/** CSS easing, default "linear". */
	easing?: string;
}

/** The `scene` argument of a scene (declared in scene.d.ts, next to this file). */
export type SceneLike = SceneContext;

/** Opacity 0 to 1. Hidden before `at`. */
export function fade(scene: SceneLike, el: Element, o?: EffectOptions): void;
/** Slides up 24px while fading in. Like pop and swing, adds to the element's own transform instead of replacing it. */
export function rise(scene: SceneLike, el: Element, o?: EffectOptions): void;
/**
 * Scales 0.6 to 1.08 to 1 about the centre while fading in. Keeps the element's own transform and
 * does not set its style. The element is measured when this is called, so give it its content first.
 */
export function pop(scene: SceneLike, el: Element, o?: EffectOptions): void;
/**
 * Damped pendulum about the top centre, ending at rest. `angle` is degrees, default 12. Like pop,
 * keeps the element's own transform and style, and measures the element when called.
 */
export function swing(scene: SceneLike, el: Element, o?: EffectOptions & { angle?: number }): void;
/**
 * Draws the outline of an SVG shape or of every shape in a group. Nothing in `el` shows before `at`:
 * no outline, fill, text, image or marker. Outlines draw over the whole duration, markers appear at
 * `at`, and fills, text, images, `<use>` and `<foreignObject>` fade in over the last 20%, each ending
 * at its own fill-opacity or opacity. So an element in a group cannot be shown earlier by its own
 * fade(); put content that must be visible before `at` outside the group. A connect() arrow (given
 * directly or inside `el`) is revealed as one: its shaft draws from start to tip over the first 80%
 * of the duration, then its head and label fade in.
 */
export function draw(scene: SceneLike, el: Element, o?: EffectOptions): void;
/**
 * Like draw(), but outlines draw over the first 60% of the duration and then fills, text and images
 * fade in over the rest. Nothing in `el` shows before `at`. A connect() arrow is revealed as draw()
 * does it.
 */
export function build(scene: SceneLike, el: Element, o?: EffectOptions): void;
/** Highlighter sweep behind text. `color` is any CSS color, default yellow. */
export function mark(scene: SceneLike, el: Element, o?: EffectOptions & { color?: string }): void;
/** Fades from 1 to 0 and stays hidden. The element is visible before `at`. */
export function fadeOut(scene: SceneLike, el: Element, o?: EffectOptions): void;
/** Fades to `to` (default 0.3) and stays there. */
export function dim(scene: SceneLike, el: Element, o?: EffectOptions & { to?: number }): void;
/** Counts the text from `from` (default 0) to `to`, written from the seek time alone. */
export function count(
	scene: SceneLike,
	el: Element,
	o: EffectOptions & { from?: number; to: number; decimals?: number; prefix?: string; suffix?: string },
): void;

/** Params of `shape()`: `x`/`y` place the group, `into` is the SVG element to insert in, the rest fill the definition's slots. */
export interface ShapeParams {
	x?: number;
	y?: number;
	/** The SVG element to insert into. Default: the first <svg> in the scene. */
	into?: Element;
	[param: string]: string | number | Element | undefined;
}
/**
 * Inserts a built-in shape as real SVG elements in a new <g> and returns it, ready for
 * draw/build/pop. Presets: "labelled-box" (w, h, fill, label), "arrow" (len, angle),
 * "node" (r, fill, label), "cells" (w, h, c1..c8 fills; 8 adjoining w by h boxes), "cog" (scale, fill),
 * "lock-key" (fill), "card" (w, h, fill, label) and "cable" (half, step: a line with one step).
 * All use style tokens only (var(--fill-*), var(--color-fg), var(--stroke)) and are unfilled unless
 * you pass a fill. Optional: draw your own SVG when a preset does not show the thing. Call it from mount.
 * A project can add its own shapes, or replace a preset of the same name, as
 * `shapes/<name>.svg`: a first line `<!-- params: a=1 b= -->` of `name=default` entries, then an
 * SVG fragment with `{{name}}` slots; every slot must be in the header. Editing the file
 * changes every scene that uses it.
 */
export function shape(scene: SceneLike, name: string, params?: ShapeParams): SVGGElement;

/** Options of `connect()`. */
export interface ConnectOptions {
	/** Side of `toEl` the tip lands on: "top", "right", "bottom", "left" or "auto" (default: the side facing `fromEl`). */
	side?: "top" | "right" | "bottom" | "left" | "auto";
	/** Text drawn above the middle of the arrow. */
	label?: string;
	/** Any CSS colour or token, default var(--color-fg). */
	stroke?: string;
	/** Shaft and head outline width in SVG units, default 3. */
	strokeWidth?: number;
	/** Head length in SVG units, default 10 + 2 * strokeWidth. */
	headSize?: number;
}
/**
 * Draws an arrow from `fromEl` to `toEl` (SVG elements in the same <svg>) whose visible tip lies
 * on the border of `toEl`, independent of stroke width. The head is a closed path drawn by
 * connect (no <marker>, so no refX), which is why to prefer it over a hand-placed line with a
 * marker. Borders are geometric bounding boxes (getBBox, stroke excluded), measured at mount from
 * the elements' resting geometry: their own attributes and CSS with no animation or effect
 * applied, so connect may be called before or after effects on the same elements. The arrow does
 * not follow an element that is animated later. draw() or build() on the returned <g> draws the
 * shaft first and then shows the head and label. Returns the new <g>; its head path has
 * data-tip="x,y". Throws on an unknown side, a non-SVG element or elements in different SVGs.
 * Call it from mount.
 */
export function connect(scene: SceneLike, fromEl: Element, toEl: Element, o?: ConnectOptions): SVGGElement;

/**
 * The starting point of a scene: a titled full-canvas page in the project's style. Appends
 *
 *   <div class="page">
 *     <h1 class="heading">heading</h1>      only when `heading` is given
 *     <div class="content"></div>           returned
 *   </div>
 *
 * to scene.root. Draw into the returned element with your own HTML, SVG and CSS:
 *
 *   const content = page(scene, "How it heats");
 *   content.innerHTML = `<svg viewBox="0 0 1152 460">
 *     <rect class="fill-pink" x="40" y="40" width="240" height="120"/>
 *     <text class="label" x="40" y="220">element</text>
 *   </svg>`;
 *
 * Setting scene.root.innerHTML after page() would remove the page. Call it from mount.
 *
 * The page covers the canvas with --color-bg, keeps --margin-safe from every edge and sets body
 * text in --color-fg. `.content` is a centred column that takes the rest of the height, and an
 * <svg> directly in it with no width or height fills it. In an <svg>, shapes are unfilled with a
 * --color-fg outline of --stroke, and text is --color-fg at the label size.
 *
 * Classes, for HTML and for SVG elements (a class on a <g> applies to what is in it):
 *   .title, .heading    display font at --size-title, --size-heading
 *   .body, .label       body font at --size-body, --size-label
 *   .mono               --font-mono
 *   .muted, .accent     --color-muted, --color-accent: text and svg outlines
 *   .fill-<name>        one for each --fill-<name> token of the style: svg fill, HTML background
 *
 * Your own CSS overrides all of it: any rule in the scene's <style> and any style="" wins, and
 * an SVG attribute such as fill="..." wins over the defaults (a class on the element beats it).
 * With no heading, a title card is your own <h1 class="title"> in the content.
 */
export function page(scene: SceneLike, heading?: string): HTMLDivElement;
