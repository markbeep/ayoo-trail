// Dims the map outside the countries with routing data (`/api/coverage`).

type Ring = number[][];
export interface Coverage {
  type: "FeatureCollection";
  features: { type: "Feature"; properties: { code: string }; geometry: { type: "MultiPolygon"; coordinates: Ring[][] } }[];
}

const WORLD: Ring = [[-180, -85], [180, -85], [180, 85], [-180, 85], [-180, -85]];

/** The world with each covered country's outer rings as holes.
 * shortcut: an uncovered enclave inside a covered country (Campione d'Italia in CH) stays undimmed;
 * add the countries' inner rings as extra mask polygons if that matters. */
export function maskOf(c: Coverage) {
  const holes = c.features.flatMap((f) => f.geometry.coordinates.map((poly) => poly[0]!));
  return {
    type: "Feature" as const,
    properties: {},
    geometry: { type: "Polygon" as const, coordinates: [WORLD, ...holes] },
  };
}
