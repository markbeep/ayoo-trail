// Map layer registry (D40–D42).
//
// Base maps are exclusive: exactly one is visible. Overlays stack on any base
// map and are toggled independently; each overlay is one map layer
// `overlay-<id>` that the controller shows or hides.

export interface RasterSource {
  tiles: string[];
  tileSize: number;
  minzoom?: number;
  maxzoom: number;
  attribution: string;
}

export interface BaseMapDef {
  id: string;
  label: string;
  /** Raster bases are swisstopo; `outdoor` is our own vector style (no raster). */
  raster?: RasterSource;
}

export interface OverlayDef {
  id: string;
  label: string;
  defaultOn: boolean;
}

const WMTS = "https://wmts.geo.admin.ch/1.0.0";
const SWISSTOPO = '<a href="https://www.swisstopo.admin.ch/" target="_blank" rel="noopener">© swisstopo</a>';

/** OpenFreeMap planet tiles, OpenMapTiles schema, z0–14 (D40). */
export const OPENMAPTILES = "https://tiles.openfreemap.org/planet";
export const GLYPHS = "https://tiles.openfreemap.org/fonts/{fontstack}/{range}.pbf";
export const OPENMAPTILES_ATTRIBUTION =
  '<a href="https://openfreemap.org" target="_blank" rel="noopener">OpenFreeMap</a> <a href="https://www.openmaptiles.org/" target="_blank" rel="noopener">© OpenMapTiles</a>';
/** Mapterhorn terrain (terrarium, 512 px), Europe at high resolution. */
export const TERRAIN = "https://tiles.mapterhorn.com/tilejson.json";

export const BASE_MAPS: readonly BaseMapDef[] = [
  { id: "outdoor", label: "Outdoor" },
  {
    id: "topo",
    label: "Swiss topo",
    raster: {
      tiles: [`${WMTS}/ch.swisstopo.pixelkarte-farbe/default/current/3857/{z}/{x}/{y}.jpeg`],
      tileSize: 256,
      maxzoom: 18,
      attribution: SWISSTOPO,
    },
  },
  {
    id: "satellite",
    label: "Satellite",
    raster: {
      tiles: [`${WMTS}/ch.swisstopo.swissimage/default/current/3857/{z}/{x}/{y}.jpeg`],
      tileSize: 256,
      maxzoom: 20,
      attribution: SWISSTOPO,
    },
  },
];

export const OVERLAYS: readonly OverlayDef[] = [
  { id: "relief", label: "Relief shading", defaultOn: true },
  { id: "slope", label: "Slope", defaultOn: false },
  { id: "trails", label: "Marked trails", defaultOn: false },
  { id: "forest", label: "Forest", defaultOn: false },
  { id: "view", label: "360° view", defaultOn: false },
  { id: "town", label: "Towns", defaultOn: false },
  { id: "roads", label: "Loud roads", defaultOn: false },
  { id: "schweizmobil", label: "SchweizMobil hiking", defaultOn: false },
  { id: "webcams", label: "Webcams", defaultOn: false },
  { id: "travel", label: "Travel time", defaultOn: false },
];

/** SchweizMobil hiking routes (D103): ASTRA's Wanderland layer on geo.admin.ch, CH only. */
export const SCHWEIZMOBIL_SOURCE: RasterSource = {
  tiles: [`${WMTS}/ch.astra.wanderland/default/current/3857/{z}/{x}/{y}.png`],
  tileSize: 256,
  maxzoom: 18,
  attribution: '<a href="https://schweizmobil.ch" target="_blank" rel="noopener">© SchweizMobil</a> ' + SWISSTOPO,
};

/** Our own 360° view tiles (D100), rendered by trail-calc-server from view.bin, zoom ≥ 9. MapLibre needs an absolute URL. */
export const VIEW_SOURCE: RasterSource = {
  tiles: [`${globalThis.location?.origin ?? ""}/api/tiles/view/{z}/{x}/{y}`],
  tileSize: 256,
  minzoom: 9,
  maxzoom: 14,
  attribution: SWISSTOPO + ' <a href="https://spacedata.copernicus.eu/" target="_blank" rel="noopener">Copernicus DEM © DLR, Airbus, ESA</a>',
};

const OSM = '<a href="https://www.openstreetmap.org/copyright" target="_blank" rel="noopener">© OpenStreetMap</a>';
/** Town and loud-road heat (ADR 0019), rendered by trail-calc-server from town.bin / roads.bin, zoom ≥ 9. */
const heatSource = (layer: string): RasterSource => ({
  tiles: [`${globalThis.location?.origin ?? ""}/api/tiles/${layer}/{z}/{x}/{y}`],
  tileSize: 256,
  minzoom: 9,
  maxzoom: 14,
  attribution: OSM,
});
export const TOWN_SOURCE = heatSource("town");
export const ROADS_SOURCE = heatSource("roads");

/** swisstopo Wanderwege, Switzerland only; Waymarked Trails covers the rest under it. */
export const TRAILS_SOURCE: RasterSource = {
  tiles: [`${WMTS}/ch.swisstopo.swisstlm3d-wanderwege/default/current/3857/{z}/{x}/{y}.png`],
  tileSize: 256,
  maxzoom: 18,
  attribution: SWISSTOPO,
};

/** Waymarked Trails hiking routes, worldwide raster tiles drawn under the swisstopo Wanderwege (ADR 0022). */
export const WAYMARKED_SOURCE: RasterSource = {
  tiles: ["https://tile.waymarkedtrails.org/hiking/{z}/{x}/{y}.png"],
  tileSize: 256,
  maxzoom: 18,
  attribution: '<a href="https://waymarkedtrails.org" target="_blank" rel="noopener">© waymarkedtrails.org</a>, ' + OSM,
};

/** Planned overlays, listed so the panel already has its future shape. Not selectable. */
export const LATER_OVERLAYS = [
  { id: "popular", label: "Popular trails" },
] as const;

export type BaseMapId = (typeof BASE_MAPS)[number]["id"];
export const DEFAULT_BASE_MAP: BaseMapId = "outdoor";
export const DEFAULT_OVERLAYS: readonly string[] = OVERLAYS.filter((o) => o.defaultOn).map((o) => o.id);

/** Overlays whose state differs between `prev` and `next`, with their new state. */
export function overlayChanges(next: readonly string[], prev: readonly string[]): [string, boolean][] {
  return [...new Set([...next, ...prev])].filter((id) => next.includes(id) !== prev.includes(id)).map((id) => [id, next.includes(id)]);
}
