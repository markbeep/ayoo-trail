// Terrain slope overlay (ADR 0020): computed in the browser from Mapterhorn's terrarium
// tiles. Pure, so node --test can run it; the controller wires it to a MapLibre protocol.

export const SLOPE_MIN_DEG = 10;
export const SLOPE_MAX_DEG = 60;
export const SLOPE_DEFAULT_DEG = 35;

/** Terrarium RGBA to meters: R·256 + G + B/256 − 32768. */
export function terrariumToElev(rgba: Uint8ClampedArray): Float32Array {
  const out = new Float32Array(rgba.length / 4);
  for (let i = 0; i < out.length; i++) out[i] = rgba[i * 4]! * 256 + rgba[i * 4 + 1]! + rgba[i * 4 + 2]! / 256 - 32768;
  return out;
}

export type Rgba = [number, number, number, number];
// Clear below 15 % of the max, green → yellow at 60 % → red at the max. Starting points to tune.
const GREEN: Rgba = [76, 175, 80, 90], YELLOW: Rgba = [242, 201, 76, 140], RED: Rgba = [215, 48, 31, 190];
export const mix = (a: Rgba, b: Rgba, t: number) => a.map((v, i) => Math.round(v + (b[i]! - v) * t)) as Rgba;

export function slopeColor(deg: number, maxDeg: number): Rgba {
  const t = Math.min(1, deg / maxDeg);
  if (t < 0.15) return [0, 0, 0, 0];
  return t < 0.6 ? mix(GREEN, YELLOW, (t - 0.15) / 0.45) : mix(YELLOW, RED, (t - 0.6) / 0.4);
}

/** `slopeColor` at t = k/255 of the max, k = 0..255, as RGBA rows: no allocation per pixel. */
export function slopeLut(maxDeg: number): Uint8ClampedArray {
  const lut = new Uint8ClampedArray(256 * 4);
  for (let k = 0; k < 256; k++) lut.set(slopeColor((k / 255) * maxDeg, maxDeg), k * 4);
  return lut;
}

/** `load` once; a rejection isn't kept, so the next call retries. */
export function onceOk<T>(load: () => Promise<T>): () => Promise<T> {
  let p: Promise<T> | null = null;
  return () => (p ??= load().catch((e: unknown) => { p = null; throw e; }));
}

/** Slope colors for a square `size`² elevation tile; central differences, one-sided at the edges. */
export function slopeRgba(elev: Float32Array, size: number, mPerPx: number, maxDeg: number): Uint8ClampedArray<ArrayBuffer> {
  const out = new Uint8ClampedArray(size * size * 4);
  const lut = slopeLut(maxDeg), k = (255 * 180) / Math.PI / maxDeg;
  const z = (x: number, y: number) => elev[y * size + x]!;
  for (let y = 0; y < size; y++) {
    const y0 = Math.max(0, y - 1), y1 = Math.min(size - 1, y + 1);
    for (let x = 0; x < size; x++) {
      const x0 = Math.max(0, x - 1), x1 = Math.min(size - 1, x + 1);
      const dx = x1 > x0 ? (z(x1, y) - z(x0, y)) / ((x1 - x0) * mPerPx) : 0;
      const dy = y1 > y0 ? (z(x, y1) - z(x, y0)) / ((y1 - y0) * mPerPx) : 0;
      const j = Math.min(255, Math.round(Math.atan(Math.hypot(dx, dy)) * k)) * 4, o = (y * size + x) * 4;
      out[o] = lut[j]!; out[o + 1] = lut[j + 1]!; out[o + 2] = lut[j + 2]!; out[o + 3] = lut[j + 3]!;
    }
  }
  return out;
}

/** Tile (z, x, y)'s ancestor `k` levels up, and where the tile sits in it: offset and size as
 * fractions of the ancestor. Mapterhorn stops at a coarser zoom where it has no fine DEM. */
export function ancestor(z: number, x: number, y: number, k: number) {
  const n = 2 ** k;
  return { z: z - k, x: Math.floor(x / n), y: Math.floor(y / n), ox: (x % n) / n, oy: (y % n) / n, span: 1 / n };
}

/** The `span`-sized square at (ox, oy) of a `size`² elevation grid, enlarged back to `size`²
 * bilinearly. On elevations, since interpolating terrarium colours corrupts them. */
export function upsample(elev: Float32Array, size: number, ox: number, oy: number, span: number): Float32Array {
  if (span === 1) return elev;
  const out = new Float32Array(size * size), last = size - 1;
  for (let j = 0; j < size; j++) {
    const py = Math.min(last, oy * size + j * span), y0 = Math.floor(py), y1 = Math.min(last, y0 + 1), fy = py - y0;
    for (let i = 0; i < size; i++) {
      const px = Math.min(last, ox * size + i * span), x0 = Math.floor(px), x1 = Math.min(last, x0 + 1), fx = px - x0;
      const top = elev[y0 * size + x0]! * (1 - fx) + elev[y0 * size + x1]! * fx;
      const bot = elev[y1 * size + x0]! * (1 - fx) + elev[y1 * size + x1]! * fx;
      out[j * size + i] = top * (1 - fy) + bot * fy;
    }
  }
  return out;
}
