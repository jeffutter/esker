// Declarations for the effect kit that scenes import from "/__kit.js".
// Map the specifier to this file with tsconfig `paths`: { "/__kit.js": ["./kit.d.ts"] }.
export interface EffectOptions {
	/** Start time in milliseconds from scene start. */
	at?: number;
	/** Length in milliseconds. */
	duration?: number;
	/** CSS easing, default "linear". */
	easing?: string;
}

export interface SceneLike {
	root: ShadowRoot;
	random(): number;
	animate(
		el: Element,
		keyframes: Keyframe[],
		o?: { at?: number; duration?: number; easing?: string },
	): Animation;
	onSeek(fn: (t: number) => void | Promise<void>): void;
}

/** Opacity 0 to 1. Hidden before `at`. */
export function fade(scene: SceneLike, el: Element, o?: EffectOptions): void;
/** Slides up 24px while fading in. */
export function rise(scene: SceneLike, el: Element, o?: EffectOptions): void;
/** Scales 0.6 to 1.08 to 1 while fading in. */
export function pop(scene: SceneLike, el: Element, o?: EffectOptions): void;
/** Damped pendulum about the top centre, ending at rest. `angle` is degrees, default 12. */
export function swing(scene: SceneLike, el: Element, o?: EffectOptions & { angle?: number }): void;
/** Draws the outline of an SVG shape or of every shape in a group. Fill is untouched. */
export function draw(scene: SceneLike, el: Element, o?: EffectOptions): void;
/** Draws the outline over the first 60% of the duration, then fades the fill in. */
export function build(scene: SceneLike, el: Element, o?: EffectOptions): void;
/** Highlighter sweep behind text. `color` is any CSS color, default yellow. */
export function mark(scene: SceneLike, el: Element, o?: EffectOptions & { color?: string }): void;
/** Fades to `to` (default 0.3) and stays there. */
export function dim(scene: SceneLike, el: Element, o?: EffectOptions & { to?: number }): void;
/** Counts the text from `from` (default 0) to `to`, written from the seek time alone. */
export function count(
	scene: SceneLike,
	el: Element,
	o: EffectOptions & { from?: number; to: number; decimals?: number; prefix?: string; suffix?: string },
): void;
