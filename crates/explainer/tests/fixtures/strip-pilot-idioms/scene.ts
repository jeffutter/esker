import { pick, pt, PALETTE } from "./helpers.ts";
import type { Box, Point } from "./helpers.ts";
import { type SceneLike, rise } from "/__kit.js";

enum Phase {
	Intro,
	Body = 5,
}

class Counter {
	private readonly step: number = 1;
	public value?: number;
	static label: string = "count";
	constructor(private start: number) {}
	next(): number {
		return (this.value = (this.value ?? this.start) + this.step);
	}
}

const FRAMES = { a: 0, b: 1 } satisfies Record<string, number>;
const ITEMS: { id: string; box: Box }[] = [{ id: "one", box: { origin: pt(1) } }];

function area(b: Box, extra?: Point): number {
	const s = b.size!;
	return s.x * s.y + (extra?.x ?? 0);
}

export default {
	mount(root: ShadowRoot, scene: SceneLike): void {
		const el = document.createElement("div") as HTMLElement;
		root.appendChild(el);
		const found = pick<{ id: string; box: Box }>(ITEMS, "one")!;
		const n = new Counter(Phase.Body).next();
		el.textContent = `${PALETTE[0]} ${area({ origin: found.box.origin, size: pt(2, 3) })} ${n} ${FRAMES.b}`;
		rise(scene, el, { at: 0, duration: 500 });
	},
};
