// Sun shade overlay's maths (ADR 0159): sun position and the day's steps. Pure, so
// node --test can run it.

import { mix, type Rgba } from "./slope.ts";

/** `t` epoch ms; radians, `az` clockwise from north, `el` above the horizon. */
export interface Sun { t: number; az: number; el: number }

export const STEP_MIN = 10;

const RAD = Math.PI / 180, DAY_MS = 86_400_000, OBLIQUITY = 23.4397 * RAD;

/** Low-precision solar formulas (the SunCalc set); degrees in, radians out. */
export function sunPosition(t: number, lat: number, lon: number): { az: number; el: number } {
  const d = t / DAY_MS - 10957.5; // days since J2000 (2000-01-01 12:00 UTC)
  const M = (357.5291 + 0.98560028 * d) * RAD;
  const C = (1.9148 * Math.sin(M) + 0.02 * Math.sin(2 * M) + 0.0003 * Math.sin(3 * M)) * RAD;
  const L = M + C + (102.9372 + 180) * RAD;
  const dec = Math.asin(Math.sin(L) * Math.sin(OBLIQUITY)), ra = Math.atan2(Math.sin(L) * Math.cos(OBLIQUITY), Math.cos(L));
  const H = (280.16 + 360.9856235 * d + lon) * RAD - ra, phi = lat * RAD;
  const el = Math.asin(Math.sin(phi) * Math.sin(dec) + Math.cos(phi) * Math.cos(dec) * Math.cos(H));
  const az = Math.PI + Math.atan2(Math.sin(H), Math.cos(H) * Math.sin(phi) - Math.tan(dec) * Math.cos(phi));
  return { az, el };
}

/** The `STEP_MIN` marks of the UTC day `day` with the sun above the horizon, in time order. */
export function daySteps(day: string, lat: number, lon: number): Sun[] {
  // shortcut: the UTC day holds the whole daylight only near Europe's longitudes, use the local day when a country far from them is added
  const start = Date.parse(day + "T00:00:00Z"), out: Sun[] = [];
  for (let t = start; t < start + DAY_MS; t += STEP_MIN * 60_000) {
    const { az, el } = sunPosition(t, lat, lon);
    if (el > 0) out.push({ t, az, el });
  }
  return out;
}

/** `YYYY-MM-DD` and a real date. */
export const validDay = (s: string) => /^\d{4}-\d{2}-\d{2}$/.test(s) && !isNaN(Date.parse(s)) && new Date(s).toISOString().startsWith(s);

/** The zoom-`z` tile holding a point and the index of its pixel on that `size`² tile, row 0 north. */
export function tilePixel(lat: number, lon: number, z: number, size: number) {
  const n = 2 ** z * size, gx = Math.floor(((lon + 180) / 360) * n);
  const gy = Math.floor(((1 - Math.asinh(Math.tan(lat * RAD)) / Math.PI) / 2) * n), x = Math.floor(gx / size), y = Math.floor(gy / size);
  return { z, x, y, i: (gy - y * size) * size + gx - x * size };
}

const ZONE = "Europe/Zurich";
const DATE = new Intl.DateTimeFormat("en-CA", { timeZone: ZONE, year: "numeric", month: "2-digit", day: "2-digit" });
const CLOCK = new Intl.DateTimeFormat("en-GB", { timeZone: ZONE, hour: "2-digit", minute: "2-digit", hourCycle: "h23" });

/** Today's date in Zurich, `YYYY-MM-DD`. */
export const todayCET = () => DATE.format(Date.now());

/** `HH:MM` in Zurich. */
export const clock = (t: number) => CLOCK.format(t);

const BIAS = 1; // m, against DEM noise

/** First and last sunlit step per pixel (1-based into `suns`, 0 = never lit) of the `out`² square
 * at (`ox`, `oy`) of a `size`² elevation grid, north row first. One sweep per sun along its light lines. */
export function sunWindow(elev: Float32Array, size: number, mPerPx: number, suns: readonly Sun[], ox: number, oy: number, out: number): { first: Uint8Array; last: Uint8Array } {
  const first = new Uint8Array(out * out), last = new Uint8Array(out * out);
  const top = new Float64Array(3 * size); // running max of w per light line
  const cols = new Float32Array(size * size); // transposed copy, so x-major walks read rows too
  for (let y = 0; y < size; y++) for (let x = 0; x < size; x++) cols[x * size + y] = elev[y * size + x]!;
  for (let k = 0; k < suns.length; k++) {
    const { az, el } = suns[k]!;
    const dx = -Math.sin(az), dy = Math.cos(az), xMajor = Math.abs(dx) >= Math.abs(dy);
    const major = xMajor ? dx : dy, slope = (xMajor ? dy : dx) / Math.abs(major);
    const rise = mPerPx * Math.sqrt(1 + slope * slope) * Math.tan(el);
    const o0 = xMajor ? ox : oy, end = major > 0 ? o0 + out : size - o0; // past the output square nothing is left to light
    top.fill(-Infinity);
    for (let i = 0; i < end; i++) {
      const m = major > 0 ? i : size - 1 - i, off = i * slope, fl = Math.floor(off), fr = off - fl, lift = i * rise;
      const g = xMajor ? cols : elev, row = m * size;
      // line c sits at minor c − size + off: a pixel lies between lines c and c − 1, and an unseen line (−∞, NaN) lights it
      for (let n = 0; n < size; n++) {
        const c = n + size - fl, a = top[c]!, max = fr ? a + (top[c - 1]! - a) * fr : a;
        if (g[row + n]! + lift + BIAS < max) continue;
        const u = (xMajor ? m : n) - ox, v = (xMajor ? n : m) - oy;
        if (u < 0 || v < 0 || u >= out || v >= out) continue;
        const o = v * out + u;
        last[o] = k + 1;
        if (first[o] === 0) first[o] = k + 1;
      }
      // then each line in the grid takes the terrain at its exact position
      for (let j = 0; j < size; j++) {
        const z0 = g[row + j]!, z = j + 1 < size ? z0 + (g[row + j + 1]! - z0) * fr : z0, c = j + size - fl;
        if (z + lift > top[c]!) top[c] = z + lift;
      }
    }
  }
  return { first, last };
}

/** First and last step of `day` at 47°N 8.5°E, the colour ramp's ends; 0, 0 without one. */
export function dayScale(day: string): { t0: number; t1: number } {
  const s = daySteps(day, 47, 8.5);
  return { t0: s[0]?.t ?? 0, t1: s.at(-1)?.t ?? 0 };
}

// Last sun early (dark, cool) → late (light, warm), monotonic in lightness; starting points to tune.
const RAMP: Rgba[] = [[38, 47, 107, 190], [92, 96, 158, 165], [168, 130, 168, 140], [224, 169, 138, 115], [246, 217, 168, 90]];
export const NO_SUN: Rgba = [124, 133, 145, 170];

/** Ramp colour at `f`, 0 = sun lost at `t0`, 1 = at `t1`. */
export function shadeColor(f: number): Rgba {
  const x = Math.min(1, Math.max(0, f)) * (RAMP.length - 1), i = Math.min(RAMP.length - 2, Math.floor(x));
  return mix(RAMP[i]!, RAMP[i + 1]!, x - i);
}

/** Colours for `sunWindow`'s `last`: clear when lit to the last two steps or without a scale. */
export function shadeRgba(last: Uint8Array, suns: readonly Sun[], t0: number, t1: number): Uint8ClampedArray<ArrayBuffer> {
  const out = new Uint8ClampedArray(last.length * 4);
  if (!suns.length || t1 <= t0) return out;
  const lut = new Uint8ClampedArray(256 * 4); // per value of `last`
  lut.set(NO_SUN);
  for (let k = 1; k < suns.length - 1; k++) lut.set(shadeColor((suns[k - 1]!.t - t0) / (t1 - t0)), k * 4);
  for (let i = 0, o = 0; i < last.length; i++, o += 4) {
    const j = last[i]! * 4;
    out[o] = lut[j]!; out[o + 1] = lut[j + 1]!; out[o + 2] = lut[j + 2]!; out[o + 3] = lut[j + 3]!;
  }
  return out;
}
