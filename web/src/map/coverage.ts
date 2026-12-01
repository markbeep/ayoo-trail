// Where ayoo has data (`/api/coverage`): the map is dimmed outside the routing area, and travel
// times are offered only inside the transit area.

import type { LatLon } from "../routes/types";

type Ring = number[][];
/** One merged area; its holes are uncovered enclaves. */
export interface Area {
  type: "Feature";
  properties: { kind: "routing" | "transit" };
  geometry: { type: "MultiPolygon"; coordinates: Ring[][] };
}
export interface Coverage { type: "FeatureCollection"; features: Area[] }

const WORLD: Ring = [[-180, -85], [180, -85], [180, 85], [-180, 85], [-180, -85]];

/** The world with the area's outer rings cut out, plus each uncovered enclave inside it. */
export function maskOf(a: Area) {
  const polys = a.geometry.coordinates;
  return {
    type: "Feature" as const,
    properties: {},
    geometry: {
      type: "MultiPolygon" as const,
      coordinates: [[WORLD, ...polys.map((p) => p[0]!)], ...polys.flatMap((p) => p.slice(1).map((r) => [r]))],
    },
  };
}

/** Even-odd ray cast: inside an odd number of rings means inside (holes subtract). */
const inRing = (p: LatLon, ring: Ring) => {
  let odd = false;
  for (let i = 0, j = ring.length - 1; i < ring.length; j = i++) {
    const [xi, yi] = ring[i]!, [xj, yj] = ring[j]!;
    if ((yi! > p.lat) !== (yj! > p.lat) && p.lon < ((xj! - xi!) * (p.lat - yi!)) / (yj! - yi!) + xi!) odd = !odd;
  }
  return odd;
};

export function inside(p: LatLon, a: Area | null): boolean {
  return !!a?.geometry.coordinates.some((poly) => poly.filter((r) => inRing(p, r)).length % 2 === 1);
}
