// A picture that is a pure function of time: the last frame whose start time is <= t.
export function frameIndex(times: number[], t: number): number {
  let lo = 0;
  let hi = times.length - 1;
  while (lo < hi) {
    const mid = (lo + hi + 1) >> 1;
    if (times[mid] <= t) lo = mid;
    else hi = mid - 1;
  }
  return lo;
}

export const pad = (n: number): string => String(n).padStart(4, "0");

export async function show(img: HTMLImageElement, src: string): Promise<void> {
  if (img.getAttribute("src") === src) return;
  img.src = src;
  await img.decode();
}
