// Declarations for the scene contract: what a scene's `scene.ts` exports and receives.
// Save as scene.d.ts next to kit.d.ts (`esker schema scene`, `esker schema kit`).

/** Options for `scene.animate`. Times are milliseconds from scene start. */
export interface AnimateOptions {
	/** Start time from scene start: milliseconds, or a string such as "two-hashes", "two-hashes+0.3s", "1.5s", "500ms". With a `[beats]` table in video.toml also "beat:3" or "bar:2+0.1s": counted from 1 from the scene's first beat or bar downbeat on the song's grid. */
	at?: number | string;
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
	/** Narration `<mark>` names to scene-local milliseconds (empty when the project has none). */
	readonly cues: Readonly<Record<string, number>>;
	/** Resolve a time ("two-hashes+0.3s", "1.5s", "beat:3", 500) to milliseconds; use it when you need the number; kit options and animate take the string itself. */
	at(spec: number | string): number;
	/** A Web Animation, created paused and persisted. The runtime seeks it. Calls on one property apply in start order. */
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
