// Dims the map outside the countries with routing data (`/api/coverage`).

type Ring = number[][];
/** The covered countries merged into one shape; its holes are uncovered enclaves. */
export interface Coverage {
  type: "Feature";
  properties: Record<string, never>;
  geometry: { type: "MultiPolygon"; coordinates: Ring[][] };
}

const WORLD: Ring = [[-180, -85], [180, -85], [180, 85], [-180, 85], [-180, -85]];

/** The world with the covered area's outer rings cut out, plus each uncovered enclave inside it. */
export function maskOf(c: Coverage) {
  const polys = c.geometry.coordinates;
  return {
    type: "Feature" as const,
    properties: {},
    geometry: {
      type: "MultiPolygon" as const,
      coordinates: [[WORLD, ...polys.map((p) => p[0]!)], ...polys.flatMap((p) => p.slice(1).map((r) => [r]))],
    },
  };
}
