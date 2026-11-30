import { cumulative } from "../routes/geo.ts";

/** `step` color expression over line progress, one stop per change of colour (null if there is no line to colour). */
export function stepGradient(coords: [number, number, number][], colorAt: (i: number) => string): unknown[] | null {
  if (coords.length < 2) return null;
  const d = cumulative(coords), total = d[d.length - 1]!;
  if (!(total > 0)) return null;
  const out: unknown[] = ["step", ["line-progress"], colorAt(0)];
  let prev = out[2], last = 0;
  for (let i = 1; i < coords.length - 1; i++) {
    const col = colorAt(i), p = d[i]! / total;
    if (col !== prev && p > last) { out.push(p, col); prev = col; last = p; }
  }
  // MapLibre doesn't apply a stop-less line-gradient (it stays on the previous one), so a
  // one-colour line gets a same-colour stop at the end.
  if (out.length === 3) out.push(1, out[2]);
  return out;
}
