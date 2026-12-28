// Sun shade tiles (ADR 0159), off the main thread: one tile at a time, decoded terrain kept for date changes.

import { dayScale, daySteps, shadeRgba, sunWindow, tilePixel, type Sun } from "./shade.ts";
import { fetchElev, metersPerPx } from "./terrain.ts";

type Tile = { id: number; kind: "tile"; z: number; x: number; y: number; day: string };
type Point = { id: number; kind: "point"; lat: number; lon: number; z: number; day: string };
type In = Tile | Point | { id: number; kind: "cancel" };
type Job = Tile & { cancelled?: boolean };
type Result = { first: Uint8Array; last: Uint8Array; suns: Sun[] };
type Elev = { elev: Float32Array; size: number } | null;

/** Get through a Map kept in use order, so the first key is the least recently used. */
function lru<V>(m: Map<string, V>, max: number, key: string, make: () => V): V {
  const v = m.has(key) ? m.get(key)! : make();
  m.delete(key);
  m.set(key, v);
  if (m.size > max) m.delete(m.keys().next().value!);
  return v;
}

const tiles = new Map<string, Promise<Elev>>();
/** Per `z/x/y/day`, for the popup's point query too. */
const results = new Map<string, Result>();

const elevAt = (z: number, x: number, y: number) => {
  const n = 2 ** z, k = `${z}/${(x + n) % n}/${y}`;
  if (y < 0 || y >= n) return Promise.resolve(null); // past the poles; x wraps round
  const p = lru(tiles, 36, k, () => fetchElev(z, (x + n) % n, y));
  p.catch(() => tiles.delete(k)); // a network error is retried next time, unlike "no data"
  return p;
};

/** The tile's first and last sun per pixel, from the cache or computed; null without terrain or once cancelled. */
async function sunAt(job: Job): Promise<Result | null> {
  const { z, x, y, day } = job, key = `${z}/${x}/${y}/${day}`;
  let r = results.get(key);
  if (!r) {
    const centre = await elevAt(z, x, y);
    if (!centre) return null;
    const size = centre.size;
    const around = await Promise.all([-1, 0, 1].flatMap((dy) => [-1, 0, 1].map((dx) => elevAt(z, x + dx, y + dy))));
    if (job.cancelled) return null;
    const w = 3 * size, mosaic = new Float32Array(w * w); // a missing neighbour stays 0
    around.forEach((t, i) => {
      if (t?.size !== size) return;
      const ox = (i % 3) * size, oy = Math.floor(i / 3) * size;
      for (let row = 0; row < size; row++) mosaic.set(t.elev.subarray(row * size, (row + 1) * size), (oy + row) * w + ox);
    });
    const n = 2 ** z, lat = (Math.atan(Math.sinh(Math.PI * (1 - (2 * (y + 0.5)) / n))) * 180) / Math.PI, lon = ((x + 0.5) / n) * 360 - 180;
    const suns = daySteps(day, lat, lon);
    r = { ...sunWindow(mosaic, w, metersPerPx(z, y, size), suns, size, size, size), suns };
  }
  return lru(results, 16, key, () => r!);
}

async function render(job: Job): Promise<ArrayBuffer | null> {
  const r = await sunAt(job);
  if (!r) return null;
  const size = Math.sqrt(r.first.length), { t0, t1 } = dayScale(job.day), canvas = new OffscreenCanvas(size, size);
  canvas.getContext("2d")!.putImageData(new ImageData(shadeRgba(r.last, r.suns, t0, t1), size, size), 0, 0);
  return (await canvas.convertToBlob({ type: "image/png" })).arrayBuffer();
}

/** First and last sun (epoch ms) at a point, read from its pixel of the zoom-`z` tile, the one drawn. */
async function point({ id, lat, lon, z, day }: Point) {
  const { x, y } = tilePixel(lat, lon, z, 1);
  const r = await sunAt({ id, kind: "tile", z, x, y, day });
  if (!r) return undefined;
  const { i } = tilePixel(lat, lon, z, Math.sqrt(r.first.length));
  return r.first[i] ? { first: r.suns[r.first[i]! - 1]!.t, last: r.suns[r.last[i]! - 1]!.t } : null;
}

const queue: Job[] = [];
let running: Job | null = null;

async function pump() {
  while (!running && queue.length) {
    const job = (running = queue.shift()!);
    const png = await render(job).catch(() => null);
    self.postMessage({ id: job.id, png: job.cancelled ? null : png }, { transfer: png ? [png] : [] });
    running = null;
  }
}

self.onmessage = (e: MessageEvent<In>) => {
  const m = e.data;
  if (m.kind === "tile") {
    // MapLibre's setTiles does not abort the old date's requests, so a new date drops them here.
    for (const j of queue.filter((j) => j.day !== m.day)) self.postMessage({ id: j.id, png: null });
    queue.splice(0, queue.length, ...queue.filter((j) => j.day === m.day), m);
    if (running && running.day !== m.day) running.cancelled = true;
    void pump();
    return;
  }
  // A click skips the tile queue: its tile is usually cached, and a miss costs one tile's work.
  if (m.kind === "point") { void point(m).catch(() => undefined).then((sun) => self.postMessage({ id: m.id, sun })); return; }
  const i = queue.findIndex((j) => j.id === m.id);
  if (i >= 0) queue.splice(i, 1);
  else if (running?.id === m.id) running.cancelled = true;
};
