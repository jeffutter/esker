// Declarations for the scene contract: what a scene's `scene.ts` exports and receives.
// Save as scene.d.ts next to kit.d.ts (`explainer schema scene`, `explainer schema kit`).

/** Options for `scene.animate`. Times are milliseconds from scene start. */
export interface AnimateOptions {
	/** Start time in milliseconds from scene start. */
	at?: number;
	/** Length in milliseconds. */
	duration?: number;
	/** CSS easing, default "linear". */
	easing?: string;
}

/** The `scene` argument that `mount` and `seek` receive. */
export interface SceneContext {
	/** The open shadow root the scene mounts into. */
	root: ShadowRoot;
	/** Seeded generator: the same sequence on every run. */
	random(): number;
	/** A Web Animation, created paused and persisted. The runtime seeks it. */
	animate(el: Element, keyframes: Keyframe[], o?: AnimateOptions): Animation;
	/** `fn(t)` runs on every seek before the scene's own `seek`; a returned promise is awaited. */
	onSeek(fn: (t: number) => void | Promise<void>): void;
}

/** What `export default` of a scene must look like. */
export interface SceneModule {
	/** Build the DOM and every animation. Runs once, after fonts and images are ready. */
	mount?(root: ShadowRoot, scene: SceneContext): void | Promise<void>;
	/** For anything that is not CSS or Web Animations. Must depend only on `t` (milliseconds). */
	seek?(t: number, scene: SceneContext): void | Promise<void>;
}
