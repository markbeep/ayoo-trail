import type { Weights } from "./types.ts";

// Signed −100…+100 strength scale for preferences (ADR 0012); the API keeps exponent weights (ADR 0087).
export const MAX_N = 100;
export type Row = "official" | "surface" | "forest" | "urban" | "traffic" | "view" | "uphill" | "downhill" | "technical";

const LN_MAX = Math.log(1 + MAX_N);
const sign = (x: number) => (x > 0 ? 1 : x < 0 ? -1 : 0);

/** Slider position −1…1 to n: fine steps near 0, big ones near the ends. */
export const posToN = (p: number) => sign(p) * (Math.exp(Math.abs(p) * LN_MAX) - 1);
export const nToPos = (n: number) => (sign(n) * Math.log(1 + Math.abs(n))) / LN_MAX;

/** Display rounding: one decimal under 10, whole above, 0 under 0.05. */
export function tidyN(n: number): number {
  const a = Math.abs(n);
  if (a < 0.05) return 0;
  return sign(n) * (a < 10 ? Math.round(a * 10) / 10 : Math.round(a));
}

// Key factors from src/cost.rs.
const PLAIN = { surface: 2.0, official: 0.7, forest: 0.9, urban: 2.0, traffic: 2.0, view: 0.7 } as const;
// Shape rows: [avoid key, seek key, shape weight, strength weight].
const SHAPE = {
  uphill: { avoid: 1.8, seek: 0.9, shape: "uphill", str: "slope" },
  downhill: { avoid: 2.5, seek: 0.9, shape: "downhill", str: "slope_down" },
  technical: { avoid: 1.4, seek: 1.4, shape: "technical", str: "tech" },
} as const;
type ShapeRow = keyof typeof SHAPE;
const isShape = (r: Row): r is ShapeRow => r in SHAPE;

const asN = (m: number) => Math.max(m, 1 / m) - 1;

export function nOf(w: Weights, row: Row): number {
  if (!isShape(row)) return sign(w[row]) * asN(PLAIN[row] ** Math.abs(w[row]));
  const r = SHAPE[row];
  const s = w[r.shape];
  const k = row === "downhill" ? (w.slope_down ?? w.slope) : row === "uphill" ? w.slope : w.tech;
  if (s === 0 || k === 0) return 0;
  const blend = 1 + ((s < 0 ? r.avoid : r.seek) - 1) * Math.min(1, Math.abs(s));
  return sign(s) * asN(blend ** k);
}

export function withN(w: Weights, row: Row, n: number): Weights {
  const mag = Math.log(1 + Math.abs(n));
  if (!isShape(row)) return { ...w, [row]: (sign(n) * mag) / Math.abs(Math.log(PLAIN[row])) };
  const r = SHAPE[row];
  const strength = mag / Math.abs(Math.log(n < 0 ? r.avoid : r.seek));
  // Uphill and downhill used to share `slope`: keep downhill put when uphill changes.
  const out = row === "uphill" ? { ...w, slope_down: w.slope_down ?? w.slope } : { ...w };
  return { ...out, [r.shape]: sign(n), [r.str]: strength };
}

// Penalty factors as n: avoid/repeat factor f ≥ 1 is −(f−1), prefer factor f ≤ 1 is 1/f − 1.
export const repeatOf = (n: number) => (n <= 0 ? 1 - n : Math.max(0.01, 1 / (1 + n)));
export const avoidOf = (n: number) => 1 + Math.abs(n);
export const preferOf = (n: number) => Math.max(0.001, 1 / (1 + Math.abs(n)));
export const penaltyN = {
  repeat: (f: number) => (f >= 1 ? 1 - f : 1 / f - 1),
  avoid: (f: number) => 1 - f,
  prefer: (f: number) => 1 / f - 1,
};
