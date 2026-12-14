// Declarations for the effect kit that scenes import from "/__kit.js".
// Map the specifier to this file with tsconfig `paths`: { "/__kit.js": ["./kit.d.ts"] }.
// It imports scene.d.ts, so keep the two files in one directory.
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
