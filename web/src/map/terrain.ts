// Mapterhorn terrarium tiles decoded to elevations, for Slope and Sun shade (ADR 0020, 0159).
// Uses only fetch, createImageBitmap and OffscreenCanvas, so it runs in a worker too.

import { TERRAIN } from "./basemaps.ts";
import { ancestor, onceOk, terrariumToElev, upsample } from "./slope.ts";

/** How many zoom levels a tile may borrow from a coarser terrain tile. */
const MAX_TERRAIN_UP = 6;

export const terrainTemplate = onceOk(async () => {
  const r = await fetch(TERRAIN);
  if (!r.ok) throw new Error(`terrain tilejson ${r.status}`);
  return ((await r.json()) as { tiles: string[] }).tiles[0]!;
});

/** Ground meters per pixel at the middle of tile row `y`. */
export function metersPerPx(z: number, y: number, size: number) {
  const lat = Math.atan(Math.sinh(Math.PI * (1 - (2 * (y + 0.5)) / 2 ** z)));
  return (40075016.686 * Math.cos(lat)) / (size * 2 ** z);
}

/** Elevations of tile (z, x, y), north row first; `null` outside coverage, an error when the fetch failed. */
export async function fetchElev(z: number, x: number, y: number, signal?: AbortSignal): Promise<{ elev: Float32Array; size: number } | null> {
  const template = await terrainTemplate();
  // Where Mapterhorn has no fine DEM (Hungary stops at z12), enlarge the nearest ancestor.
  let res!: Response, a = ancestor(z, x, y, 0);
  for (let k = 0; k <= Math.min(z, MAX_TERRAIN_UP); k++) {
    a = ancestor(z, x, y, k);
    res = await fetch(template.replace("{z}", `${a.z}`).replace("{x}", `${a.x}`).replace("{y}", `${a.y}`), { signal });
    if (res.status !== 404) break;
  }
  if (res.status === 404) return null;
  if (!res.ok) throw new Error(`terrain tile ${res.status}`);
  const bmp = await createImageBitmap(await res.blob());
  const size = bmp.width, ctx = new OffscreenCanvas(size, size).getContext("2d")!;
  ctx.drawImage(bmp, 0, 0);
  return { elev: upsample(terrariumToElev(ctx.getImageData(0, 0, size, size).data), size, a.ox, a.oy, a.span), size };
}
