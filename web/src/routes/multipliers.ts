// Scrub and typed-number helpers for ScrubField. Pure, so `node --test` can run it.

export interface ScrubOpts { scale: "log" | "linear"; step: number; min: number; max: number; fast?: boolean }
/** The value after dragging `dxPx` pixels: ×1.01 per px on a log scale, `step` per px linear; Shift ×10. */
export function scrub(v: number, dxPx: number, o: ScrubOpts): number {
  const k = dxPx * (o.fast ? 10 : 1);
  const next = o.scale === "log" ? v * 1.01 ** k : v + k * o.step;
  return Math.min(o.max, Math.max(o.min, next));
}

/** A typed number with its unit or sign glyph ("500 m", "−1.00"); null when there are no digits. */
export function parseNumber(s: string): number | null {
  const v = s.replace(/−/g, "-").replace(/[^\d.eE+-]/g, "");
  const n = /\d/.test(v) ? Number(v) : NaN;
  return Number.isFinite(n) ? n : null;
}
