// Imperative MapLibre wrapper. Solid components call into this; it owns the
// map instance, base-map switching, overlays and route drawing.

import * as maplibregl from "maplibre-gl";
import type { StyleSpecification, GeoJSONSource, LngLatLike, FilterSpecification, ExpressionSpecification, LayerSpecification } from "maplibre-gl";
// MapLibre 6 resolves its worker relative to its own module, which breaks once
// Vite bundles it; point it at the worker file explicitly.
import workerUrl from "maplibre-gl/dist/maplibre-gl-worker.mjs?url";
import {
  BASE_MAPS, GLYPHS, OPENMAPTILES, OPENMAPTILES_ATTRIBUTION, OVERLAYS, ROADS_SOURCE, SCHWEIZMOBIL_SOURCE, TERRAIN, TOWN_SOURCE, TRAILS_SOURCE, VIEW_SOURCE, WAYMARKED_SOURCE, type BaseMapId,
} from "./basemaps";
import { OMT, outdoorFills, outdoorLabels, outdoorLines, type MapPalette } from "./outdoorStyle";
import { stepGradient } from "./gradient";
import { segmentColors, type ColorBy } from "./segments";
import { onceOk, slopeRgba, SLOPE_DEFAULT_DEG, terrariumToElev } from "./slope";
import type { LatLon, Route } from "../routes/types";
import { bounds, legAt, nearestIndex } from "../routes/geo";
import { circle, edgePoint, radiusTo, type Zone } from "../routes/zones";
import type { Checkpoint } from "../routes/types";
import type { ReachImage, TravelOrigin } from "../routes/travel";
import { maskOf, type Coverage } from "./coverage";
import { fetchSchweizMobilLogos, fetchWebcams, identifySchweizMobil, loadLogo, schweizMobilPopup, webcamPopup, WEBCAM_MIN_ZOOM, WINDY_CREDIT, type WebcamProps } from "./info";

export interface RouteColors {
  selected: string;
  candidate: string;
  casing: string;
  start: string;
}

export interface MapColors extends RouteColors {
  /** The user's-location dot. */
  here: string;
  palette: MapPalette;
  /** Hillshade shadow and the forest overlay tint. */
  shade: string;
  forest: string;
  /** Cost-per-meter ramp, cheapest first, for COST_STOPS (D54). */
  cost: string[];
  /** Selected loop stretches on / off swisstopo's map (ADR 0009). */
  tlm: { on: string; off: string };
  /** One color per `Surface` byte (ADR 0018). */
  surface: string[];
  /** Wash over countries without routing data, and the line along their edge. */
  unavailable: string;
  unavailableEdge: string;
}

/** One term at one stretch relative to its best (1 = ideal): upper bound of each color but the last. */
export const TERM_STOPS = [1.05, 1.2, 1.5, 2.2];
export const termBucket = (ratio: number) => { const i = TERM_STOPS.findIndex((s) => ratio <= s); return i < 0 ? TERM_STOPS.length : i; };

maplibregl.setWorkerUrl(workerUrl);

// Slope tiles (ADR 0020): `slope://{z}/{x}/{y}?max=<deg>` from the Mapterhorn terrarium tile.
const terrainTiles = onceOk(async () => {
  const r = await fetch(TERRAIN);
  if (!r.ok) throw new Error(`terrain tilejson ${r.status}`);
  return ((await r.json()) as { tiles: string[] }).tiles[0]!;
});
const slopeTiles = (max: number) => [`slope://{z}/{x}/{y}?max=${max}`];
const blankPng = () => fetch(BLANK).then((r) => r.arrayBuffer());
maplibregl.addProtocol("slope", async (params, abort) => {
  try {
    const [, z, x, y, max] = /^slope:\/\/(\d+)\/(\d+)\/(\d+)\?max=(\d+)/.exec(params.url)!.map(Number) as number[];
    const url = (await terrainTiles()).replace("{z}", `${z}`).replace("{x}", `${x}`).replace("{y}", `${y}`);
    const res = await fetch(url, { signal: abort.signal });
    if (!res.ok) return { data: await blankPng() }; // outside coverage
    const bmp = await createImageBitmap(await res.blob());
    const size = bmp.width, canvas = new OffscreenCanvas(size, size), ctx = canvas.getContext("2d")!;
    ctx.drawImage(bmp, 0, 0);
    const lat = Math.atan(Math.sinh(Math.PI * (1 - (2 * (y! + 0.5)) / 2 ** z!)));
    const mPerPx = (40075016.686 * Math.cos(lat)) / (size * 2 ** z!);
    const rgba = slopeRgba(terrariumToElev(ctx.getImageData(0, 0, size, size).data), size, mPerPx, max!);
    ctx.putImageData(new ImageData(rgba, size, size), 0, 0);
    return { data: await (await canvas.convertToBlob({ type: "image/png" })).arrayBuffer() };
  } catch (e) {
    if (abort.signal.aborted) throw e;
    return { data: await blankPng() };
  }
});

const SWITZERLAND: [[number, number], [number, number]] = [[5.9, 45.8], [10.5, 47.85]];
const ROUTES = "routes";
const START = "start";
const WAYPOINTS = "waypoints";
const HOVER = "hover";
const HERE = "here";
const ZONES = "zones";
const ZONE_HANDLES = "zone-handles";
const CHECKPOINTS = "checkpoints";
const TRAVEL = "travel";
const TRAVEL_ORIGINS = "travel-origins";
const STOPS = "stops";
const COVERAGE = "coverage";
/** Placeholder for the Travel time image until the first reach arrives (an image source needs one). */
const BLANK = (() => { const c = document.createElement("canvas"); c.width = c.height = 1; return c.toDataURL(); })();
const CH_CORNERS: [[number, number], [number, number], [number, number], [number, number]] = [[5.9, 47.85], [10.5, 47.85], [10.5, 45.8], [5.9, 45.8]];
const EMPTY = { type: "FeatureCollection" as const, features: [] };
const point = (p: LatLon | null) => ({
  type: "FeatureCollection" as const,
  features: p ? [{ type: "Feature" as const, properties: {}, geometry: { type: "Point" as const, coordinates: [p.lon, p.lat] } }] : [],
});

/** Hillshade strength per base: swisstopo topo already carries relief, imagery has real shadows. */
const RELIEF_STRENGTH: Record<string, number> = { outdoor: 0.45, topo: 0.2, satellite: 0.15 };
const OUTDOOR_PREFIX = "o-";

function buildStyle(base: BaseMapId, overlays: readonly string[], c: MapColors): StyleSpecification {
  const on = (v: boolean) => (v ? "visible" : "none") as "visible" | "none";
  const outdoor = base === "outdoor";
  const sources: StyleSpecification["sources"] = {
    [OMT]: { type: "vector", url: OPENMAPTILES, attribution: OPENMAPTILES_ATTRIBUTION },
    terrain: { type: "raster-dem", url: TERRAIN, tileSize: 512, encoding: "terrarium" },
    trails: { type: "raster", ...TRAILS_SOURCE },
    waymarked: { type: "raster", ...WAYMARKED_SOURCE },
    view: { type: "raster", ...VIEW_SOURCE },
    slope: { type: "raster", tiles: slopeTiles(SLOPE_DEFAULT_DEG), tileSize: 512, maxzoom: 14 },
    town: { type: "raster", ...TOWN_SOURCE },
    roads: { type: "raster", ...ROADS_SOURCE },
    schweizmobil: { type: "raster", ...SCHWEIZMOBIL_SOURCE },
    "schweizmobil-logos": { type: "geojson", data: { type: "FeatureCollection", features: [] } },
    webcams: { type: "geojson", data: { type: "FeatureCollection", features: [] }, attribution: WINDY_CREDIT },
    [TRAVEL]: { type: "image", url: BLANK, coordinates: CH_CORNERS },
  };
  for (const def of BASE_MAPS) if (def.raster) sources[def.id] = { type: "raster", ...def.raster };
  const withVis = (ls: LayerSpecification[], v: boolean) => ls.map((l) => ({ ...l, layout: { ...l.layout, visibility: on(v) } }) as LayerSpecification);
  const overlay = (id: string) => on(overlays.includes(id));

  // Order: outdoor fills, swisstopo rasters, relief, forest, outdoor lines, trails, labels; routes go on top at load.
  const layers: LayerSpecification[] = [
    ...withVis(outdoorFills(c.palette), outdoor),
    ...BASE_MAPS.filter((d) => d.raster).map((d) => ({
      id: `base-${d.id}`, type: "raster", source: d.id, layout: { visibility: on(d.id === base) },
    }) as LayerSpecification),
    {
      id: "overlay-relief", type: "hillshade", source: "terrain", layout: { visibility: overlay("relief") },
      paint: {
        "hillshade-exaggeration": RELIEF_STRENGTH[base] ?? 0.3,
        "hillshade-shadow-color": c.shade,
        "hillshade-highlight-color": "#ffffff",
        "hillshade-accent-color": c.shade,
      },
    },
    { id: "overlay-slope", type: "raster", source: "slope", layout: { visibility: overlay("slope") }, paint: { "raster-fade-duration": 0 } },
    {
      id: "overlay-forest", type: "fill", source: OMT, "source-layer": "landcover",
      filter: ["==", ["get", "class"], "wood"], layout: { visibility: overlay("forest") },
      paint: { "fill-color": c.forest, "fill-opacity": 0.45 },
    },
    { id: "overlay-view", type: "raster", source: "view", minzoom: 9, layout: { visibility: overlay("view") }, paint: { "raster-opacity": 0.75 } },
    { id: "overlay-town", type: "raster", source: "town", minzoom: 9, layout: { visibility: overlay("town") }, paint: { "raster-opacity": 0.75 } },
    { id: "overlay-roads", type: "raster", source: "roads", minzoom: 9, layout: { visibility: overlay("roads") }, paint: { "raster-opacity": 0.75 } },
    // Shared and partial reach, coloured by the server (ADR 0002); under lines and labels.
    { id: "overlay-travel", type: "raster", source: TRAVEL, layout: { visibility: overlay("travel") }, paint: { "raster-fade-duration": 0, "raster-resampling": "nearest" } },
    ...withVis(outdoorLines(c.palette), outdoor),
    // Waymarked Trails (DE and elsewhere) under the swisstopo Wanderwege, both toggled by "Marked trails".
    { id: "overlay-trails-waymarked", type: "raster", source: "waymarked", layout: { visibility: overlay("trails") } },
    { id: "overlay-trails", type: "raster", source: "trails", layout: { visibility: overlay("trails") } },
    { id: "overlay-schweizmobil", type: "raster", source: "schweizmobil", layout: { visibility: overlay("schweizmobil") } },
    ...withVis(outdoorLabels(c.palette), outdoor),
    {
      // Route logos on the segments, as SchweizMobil places them (images load on demand).
      id: "overlay-schweizmobil-logos", type: "symbol", source: "schweizmobil-logos",
      filter: [">=", ["zoom"], ["get", "minzoom"]],
      layout: { visibility: overlay("schweizmobil"), "icon-image": ["get", "logo"], "icon-padding": 4 },
    },
    {
      id: "overlay-webcams", type: "circle", source: "webcams", layout: { visibility: overlay("webcams") },
      paint: { "circle-radius": 6, "circle-color": c.start, "circle-stroke-color": "#ffffff", "circle-stroke-width": 2 },
    },
  ];
  // Every overlay in the registry must own exactly one layer here.
  console.assert(OVERLAYS.every((o) => layers.some((l) => l.id === `overlay-${o.id}`)), "overlay without a layer");
  return { version: 8, glyphs: GLYPHS, sources, layers };
}

/** Route logo size in CSS pixels (SchweizMobil uses 20–28). */
const LOGO_PX = 26;

export interface MapHandlers {
  onRouteClick?: (id: string) => void;
  onMapClick?: (p: LatLon, at: { x: number; y: number }) => void;
  /** The pointer over the map (mouse only), null when it leaves. */
  onPointer?: (p: LatLon | null, at: { x: number; y: number }) => void;
  /** Right-click or touch long-press: map position, screen point inside the container, and the
   * area or checkpoint under it, if any. */
  onContextMenu?: (p: LatLon, at: { x: number; y: number }, hit: { zone?: number; checkpoint?: number; origin?: number }) => void;
  /** The map started moving (closes transient UI such as the context menu). */
  onMoveStart?: () => void;
  /** Pointer over the selected route (null when it leaves). */
  onRouteHover?: (p: LatLon | null) => void;
  /** Drag edits on the selected route (D54): `i` indexes its waypoints, `leg` the leg after waypoint `leg`. */
  onWaypointMove?: (i: number, p: LatLon) => void;
  onWaypointInsert?: (leg: number, p: LatLon) => void;
  onWaypointRemove?: (i: number) => void;
  /** Avoid areas (D90): drag the center to move one, the edge handle to resize it. */
  onZoneMove?: (i: number, p: LatLon) => void;
  onZoneResize?: (i: number, radius_m: number) => void;
  /** Travel origins (ADR 0002): drag one to move it. */
  onOriginMove?: (i: number, p: LatLon) => void;
  /** A→B stops (ADR 0014): drag one to move it. */
  onStopMove?: (i: number, p: LatLon) => void;
}

export class MapController {
  readonly map: maplibregl.Map;
  private ready: Promise<void>;
  private routes: Route[] = [];
  private selected: string | null = null;
  private coloring: ColorBy = "off";
  /** The selected route's waypoints; the first and last (the start) get no handle. */
  private wps: LatLon[] = [];
  private drag: { i: number; insert: boolean; at: LatLon | null; from: maplibregl.Point } | null = null;
  private justDragged = false;
  /** Vias are shown and editable only in edit mode (ADR 0011). */
  private editOn = false;
  private zones: readonly Zone[] = [];
  private zoneDrag: { i: number; edge: boolean; at: LatLon | null; from: maplibregl.Point } | null = null;
  private origins: readonly TravelOrigin[] = [];
  private stops: LatLon[] = [];
  private start: LatLon | null = null;
  /** Dragging a travel origin or an A→B stop. */
  private pointDrag: { kind: "origin" | "stop"; i: number; at: LatLon | null; from: maplibregl.Point } | null = null;

  constructor(
    container: HTMLElement, base: BaseMapId, overlays: readonly string[], private colors: MapColors, handlers: MapHandlers = {},
  ) {
    this.map = new maplibregl.Map({
      container,
      style: buildStyle(base, overlays, colors),
      bounds: SWITZERLAND,
      maxBounds: [[4.5, 45.3], [11.9, 48.3]],
      attributionControl: false,
      dragRotate: false,
      pitchWithRotate: false,
      touchPitch: false,
    });
    this.map.touchZoomRotate.disableRotation();
    // Left unset, `compact` folds the credits into an ⓘ button on narrow maps (phones): it starts
    // open and collapses once the map is moved; desktop keeps the full line.
    this.map.addControl(new maplibregl.AttributionControl({
      customAttribution: [
        '<a href="https://www.openstreetmap.org/copyright" target="_blank" rel="noopener">© OpenStreetMap contributors</a>',
        '<a href="https://github.com/markbeep/ayoo-trail" target="_blank" rel="noopener">GitHub</a>',
      ],
    }), "bottom-right");
    this.map.addControl(new maplibregl.ScaleControl({ unit: "metric" }), "bottom-right");

    this.ready = new Promise((resolve) => this.map.on("load", () => {
      this.addRouteLayers();
      resolve();
    }));
    this.map.on("moveend", () => void this.loadWebcams());
    void this.ready.then(() => { if (this.visible("overlay-schweizmobil")) void this.loadLogos(); });
    const logos = new Set<string>();
    this.map.on("styleimagemissing", (e) => {
      if (!e.id.startsWith("https://images.schweizmobil.ch/") || logos.has(e.id)) return;
      logos.add(e.id);
      void loadLogo(e.id, LOGO_PX).then((img) => { if (!this.map.hasImage(e.id)) this.map.addImage(e.id, img, { pixelRatio: 2 }); }).catch(() => {});
    });
    this.map.on("mouseenter", "overlay-webcams", () => (this.map.getCanvas().style.cursor = "pointer"));
    this.map.on("mouseleave", "overlay-webcams", () => (this.map.getCanvas().style.cursor = ""));

    this.map.on("click", (e) => {
      if (this.justDragged) { this.justDragged = false; return; }
      const hits = this.map.queryRenderedFeatures(e.point, { layers: ["route-hit"] });
      // Edit mode: a click or tap on the selected line adds a via there (ADR 0011).
      const r = this.editOn && this.wps.length >= 2 && hits.some((f) => f.properties?.id === this.selected)
        ? this.routes.find((x) => x.id === this.selected) : undefined;
      if (r) {
        const k = nearestIndex(r.geometry.coordinates, e.lngLat.lng, e.lngLat.lat);
        return handlers.onWaypointInsert?.(legAt(r.geometry.coordinates, this.wps, k), { lat: e.lngLat.lat, lon: e.lngLat.lng });
      }
      const id = hits[0]?.properties?.id;
      if (typeof id === "string") handlers.onRouteClick?.(id);
      else handlers.onMapClick?.({ lat: e.lngLat.lat, lon: e.lngLat.lng }, e.point);
    });
    // Listening also makes MapLibre suppress the browser menu on the canvas.
    this.map.on("contextmenu", (e) => {
      const at = (layers: string[]) => {
        if (!this.map.getLayer(layers[0]!)) return undefined;
        const f = this.map.queryRenderedFeatures(e.point, { layers })[0];
        return f ? Number(f.properties?.i) : undefined;
      };
      // A checkpoint sits on top of any area it is in.
      const checkpoint = at(["checkpoints"]);
      const origin = checkpoint === undefined ? at(["overlay-travel-origins"]) : undefined;
      const zone = checkpoint === undefined && origin === undefined ? at(["zone-fill", "zone-handles"]) : undefined;
      handlers.onContextMenu?.({ lat: e.lngLat.lat, lon: e.lngLat.lng }, e.point, { zone, checkpoint, origin });
    });
    this.map.on("movestart", () => handlers.onMoveStart?.());
    this.map.on("mousemove", (e) => handlers.onPointer?.({ lat: e.lngLat.lat, lon: e.lngLat.lng }, e.point));
    this.map.getCanvas().addEventListener("mouseleave", () => handlers.onPointer?.(null, { x: 0, y: 0 }));
    let overSelected = false;
    this.map.on("mousemove", (e) => {
      if (!this.selected || !this.map.getLayer("route-hit")) return;
      const hit = this.map.queryRenderedFeatures(e.point, { layers: ["route-hit"] })
        .some((f) => f.properties?.id === this.selected);
      if (hit) handlers.onRouteHover?.({ lat: e.lngLat.lat, lon: e.lngLat.lng });
      else if (overSelected) handlers.onRouteHover?.(null);
      overSelected = hit;
    });
    this.map.on("mouseenter", "route-hit", () => (this.map.getCanvas().style.cursor = "pointer"));
    this.map.on("mouseleave", "route-hit", () => (this.map.getCanvas().style.cursor = ""));
    this.attachDrag(handlers);
  }

  /** Drag a handle to move it, drag the selected line to add a point, click a handle to remove it. */
  private attachDrag(h: MapHandlers) {
    const canvas = () => this.map.getCanvas();
    // A new gesture clears a flag no click consumed (touch may fire none after a via tap); registered
    // before the handle listeners so the click right after a drag is still ignored (ADR 0011).
    const fresh = () => { this.justDragged = false; };
    this.map.on("mousedown", fresh);
    this.map.on("touchstart", fresh);
    const begin = (e: maplibregl.MapMouseEvent | maplibregl.MapTouchEvent, i: number, insert: boolean) => {
      e.preventDefault(); // keeps the map from panning
      this.drag = { i, insert, at: null, from: e.point };
      canvas().style.cursor = "grabbing";
    };
    const handleAt = (e: maplibregl.MapMouseEvent | maplibregl.MapTouchEvent) =>
      this.map.queryRenderedFeatures(e.point, { layers: ["waypoints"] })[0];
    const onHandle = (e: maplibregl.MapMouseEvent | maplibregl.MapTouchEvent) => {
      const f = handleAt(e);
      if (f && this.editOn && this.drag === null && this.wps.length) begin(e, Number(f.properties?.i), false);
    };
    this.map.on("mousedown", "waypoints", onHandle);
    const onZone = (e: maplibregl.MapMouseEvent | maplibregl.MapTouchEvent) => {
      const f = this.map.queryRenderedFeatures(e.point, { layers: ["zone-handles"] })[0];
      if (!f || this.drag || this.zoneDrag) return;
      e.preventDefault();
      this.zoneDrag = { i: Number(f.properties?.i), edge: f.properties?.edge === true, at: null, from: e.point };
      canvas().style.cursor = "grabbing";
    };
    this.map.on("mousedown", "zone-handles", (e) => { if (e.originalEvent.button === 0) onZone(e); });
    const onPoint = (kind: "origin" | "stop", layer: string) => (e: maplibregl.MapMouseEvent | maplibregl.MapTouchEvent) => {
      const f = this.map.queryRenderedFeatures(e.point, { layers: [layer] })[0];
      if (!f || this.drag || this.zoneDrag || this.pointDrag) return;
      e.preventDefault();
      this.pointDrag = { kind, i: Number(f.properties?.i), at: null, from: e.point };
      canvas().style.cursor = "grabbing";
    };
    for (const [kind, layer] of [["origin", "overlay-travel-origins"], ["stop", "stops"]] as const) {
      const on = onPoint(kind, layer);
      this.map.on("mousedown", layer, (e) => { if (e.originalEvent.button === 0) on(e); });
      this.map.on("touchstart", layer, (e) => { if (e.points.length === 1) on(e); });
      this.map.on("mouseenter", layer, () => (canvas().style.cursor = "grab"));
      this.map.on("mouseleave", layer, () => { if (!this.pointDrag) canvas().style.cursor = ""; });
    }
    this.map.on("touchstart", "zone-handles", (e) => { if (e.points.length === 1) onZone(e); });
    this.map.on("touchstart", "waypoints", (e) => { if (e.points.length === 1) onHandle(e); });
    // Dragging the line to add a point is mouse-only, so touch panning over the route still pans; touch taps add via `click` (ADR 0011).
    this.map.on("mousedown", "route-hit", (e) => {
      const r = this.routes.find((x) => x.id === this.selected);
      const onSel = e.features?.some((f) => f.properties?.id === this.selected);
      if (!this.editOn || !r || !onSel || handleAt(e) || this.wps.length < 2 || e.originalEvent.button !== 0) return;
      const k = nearestIndex(r.geometry.coordinates, e.lngLat.lng, e.lngLat.lat);
      begin(e, legAt(r.geometry.coordinates, this.wps, k), true);
    });
    const move = (e: maplibregl.MapMouseEvent | maplibregl.MapTouchEvent) => {
      const pd = this.pointDrag;
      if (pd && (pd.at || pd.from.dist(e.point) >= 5)) {
        pd.at = { lat: e.lngLat.lat, lon: e.lngLat.lng };
        if (pd.kind === "origin") this.drawOrigins(this.origins.map((o, j) => (j !== pd.i ? o : { ...o, ...pd.at! })));
        else this.drawStops(this.stops.map((p, j) => (j !== pd.i ? p : pd.at!)));
        return;
      }
      const zd = this.zoneDrag;
      if (zd && (zd.at || zd.from.dist(e.point) >= 5)) {
        zd.at = { lat: e.lngLat.lat, lon: e.lngLat.lng };
        this.drawZones(this.zones.map((z, j) => (j !== zd.i ? z : zoneAfter(z, zd.edge, zd.at!))));
        return;
      }
      // A few pixels of jitter is still a click (removes a handle).
      if (!this.drag || (!this.drag.at && this.drag.from.dist(e.point) < 5)) return;
      this.drag.at = { lat: e.lngLat.lat, lon: e.lngLat.lng };
      const shown = [...this.wps];
      if (this.drag.insert) shown.splice(this.drag.i + 1, 0, this.drag.at);
      else shown[this.drag.i] = this.drag.at;
      this.drawHandles(shown);
    };
    this.map.on("mousemove", move);
    this.map.on("touchmove", move);
    const end = () => {
      const pd = this.pointDrag;
      if (pd) {
        this.pointDrag = null;
        canvas().style.cursor = "";
        if (pd.at) {
          this.justDragged = true;
          (pd.kind === "origin" ? h.onOriginMove : h.onStopMove)?.(pd.i, pd.at);
        }
        if (pd.kind === "origin") this.drawOrigins(this.origins);
        else this.drawStops(this.stops);
        return;
      }
      const zd = this.zoneDrag;
      if (zd) {
        this.zoneDrag = null;
        canvas().style.cursor = "";
        if (zd.at) {
          this.justDragged = true;
          const z = this.zones[zd.i];
          if (z && zd.edge) h.onZoneResize?.(zd.i, zoneAfter(z, true, zd.at).radius_m);
          else h.onZoneMove?.(zd.i, zd.at);
        }
        this.drawZones(this.zones);
        return;
      }
      const d = this.drag;
      this.drag = null;
      if (!d || !this.editOn) { canvas().style.cursor = ""; return; }
      this.justDragged = true;
      canvas().style.cursor = "";
      if (d.at && d.insert) h.onWaypointInsert?.(d.i, d.at);
      else if (d.at) h.onWaypointMove?.(d.i, d.at);
      else if (!d.insert) h.onWaypointRemove?.(d.i);
      else this.justDragged = false; // a plain click on the line selects as before
      this.drawHandles(this.wps);
    };
    this.map.on("mouseup", end);
    this.map.on("touchend", end);
    this.map.on("mouseenter", "waypoints", () => (canvas().style.cursor = "grab"));
    this.map.on("mouseenter", "zone-handles", () => (canvas().style.cursor = "grab"));
    this.map.on("mouseleave", "zone-handles", () => { if (!this.zoneDrag) canvas().style.cursor = ""; });
    this.map.on("mouseleave", "waypoints", () => { if (!this.drag) canvas().style.cursor = ""; });
  }

  private addRouteLayers() {
    const c = this.colors;
    this.map.addSource(ROUTES, { type: "geojson", lineMetrics: true, data: { type: "FeatureCollection", features: [] } });
    this.map.addSource(START, { type: "geojson", data: { type: "FeatureCollection", features: [] } });
    this.map.addSource(WAYPOINTS, { type: "geojson", data: { type: "FeatureCollection", features: [] } });
    this.map.addSource(HOVER, { type: "geojson", data: EMPTY });
    this.map.addSource(HERE, { type: "geojson", data: EMPTY });
    this.map.addSource(ZONES, { type: "geojson", data: EMPTY });
    this.map.addSource(ZONE_HANDLES, { type: "geojson", data: EMPTY });
    this.map.addSource(CHECKPOINTS, { type: "geojson", data: EMPTY });
    this.map.addSource(TRAVEL_ORIGINS, { type: "geojson", data: EMPTY });
    this.map.addSource(STOPS, { type: "geojson", data: EMPTY });
    this.map.addSource(COVERAGE, { type: "geojson", data: EMPTY });
    // Countries without routing data, under everything the app draws.
    this.map.addLayer({ id: "coverage-mask", type: "fill", source: COVERAGE, paint: { "fill-color": c.unavailable, "fill-opacity": 0.28 } });
    this.map.addLayer({ id: "coverage-edge", type: "line", source: COVERAGE, paint: { "line-color": c.unavailableEdge, "line-width": 1.5, "line-opacity": 0.6 } });
    // Areas sit under the routes: avoid in the "avoided" end of the cost ramp, prefer in the
    // cheap end (D97). Soft edges dashed, hard edges solid and heavier.
    const avoid = c.cost[c.cost.length - 1]!;
    const prefer = c.cost[0]!;
    const tint: ExpressionSpecification = ["case", ["==", ["get", "kind"], "prefer"], prefer, avoid];
    const hard: FilterSpecification = ["==", ["get", "hard"], true];
    this.map.addLayer({ id: "zone-fill", type: "fill", source: ZONES, paint: { "fill-color": tint, "fill-opacity": ["case", hard, 0.2, 0.12] } });
    this.map.addLayer({
      id: "zone-line-soft", type: "line", source: ZONES, filter: ["!", hard],
      paint: { "line-color": tint, "line-width": 2, "line-opacity": 0.8, "line-dasharray": [2, 2] },
    });
    this.map.addLayer({ id: "zone-line", type: "line", source: ZONES, filter: hard, paint: { "line-color": tint, "line-width": 3, "line-opacity": 0.9 } });
    const isSel: FilterSpecification = ["==", ["get", "selected"], true];
    const notSel: FilterSpecification = ["!=", ["get", "selected"], true];
    const join = { "line-join": "round", "line-cap": "round" } as const;
    // Line form carries state: candidates thin and muted, selected heavy and in the accent.
    // (No dashes: swisstopo draws railways dashed.)
    this.map.addLayer({
      id: "route-candidate-casing", type: "line", source: ROUTES, layout: join,
      filter: notSel,
      paint: { "line-color": c.casing, "line-width": ["interpolate", ["linear"], ["zoom"], 10, 5, 15, 8], "line-opacity": 0.85 },
    });
    this.map.addLayer({
      id: "route-candidate", type: "line", source: ROUTES, layout: join,
      filter: notSel,
      paint: {
        "line-color": c.candidate,
        "line-width": ["interpolate", ["linear"], ["zoom"], 10, 2.5, 15, 4],
        "line-opacity": 0.85,
      },
    });
    this.map.addLayer({
      id: "route-casing", type: "line", source: ROUTES, layout: join,
      filter: isSel,
      paint: { "line-color": c.casing, "line-width": ["interpolate", ["linear"], ["zoom"], 10, 7, 15, 11] },
    });
    this.map.addLayer({
      id: "route-selected", type: "line", source: ROUTES, layout: join,
      filter: isSel,
      paint: { "line-color": c.selected, "line-width": ["interpolate", ["linear"], ["zoom"], 10, 4, 15, 6.5] },
    });
    // Debug view: the selected line colored by cost per meter (D54).
    this.map.addLayer({
      id: "route-cost", type: "line", source: ROUTES, layout: { ...join, visibility: "none" },
      filter: isSel,
      paint: { "line-color": c.selected, "line-width": ["interpolate", ["linear"], ["zoom"], 10, 4, 15, 6.5] },
    });
    // Wide invisible line so thin candidates are easy to tap.
    this.map.addLayer({
      id: "route-hit", type: "line", source: ROUTES, layout: join,
      paint: { "line-color": "#000", "line-opacity": 0, "line-width": 22 },
    });
    this.map.addLayer({
      id: "start-point", type: "circle", source: START,
      // A→B: the start is station A, sized like the stops (ADR 0016); a loop keeps the plain dot.
      paint: { "circle-radius": ["case", ["get", "ab"], 9, 7], "circle-color": c.start, "circle-stroke-color": c.casing, "circle-stroke-width": ["case", ["get", "ab"], 2, 3] },
    });
    this.map.addLayer({
      id: "start-label", type: "symbol", source: START, filter: ["get", "ab"],
      layout: { "text-field": "A", "text-font": ["Noto Sans Bold"], "text-size": 11, "text-allow-overlap": true, "text-ignore-placement": true },
      paint: { "text-color": c.casing },
    });
    this.map.addLayer({
      id: "waypoints", type: "circle", source: WAYPOINTS,
      // Larger on touch screens so a fingertip hits it (ADR 0011).
      paint: { "circle-radius": matchMedia("(pointer: coarse)").matches ? 10 : 6, "circle-color": c.selected, "circle-stroke-color": c.casing, "circle-stroke-width": 2.5 },
    });
    this.map.addLayer({
      id: "zone-handles", type: "circle", source: ZONE_HANDLES,
      paint: {
        "circle-radius": ["case", ["get", "edge"], 5, 6.5],
        "circle-color": ["case", ["get", "edge"], c.casing, tint],
        "circle-stroke-color": ["case", ["get", "edge"], tint, c.casing],
        "circle-stroke-width": 2.5,
      },
    });
    // GPX checkpoints (D98): small flags on the route, named.
    this.map.addLayer({
      id: "checkpoints", type: "circle", source: CHECKPOINTS,
      paint: { "circle-radius": 5.5, "circle-color": c.casing, "circle-stroke-color": c.selected, "circle-stroke-width": 3 },
    });
    this.map.addLayer({
      id: "checkpoint-labels", type: "symbol", source: CHECKPOINTS,
      layout: { "text-field": ["get", "name"], "text-font": ["Noto Sans Bold"], "text-size": 12, "text-anchor": "left", "text-offset": [0.9, 0] },
      paint: { "text-color": c.palette.label, "text-halo-color": c.palette.halo, "text-halo-width": 1.5 },
    });
    // Travel origins: numbered ink markers, shown with the Travel time overlay (its `overlay-travel-…` layers).
    const travelVis = { visibility: this.map.getLayoutProperty("overlay-travel", "visibility") ?? "none" } as const;
    this.map.addLayer({
      id: "overlay-travel-origins", type: "circle", source: TRAVEL_ORIGINS, layout: travelVis,
      paint: { "circle-radius": 9, "circle-color": c.start, "circle-stroke-color": c.casing, "circle-stroke-width": 2 },
    });
    this.map.addLayer({
      id: "overlay-travel-labels", type: "symbol", source: TRAVEL_ORIGINS,
      layout: { ...travelVis, "text-field": ["to-string", ["get", "n"]], "text-font": ["Noto Sans Bold"], "text-size": 11, "text-allow-overlap": true, "text-ignore-placement": true },
      paint: { "text-color": c.casing },
    });
    // A→B stops as the query card's station list: 1, 2 … then B, the finish; ink, red stays the route's (ADR 0016).
    this.map.addLayer({
      id: "stops", type: "circle", source: STOPS,
      paint: { "circle-radius": 9, "circle-color": c.start, "circle-stroke-color": c.casing, "circle-stroke-width": 2 },
    });
    this.map.addLayer({
      id: "stop-labels", type: "symbol", source: STOPS,
      layout: { "text-field": ["to-string", ["get", "n"]], "text-font": ["Noto Sans Bold"], "text-size": 11, "text-allow-overlap": true, "text-ignore-placement": true },
      paint: { "text-color": c.casing },
    });
    this.map.addLayer({
      id: "here", type: "circle", source: HERE,
      paint: { "circle-radius": 7, "circle-color": c.here, "circle-stroke-color": c.casing, "circle-stroke-width": 3 },
    });
    this.map.addLayer({
      id: "hover", type: "circle", source: HOVER,
      paint: { "circle-radius": 6.5, "circle-color": c.casing, "circle-stroke-color": c.selected, "circle-stroke-width": 3.5 },
    });
  }

  setBaseMap(id: BaseMapId) {
    void this.ready.then(() => {
      for (const def of BASE_MAPS) {
        if (def.raster) this.map.setLayoutProperty(`base-${def.id}`, "visibility", def.id === id ? "visible" : "none");
      }
      for (const l of this.map.getStyle().layers) {
        if (l.id.startsWith(OUTDOOR_PREFIX)) this.map.setLayoutProperty(l.id, "visibility", id === "outdoor" ? "visible" : "none");
      }
      this.map.setPaintProperty("overlay-relief", "hillshade-exaggeration", RELIEF_STRENGTH[id] ?? 0.3);
    });
  }

  setOverlay(id: string, on: boolean) {
    void this.ready.then(() => {
      // An overlay may own extra layers named `overlay-<id>-…` (the SchweizMobil logos).
      for (const l of this.map.getStyle().layers) {
        if (l.id === `overlay-${id}` || l.id.startsWith(`overlay-${id}-`)) this.map.setLayoutProperty(l.id, "visibility", on ? "visible" : "none");
      }
      if (id === "webcams" && on) void this.loadWebcams();
      if (id === "schweizmobil" && on) void this.loadLogos();
    });
  }

  private logosLoaded = false;
  /** SchweizMobil route logos, fetched once (~80 kB gzipped) the first time the overlay is on (D103). */
  private async loadLogos() {
    if (this.logosLoaded) return;
    this.logosLoaded = true;
    const fc = await fetchSchweizMobilLogos().catch(() => null);
    if (fc) (this.map.getSource("schweizmobil-logos") as GeoJSONSource).setData(fc);
    else this.logosLoaded = false; // try again next time it is switched on
  }

  private visible = (layer: string) => this.map.getLayoutProperty(layer, "visibility") === "visible";
  private webcamSeq = 0;
  /** Webcams for the current view, from zoom WEBCAM_MIN_ZOOM up, while that overlay is on (D102). */
  private async loadWebcams() {
    if (!this.map.getLayer("overlay-webcams") || !this.visible("overlay-webcams")) return;
    const src = this.map.getSource("webcams") as GeoJSONSource;
    if (this.map.getZoom() < WEBCAM_MIN_ZOOM) { src.setData({ type: "FeatureCollection", features: [] }); return; }
    const b = this.map.getBounds(), mine = ++this.webcamSeq;
    // shortcut: without a server key (503) the overlay just stays empty; hide its toggle via /api/health if that confuses people.
    const fc = await fetchWebcams(b.getWest(), b.getSouth(), b.getEast(), b.getNorth()).catch(() => null);
    if (fc && mine === this.webcamSeq) src.setData(fc);
  }

  private popup: maplibregl.Popup | null = null;
  /** A plain map click (no route, no drag, not picking the start; D104): webcam or SchweizMobil info. */
  async showInfo(p: LatLon) {
    await this.ready;
    this.popup?.remove();
    const at = this.map.project([p.lon, p.lat]);
    const open = (node: HTMLElement, where: LatLon) => {
      this.popup = new maplibregl.Popup({ maxWidth: "320px" }).setLngLat([where.lon, where.lat]).setDOMContent(node).addTo(this.map);
    };
    if (this.visible("overlay-webcams")) {
      const f = this.map.queryRenderedFeatures([[at.x - 6, at.y - 6], [at.x + 6, at.y + 6]], { layers: ["overlay-webcams"] })[0];
      if (f) {
        const [lon, lat] = (f.geometry as unknown as { coordinates: [number, number] }).coordinates;
        return open(webcamPopup(f.properties as WebcamProps), { lat, lon });
      }
    }
    if (this.visible("overlay-schweizmobil")) {
      const b = this.map.getBounds(), c = this.map.getCanvas();
      const rs = await identifySchweizMobil(p, [b.getWest(), b.getSouth(), b.getEast(), b.getNorth()], { w: c.clientWidth, h: c.clientHeight }).catch(() => []);
      if (rs.length) open(schweizMobilPopup(rs), p);
    }
  }

  async setRoutes(routes: Route[], selected: string | null) {
    this.routes = routes;
    this.selected = selected;
    await this.ready;
    this.redraw();
  }

  async select(id: string | null) {
    this.selected = id;
    await this.ready;
    this.redraw();
  }

  async setStart(p: LatLon | null) {
    this.start = p;
    await this.ready;
    this.drawStart();
  }

  /** With stops shown (A→B) the start is labelled A. */
  private drawStart() {
    const p = this.start;
    (this.map.getSource(START) as GeoJSONSource).setData({
      type: "FeatureCollection",
      features: p ? [{ type: "Feature", properties: { ab: this.stops.length > 0 }, geometry: { type: "Point", coordinates: [p.lon, p.lat] } }] : [],
    });
  }

  /** Dev route mode: every point is drawn (and draggable). */
  async setWaypoints(points: LatLon[]) {
    await this.ready;
    this.wps = [];
    this.drawPoints(points.map((p, i) => [p, i]));
  }

  /** The selected loop's waypoints; the start and finish get no handle. */
  async setHandles(points: LatLon[]) {
    await this.ready;
    this.wps = points;
    this.drawHandles(points);
  }

  private drawHandles(points: LatLon[]) {
    this.drawPoints(this.editOn ? points.map((p, i) => [p, i] as [LatLon, number]).slice(1, -1) : []);
  }

  /** Map edit mode (ADR 0011): show the selected loop's vias and allow editing them. */
  async setEditMode(on: boolean) {
    this.editOn = on;
    await this.ready;
    this.drawHandles(this.wps);
  }

  private drawPoints(points: [LatLon, number][]) {
    (this.map.getSource(WAYPOINTS) as GeoJSONSource).setData({
      type: "FeatureCollection",
      features: points.map(([p, i]) => ({
        type: "Feature", properties: { i }, geometry: { type: "Point", coordinates: [p.lon, p.lat] },
      })),
    });
  }

  /** Redraw the slope overlay with a new full-red angle (ADR 0020). */
  async setSlopeMax(deg: number) {
    await this.ready;
    (this.map.getSource("slope") as maplibregl.RasterTileSource).setTiles(slopeTiles(deg));
  }

  /** "Color by" for the selected route's line (ADR 0018). */
  async setColoring(by: ColorBy) {
    this.coloring = by;
    await this.ready;
    this.redraw();
  }

  /** Dims everything outside the covered countries. */
  async setUnavailable(c: Coverage) {
    await this.ready;
    (this.map.getSource(COVERAGE) as GeoJSONSource).setData(maskOf(c));
  }

  /** True when a screen point lies in a dimmed (not covered) area. */
  unavailableAt(at: { x: number; y: number }): boolean {
    return !!this.map.getLayer("coverage-mask") && this.map.queryRenderedFeatures([at.x, at.y], { layers: ["coverage-mask"] }).length > 0;
  }

  /** Pan limit: the served area padded by 1°. */
  setCoverage(b: { min_lat: number; min_lon: number; max_lat: number; max_lon: number }) {
    this.map.setMaxBounds([[b.min_lon - 1, b.min_lat - 1], [b.max_lon + 1, b.max_lat + 1]]);
  }

  fitBounds(b: { min_lat: number; min_lon: number; max_lat: number; max_lon: number }, padding: maplibregl.PaddingOptions) {
    this.map.fitBounds([[b.min_lon, b.min_lat], [b.max_lon, b.max_lat]], { padding, duration: 600 });
  }

  fitRoute(id: string, padding: maplibregl.PaddingOptions) {
    const r = this.routes.find((x) => x.id === id);
    if (!r) return;
    this.map.fitBounds(bounds(r.geometry.coordinates), { padding, duration: 600, maxZoom: 15 });
  }

  flyTo(p: LatLon, zoom = 13) {
    this.map.flyTo({ center: [p.lon, p.lat] as LngLatLike, zoom, duration: 800 });
  }

  /** Marker on the selected route where the elevation chart is hovered. */
  async setHover(p: LatLon | null) {
    await this.ready;
    (this.map.getSource(HOVER) as GeoJSONSource).setData(point(p));
  }

  /** The user's location dot. */
  async setHere(p: LatLon | null) {
    await this.ready;
    (this.map.getSource(HERE) as GeoJSONSource).setData(point(p));
  }

  /** Avoid areas (D90). */
  async setZones(zones: readonly Zone[]) {
    this.zones = zones;
    await this.ready;
    if (!this.zoneDrag) this.drawZones(zones);
  }

  /** Travel origins (ADR 0002). */
  async setOrigins(origins: readonly TravelOrigin[]) {
    this.origins = origins;
    await this.ready;
    if (!this.pointDrag) this.drawOrigins(origins);
  }

  private drawOrigins(origins: readonly TravelOrigin[]) {
    (this.map.getSource(TRAVEL_ORIGINS) as GeoJSONSource).setData({
      type: "FeatureCollection",
      features: origins.map((o, i) => ({ type: "Feature", properties: { i, n: i + 1 }, geometry: { type: "Point", coordinates: [o.lon, o.lat] } })),
    });
  }

  /** A→B stops in order; the last is the finish. */
  async setStops(points: LatLon[]) {
    this.stops = points;
    await this.ready;
    this.drawStart();
    if (!this.pointDrag) this.drawStops(points);
  }

  private drawStops(points: LatLon[]) {
    (this.map.getSource(STOPS) as GeoJSONSource).setData({
      type: "FeatureCollection",
      features: points.map((p, i) => ({
        type: "Feature", properties: { i, n: i === points.length - 1 ? "B" : i + 1 }, geometry: { type: "Point", coordinates: [p.lon, p.lat] },
      })),
    });
  }

  /** The reach image for the Travel time overlay (drawn by the client, ADR 0005), or none. */
  async setTravel(img: ReachImage | null) {
    await this.ready;
    const src = this.map.getSource(TRAVEL) as maplibregl.ImageSource;
    if (!img) { src.updateImage({ url: BLANK, coordinates: CH_CORNERS }); return; }
    const [w, s, e, n] = img.bounds;
    src.updateImage({ image: new ImageData(img.data, img.width, img.height), coordinates: [[w, n], [e, n], [e, s], [w, s]] });
  }

  /** GPX checkpoints (D98). */
  async setCheckpoints(cps: readonly Checkpoint[]) {
    await this.ready;
    (this.map.getSource(CHECKPOINTS) as GeoJSONSource).setData({
      type: "FeatureCollection",
      features: cps.map((c, i) => ({ type: "Feature", properties: { i, name: c.name }, geometry: { type: "Point", coordinates: [c.lon, c.lat] } })),
    });
  }

  private drawZones(zones: readonly Zone[]) {
    (this.map.getSource(ZONES) as GeoJSONSource).setData({
      type: "FeatureCollection",
      features: zones.map((z, i) => ({
        type: "Feature", properties: { i, kind: z.kind ?? "avoid", hard: !!z.hard }, geometry: { type: "Polygon", coordinates: [circle(z)] },
      })),
    });
    (this.map.getSource(ZONE_HANDLES) as GeoJSONSource).setData({
      type: "FeatureCollection",
      features: zones.flatMap((z, i) => [
        { type: "Feature" as const, properties: { i, edge: false, kind: z.kind ?? "avoid" }, geometry: { type: "Point" as const, coordinates: [z.lon, z.lat] } },
        { type: "Feature" as const, properties: { i, edge: true, kind: z.kind ?? "avoid" }, geometry: { type: "Point" as const, coordinates: edgePoint(z) } },
      ]),
    });
  }

  zoomIn() { this.map.zoomIn(); }
  zoomOut() { this.map.zoomOut(); }

  private redraw() {
    const sel = this.routes.find((r) => r.id === this.selected);
    const cols = sel && segmentColors(sel, this.coloring, { ramp: this.colors.cost, surface: this.colors.surface, tlm: this.colors.tlm });
    const grad = (cols && stepGradient(sel.geometry.coordinates, (i) => cols[i]!)) as maplibregl.ExpressionSpecification | null;
    this.map.setLayoutProperty("route-cost", "visibility", grad ? "visible" : "none");
    if (grad) this.map.setPaintProperty("route-cost", "line-gradient", grad);
    // Selected route last so it sits on top within the shared source.
    const ordered = [...this.routes].sort((a, b) => Number(a.id === this.selected) - Number(b.id === this.selected));
    (this.map.getSource(ROUTES) as GeoJSONSource).setData({
      type: "FeatureCollection",
      features: ordered.map((r) => ({
        type: "Feature",
        properties: { id: r.id, selected: r.id === this.selected },
        geometry: { type: "LineString", coordinates: r.geometry.coordinates.map(([x, y]) => [x, y]) },
      })),
    });
  }

  destroy() { this.map.remove(); }
}

/** A zone as it looks while its center (`edge` false) or edge handle is dragged to `p`. */
function zoneAfter(z: Zone, edge: boolean, p: LatLon): Zone {
  return edge ? { ...z, radius_m: radiusTo(z, p) } : { ...z, lat: p.lat, lon: p.lon };
}
