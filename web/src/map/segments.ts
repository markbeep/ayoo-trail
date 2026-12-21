// "Color by" for the selected route (ADR 0018): one color per geometry vertex (the step leaving
// it), shared by the map line and the elevation chart. Pure, so node --test can run it.

import { cumulative } from "../routes/geo.ts";
import type { Route } from "../routes/types.ts";

export type ColorBy = "off" | "cost" | "elevation" | "gradient" | "surface" | "tlm";
export const COLOR_BY: readonly [ColorBy, string][] = [
  ["off", "Off"], ["cost", "Preference"], ["elevation", "Elevation"], ["gradient", "Gradient"], ["surface", "Surface"], ["tlm", "Mapped ways"],
];

/** Upper cost/m bound of each cost color but the last; 0.63 is a flat official forest trail (ADR 0068). */
export const COST_STOPS = [0.8, 1.1, 1.6, 2.4];
/** Index into the cost ramp for a cost per meter. */
export const costBucket = (c: number) => { const i = COST_STOPS.findIndex((s) => c <= s); return i < 0 ? COST_STOPS.length : i; };

/** Upper |grade| bound (%) of each gradient color but the last. Starting points to tune. */
export const GRADE_STOPS = [3, 8, 15, 25];
/** `Surface` byte → name, as in `src/graph.rs`. */
export const SURFACES = ["Asphalt", "Paved", "Compacted", "Gravel", "Dirt", "Grass", "Rock", "Unknown", "Unpaved"] as const;
/** Index into `SURFACES` and the surface palette; bytes from a newer server read as Unknown. */
export const surfaceIndex = (s: number) => (s < SURFACES.length ? s : 7);

export interface SegmentPalette {
  /** Five colors, green (low/flat/preferred) to red. */
  ramp: string[];
  /** One color per `Surface` byte. */
  surface: string[];
  tlm: { on: string; off: string };
}

/** |grade| in % at each vertex, over its step widened by `windowM` both ways (DEM noise). */
export function grades(coords: readonly (readonly number[])[], windowM = 25): number[] {
  const d = cumulative(coords), n = coords.length;
  return coords.map((_, i) => {
    const [s, e] = i + 1 < n ? [i, i + 1] : [Math.max(0, i - 1), i];
    const lo = d[s]! - windowM, hi = d[e]! + windowM;
    let a = s, b = e;
    while (a > 0 && d[a]! > lo) a--;
    while (b < n - 1 && d[b]! < hi) b++;
    const dd = d[b]! - d[a]!;
    return dd > 0 ? (Math.abs(coords[b]![2]! - coords[a]![2]!) / dd) * 100 : 0;
  });
}

const gradeBucket = (g: number) => { const i = GRADE_STOPS.findIndex((s) => g <= s); return i < 0 ? GRADE_STOPS.length : i; };

/** One color per vertex, or null when nothing should be colored (off, or the data is missing). */
export function segmentColors(r: Route, by: ColorBy, p: SegmentPalette): string[] | null {
  const c = r.geometry.coordinates;
  const ramp = (i: number) => p.ramp[Math.min(i, p.ramp.length - 1)]!;
  switch (by) {
    case "off": return null;
    case "cost": return r.cost_per_m?.length ? r.cost_per_m.map((x) => ramp(costBucket(x))) : null;
    case "tlm": return r.in_tlm?.length ? r.in_tlm.map((on) => (on ? p.tlm.on : p.tlm.off)) : null;
    case "surface": return r.surface?.length ? r.surface.map((s) => p.surface[surfaceIndex(s)]!) : null;
    case "gradient": return c.length ? grades(c).map((g) => ramp(gradeBucket(g))) : null;
    case "elevation": {
      if (!c.length) return null;
      const zs = c.map((x) => x[2]), lo = Math.min(...zs), hi = Math.max(...zs);
      return zs.map((z) => ramp(hi > lo ? Math.min(4, Math.floor((5 * (z - lo)) / (hi - lo))) : 0));
    }
  }
}

/** What the coloring says at vertex `i`, for hover readouts; null where the chart or card says it already. */
export function segmentLabel(r: Route, by: ColorBy, i: number): string | null {
  switch (by) {
    case "gradient": { const g = grades(r.geometry.coordinates)[i]; return g === undefined ? null : `${Math.round(g)} % grade`; }
    case "surface": { const s = r.surface?.[i]; return s === undefined ? null : SURFACES[surfaceIndex(s)]!; }
    case "tlm": { const t = r.in_tlm?.[i]; return t === undefined ? null : t ? "mapped way" : "other OSM way"; }
    default: return null;
  }
}

/** SVG gradient stops for per-vertex colors over cumulative distances `d`: hard stops at each change. */
export function gradientStops(d: readonly number[], colors: readonly string[]): { offset: number; color: string }[] {
  const total = d[d.length - 1] || 1;
  const out = [{ offset: 0, color: colors[0]! }];
  for (let i = 1; i < colors.length - 1; i++) {
    if (colors[i] === colors[i - 1]) continue;
    const offset = d[i]! / total;
    out.push({ offset, color: colors[i - 1]! }, { offset, color: colors[i]! });
  }
  out.push({ offset: 1, color: colors[Math.max(0, colors.length - 2)]! });
  return out;
}
