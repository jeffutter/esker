export type Point = { x: number; y: number };

export interface Box {
	origin: Point;
	size?: Point;
}

export const PALETTE = ["#111", "#c33"] as const;

export function pt(x: number, y: number = 0): Point {
	return { x, y };
}

export function pick<T extends { id: string }>(items: T[], id: string): T | undefined {
	return items.find((item) => item.id === id);
}
