// App state as Solid signals. One module so components share a single source.

import { createEffect, createMemo, createRoot, createSignal, flush } from "solid-js";
import type { Area } from "./map/coverage";
import type { BaseMapId } from "./map/basemaps";
import { DEFAULT_BASE_MAP, DEFAULT_OVERLAYS } from "./map/basemaps";
import { SLOPE_DEFAULT_DEG, SLOPE_MAX_DEG, SLOPE_MIN_DEG } from "./map/slope";
import { todayCET, validDay } from "./map/shade";
import type { Bbox } from "./search";
import type { BreakdownKey, Checkpoint, LatLon, Penalties, Route, Weights } from "./routes/types";
import { ApiError, generate, isAbortError, routeVia, travel, type ClimbGoal } from "./api";
import { clampMinutes, loadOrigins, withOrigin, type Stop, type TravelOrigin } from "./routes/travel";
import { clampRadius, MAX_ZONES, ZONE_DEFAULT_M, type Zone } from "./routes/zones";
import { decodeShare, sharedWeights, DEFAULT_PENALTIES, encodeShare, MAX_CHECKPOINTS } from "./url";
import { DEFAULT_TLM, tlmOnly, type TlmMode } from "./routes/tlm";
import type { ColorBy } from "./map/segments";
import { nearestOnRoute } from "./routes/gpx";
import { copyId } from "./routes/copies";
import { abPresets, loadStops, MAX_STOPS, minKm, moveItem } from "./routes/ab";
import {
  createRequestController, HILLINESS_M_PER_KM, RequestSlot, sameClimb, samePenalties, sameWeights,
} from "./requests";

export type Hilliness = "gentle" | "hilly" | "mountain";
export const HILLINESS: Record<Hilliness, { label: string; mPerKm: number }> = {
  gentle: { label: "Gentle", mPerKm: HILLINESS_M_PER_KM.gentle },
  hilly: { label: "Hilly", mPerKm: HILLINESS_M_PER_KM.hilly },
  mountain: { label: "Mountain", mPerKm: HILLINESS_M_PER_KM.mountain },
};
export const DISTANCE_PRESETS_KM = [10, 15, 21] as const;

export const DEFAULT_WEIGHTS: Weights = { slope: 1, slope_down: 1, uphill: 0, downhill: -1, surface: 1, tech: 1, technical: -1, official: 1, forest: 1, urban: 1, traffic: 1, view: 0 };

/** Score bar labels. */
export const FACTORS: Record<BreakdownKey, { label: string }> = {
  climb: { label: "Elevation" },
  official: { label: "Marked trails" },
  surface: { label: "Surface" },
  slope: { label: "Gradient" },
  tech: { label: "Technical terrain" },
  forest: { label: "Forest" },
  urban: { label: "Away from towns" },
  traffic: { label: "Quiet roads" },
  view: { label: "Views" },
};

export type RouteMode = "loop" | "ab";
/** A stop after the start (ADR 0014); `name` as for the start. Not `Stop`: routes/travel has one. */
export type RouteStop = LatLon & { name: string | null };

/** Climb: a preset follows the distance, meters are fixed, "max" asks for as much as possible (ADR 0088). */
export type Climb = { preset: Hilliness } | { m: number } | "max" | "off";
export const CLIMB_STEP_M = 10;
export const climbMaxM = () => Math.max(1500, Math.ceil((150 * distanceKm()) / 100) * 100);

const STORE_KEY = "trail-calc:v1";
interface Stored {
  start?: LatLon; startName?: string | null; baseMap?: BaseMapId; overlays?: string[]; zones?: Zone[]; checkpoints?: Checkpoint[];
  /** Travel origins (ADR 0002): this device only, never in share links. */
  origins?: TravelOrigin[];
  mode?: RouteMode; stops?: RouteStop[];
  /** Slope overlay's full-red angle (ADR 0020). */
  slopeMax?: number;
}
function load(): Stored {
  try { return JSON.parse(localStorage.getItem(STORE_KEY) ?? "{}") as Stored; } catch { return {}; }
}
function save(patch: Stored) {
  try { localStorage.setItem(STORE_KEY, JSON.stringify({ ...load(), ...patch })); } catch { /* storage unavailable */ }
}
const stored = load();

/** No default start (ADR 0147): null until the user picks one; a stored start comes back. */
export const [start, setStartRaw] = createSignal<LatLon | null>(stored.start ?? null);
/** Name of a searched start (ADR 0093); null when it was picked on the map. */
export const [startName, setStartName] = createSignal<string | null>(stored.start ? (stored.startName ?? null) : null);
export const [distanceKm, setDistanceKm] = createSignal(15);
export const [climb, setClimbRaw] = createSignal<Climb>({ preset: "hilly" });
export const [strictness, setStrictnessRaw] = createSignal(0.8);
export const [weights, setWeights] = createSignal<Weights>({ ...DEFAULT_WEIGHTS });
/** Hardest SAC grade a loop may use, T1–T6 (ADR 0117). */
export const [maxSac, setMaxSacRaw] = createSignal(3);
/** Which ways routes use (ADR 0009): swisstopo only, swisstopo preferred, or all of OSM. */
export const [tlmMode, setTlmModeRaw] = createSignal<TlmMode>(DEFAULT_TLM);
/** Repeat, area, stem and overlap penalties (ADR 0145). */
export const [penalties, setPenaltiesRaw] = createSignal<Penalties>({ ...DEFAULT_PENALTIES });
/** Avoid areas (ADR 0126). */
export const [zones, setZonesRaw] = createSignal<readonly Zone[]>(Array.isArray(stored.zones) ? stored.zones.slice(0, MAX_ZONES) : []);
/** GPX checkpoints (ADR 0134): kept across loops, exported when near the loop. */
export const [checkpoints, setCheckpointsRaw] = createSignal<readonly Checkpoint[]>(
  Array.isArray(stored.checkpoints) ? stored.checkpoints.slice(0, MAX_CHECKPOINTS) : [],
);
export const [baseMap, setBaseMapRaw] = createSignal<BaseMapId>(stored.baseMap ?? DEFAULT_BASE_MAP);
export const [overlays, setOverlaysRaw] = createSignal<readonly string[]>(stored.overlays ?? DEFAULT_OVERLAYS);
export const [routes, setRoutes] = createSignal<Route[]>([]);
export const [selectedId, setSelectedId] = createSignal<string | null>(null);
/** Map edit mode for the selected loop's vias (ADR 0011); MapView ends it when nothing is selected. */
export const [editMode, setEditMode] = createSignal(false);
export const [status, setStatus] = createSignal<"idle" | "loading" | "error">("idle");
/** A live refresh (ADR 0091) is in flight; unlike `status` it doesn't move the sheet. */
export const [refreshing, setRefreshing] = createSignal(false);
export const [errorMsg, setErrorMsg] = createSignal<string | null>(null);
export const [queryOpen, setQueryOpen] = createSignal(true);
export const [pickingStart, setPickingStart] = createSignal(false);
/** The next map click adds an A→B stop (like `pickingStart`); `stopPickIndex` set: it moves that stop instead. */
export const [pickingStop, setPickingStop] = createSignal(false);
export const [stopPickIndex, setStopPickIndex] = createSignal<number | null>(null);
/** Pick stop `i` on the map (null: add one); one pick at a time. */
export function pickStop(i: number | null) {
  setPickingStart(false);
  setStopPickIndex(i);
  setPickingStop(true);
}
/** Settings changed since the routes were generated. */
export const [stale, setStale] = createSignal(false);

/** Index into the selected route's coordinates under the pointer (chart or map), or null. */
export const [hoverIndex, setHoverIndex] = createSignal<number | null>(null);

export const selected = createRoot(() => createMemo(() => routes().find((r) => r.id === selectedId()) ?? null));

export function setStart(p: LatLon, name: string | null = null) {
  setStartRaw(p);
  clearDirect();
  setStartName(name);
  save({ start: p, startName: name });
  if (routes().length) setStale(true);
}
export function setBaseMap(id: BaseMapId) {
  setBaseMapRaw(id);
  save({ baseMap: id });
}
/** Slope overlay: the angle drawn fully red (ADR 0020). */
export const [slopeMax, setSlopeMaxRaw] = createSignal(clampSlope(stored.slopeMax ?? SLOPE_DEFAULT_DEG));
function clampSlope(v: number) { return Math.min(SLOPE_MAX_DEG, Math.max(SLOPE_MIN_DEG, Math.round(v) || SLOPE_DEFAULT_DEG)); }
export function setSlopeMax(v: number) {
  setSlopeMaxRaw(clampSlope(v));
  save({ slopeMax: slopeMax() });
}
/** Sun shade overlay: the date drawn, not saved. The range keeps a year typed digit by digit (0002, 0020) out. */
export const SHADE_FIRST_DAY = "1900-01-01", SHADE_LAST_DAY = "2100-12-31";
export const [shadeDate, setShadeDateRaw] = createSignal(todayCET());
export function setShadeDate(day: string) {
  if (validDay(day) && day >= SHADE_FIRST_DAY && day <= SHADE_LAST_DAY) setShadeDateRaw(day);
}
export function toggleOverlay(id: string) {
  const next = overlays().includes(id) ? overlays().filter((o) => o !== id) : [...overlays(), id];
  setOverlaysRaw(next);
  save({ overlays: next });
  if (id === "travel") refreshTravel();
}

/** Loop or A→B (ADR 0014, 0015); stops stay stored, and hidden, in loop mode. */
export const [mode, setModeRaw] = createSignal<RouteMode>(stored.mode === "ab" ? "ab" : "loop");
export const [stops, setStopsRaw] = createSignal<readonly RouteStop[]>(loadStops(stored.stops));
/** Shown routes never mix modes: switching drops them. */
export function setMode(m: RouteMode) {
  if (m === mode()) return; // re-clicking the active mode keeps the routes
  setModeRaw(m);
  save({ mode: m });
  clearDirect();
  reqCtl.setSnapToDirect(m === "ab"); // ADR 0017: switching into A→B starts at Direct
  if (m === "loop") setPickingStop(false);
  if (routes().length) editQuery();
  if (m === "loop" && distanceKm() < minKm(null)) setDistanceKm(minKm(null)); // A→B allows shorter
}
export function setStops(s: readonly RouteStop[]) {
  const next = s.slice(0, MAX_STOPS);
  setStopsRaw(next);
  save({ stops: next });
  clearDirect();
  if (mode() === "ab" && routes().length) setStale(true);
}
export function addStop(p: LatLon, name: string | null = null) {
  if (stops().length < MAX_STOPS) setStops([...stops(), { lat: p.lat, lon: p.lon, name }]);
}
/** A dragged stop loses its searched name, as a map-picked start has none. */
export const moveStop = (i: number, p: LatLon, name: string | null = null) =>
  setStops(stops().map((s, j) => (j === i ? { lat: p.lat, lon: p.lon, name } : s)));
// Indices shift: a pending map pick would land on the wrong stop.
export const removeStop = (i: number) => { setPickingStop(false); setStops(stops().filter((_, j) => j !== i)); };
export const reorderStop = (from: number, to: number) => { setPickingStop(false); setStops(moveItem(stops(), from, to)); };

/** Shortest A→B distance through the stops, in meters; null in loop mode, without stops, or on error. */
export const [directM, setDirectM] = createSignal<number | null>(null);
export const [directError, setDirectError] = createSignal<string | null>(null);
/** Edited copies (ADR 0137): earlier versions per copy id for Undo. */
export const [history, setHistory] = createSignal<Record<string, Route[]>>({});
export const [editError, setEditError] = createSignal<string | null>(null);

const withinDistance = (m: number) => Math.abs(m - distanceKm() * 1000) / (distanceKm() * 1000) <= 0.1;
/** Re-route a loop through its waypoints under the current weights and its own climb pressure. */
async function reroute(r: Route, wps: LatLon[], id: string, signal?: AbortSignal, keep?: ([number, number][] | null)[]): Promise<Route> {
  const next = await routeVia(wps, { ...weights(), climb_pressure: r.climb_pressure }, maxSac(), climbTargetM(), zones(), penalties(), tlmOnly(tlmMode()), signal, keep);
  return { ...next, id, copyOf: r.copyOf, climb_pressure: r.climb_pressure, distance_met: withinDistance(next.distance_m) };
}

const reqCtl = createRequestController({
  getStart: start,
  getStops: stops,
  getMode: mode,
  getDistanceKm: distanceKm,
  setDistanceKm,
  getClimb: climb,
  setClimbRaw,
  getStrictness: strictness,
  setStrictnessRaw,
  getWeights: weights,
  setWeightsRaw: setWeights,
  getMaxSac: maxSac,
  setMaxSacRaw,
  getTlmMode: tlmMode,
  setTlmModeRaw,
  getPenalties: penalties,
  setPenaltiesRaw,
  getZones: zones,
  setZonesRaw,
  saveZones: (z) => save({ zones: [...z] }),
  getRoutes: routes,
  setRoutes,
  getSelectedId: selectedId,
  setSelectedId,
  getQueryOpen: queryOpen,
  setQueryOpen,
  setStatus,
  setRefreshing,
  setErrorMsg,
  setStale,
  setEditMode,
  setHistory,
  setEditError,
  setPickingStart,
  setPickingStop,
  getDirectM: directM,
  setDirectM,
  setDirectError,
  generate,
  routeVia,
  reroute,
});

/** Over 80 km direct there are no presets and nothing to find (ADR 0015). */
export const directTooFar = () => reqCtl.directTooFar();
export const distancePresets = (): readonly number[] => {
  if (mode() === "loop") return DISTANCE_PRESETS_KM;
  const d = directM();
  return d === null ? [] : abPresets(d / 1000);
};
/** The old ends' distance must not gate Find or a share link while the new one loads. */
function clearDirect() {
  reqCtl.clearDirect();
}
createRoot(() => createEffect(
  () => [queryOpen(), mode(), start(), stops(), weights(), maxSac(), zones(), penalties(), tlmOnly(tlmMode())],
  () => reqCtl.syncDirect(),
));

/** Travel time layer (ADR 0002, 0005): the origins, and the stations each reaches. */
export const [origins, setOriginsRaw] = createSignal<readonly TravelOrigin[]>(loadOrigins(stored.origins));
/** The server's answer and the origins it was for, so the area and hover times agree. */
export interface TravelReach { origins: readonly TravelOrigin[]; stops: Stop[][] }
export const [travelReach, setTravelReach] = createSignal<TravelReach | null>(null);
export const [travelError, setTravelError] = createSignal<string | null>(null);
/** Origin whose list row the mouse is on: the map shows only its reach. */
export const [travelFocus, setTravelFocus] = createSignal<number | null>(null);
function setOrigins(o: readonly TravelOrigin[]) {
  setOriginsRaw(o);
  save({ origins: [...o] });
  refreshTravel();
}
export function addOrigin(p: LatLon) {
  setOrigins(withOrigin(origins(), p));
  if (!overlays().includes("travel")) toggleOverlay("travel");
}
export const moveOrigin = (i: number, p: LatLon) => setOrigins(origins().map((o, j) => (j === i ? { ...o, ...p } : o)));
export const setOriginMinutes = (i: number, m: number) =>
  setOrigins(origins().map((o, j) => (j === i ? { ...o, minutes: clampMinutes(m) } : o)));
export const removeOrigin = (i: number) => setOrigins(origins().filter((_, j) => j !== i));

const travelSlot = new RequestSlot();
/** Fetch the reach image shortly after the last change (a scrubbed budget sends many). */
export function refreshTravel() {
  // Read the state when the timer fires: Solid 2.0 applies a set only at the next flush,
  // so reading here, right after setOrigins or toggleOverlay, sees the previous value.
  travelSlot.schedule(250, () => {
    const list = origins();
    if (!overlays().includes("travel") || list.length === 0) {
      travelSlot.abort();
      setTravelReach(null);
      setTravelError(null);
      return;
    }
    const { signal, isCurrent, done } = travelSlot.start();
    travel(list, signal).then(
      (r) => {
        done();
        if (isCurrent()) { setTravelReach({ origins: list, stops: r.origins }); setTravelError(null); }
      },
      (e: unknown) => {
        done();
        if (!isCurrent() || isAbortError(e)) return;
        setTravelReach(null);
        setTravelError(e instanceof ApiError && e.message === "no transit data loaded"
          ? "Travel times aren't available on this server."
          : "Couldn't load travel times.");
      },
    );
  });
}
/** The climb goal for `/api/generate`, or null without one ("off"). */
export function climbGoal(): ClimbGoal | null {
  return reqCtl.climbGoal();
}
/** Target meters of climb, or null for "as much as possible" and "off". */
export function climbTargetM(): number | null {
  return reqCtl.climbTargetM();
}
export function climbLabel() {
  const c = climb();
  if (c === "max") return "Max climb";
  if (c === "off") return "Any climb";
  return "preset" in c ? HILLINESS[c.preset].label : `${c.m} m up`;
}

// Setting changes regenerate shortly after the user lets go, while routes are shown (ADR 0091).
export const setDistance = (km: number) => reqCtl.setDistance(km);
export const setMaxSac = (v: number) => reqCtl.setMaxSac(v);
/** A slider's whole new weights (ADR 0012's `withN`), one refresh. */
export const setWeightsFrom = (next: Weights) => reqCtl.setWeightsFrom(next);
export const setClimb = (c: Climb) => reqCtl.setClimb(c);
export const setTlmMode = (m: TlmMode) => reqCtl.setTlmMode(m);
export const setPenalty = (k: keyof Penalties, v: number) => reqCtl.setPenalty(k, v);
const CLEAR_WEIGHTS: Weights = { slope: 0, slope_down: 0, uphill: 0, downhill: 0, surface: 0, tech: 0, technical: 0, official: 0, forest: 0, urban: 0, traffic: 0, view: 0 };
/** Clear all (ADR 0144, 0010): only the distance drives the route; checkpoints and travel origins go too. */
export function clearAll() {
  const routingChanged = !sameWeights(weights(), CLEAR_WEIGHTS)
    || !sameClimb(climb(), "off")
    || maxSac() !== 3
    || tlmOnly(tlmMode()) !== tlmOnly(DEFAULT_TLM)
    || !samePenalties(penalties(), DEFAULT_PENALTIES)
    || zones().length > 0;
  setWeights({ ...CLEAR_WEIGHTS });
  setClimbRaw("off");
  setMaxSacRaw(3);
  setTlmModeRaw(DEFAULT_TLM); // a way limit like the hardest grade: back to its default (ADR 0007)
  setColorBy(DEFAULT_COLOR_BY);
  setPenaltiesRaw({ ...DEFAULT_PENALTIES });
  setZonesRaw([]);
  save({ zones: [] });
  setCheckpoints([]);
  setOrigins([]);
  if (routingChanged) reqCtl.settingsChanged();
}
/** Reset to defaults: every setting back to how a first visit starts; map areas stay. */
export function resetDefaults() {
  const routingChanged = !sameWeights(weights(), DEFAULT_WEIGHTS)
    || !sameClimb(climb(), { preset: "hilly" })
    || strictness() !== 0.8
    || maxSac() !== 3
    || tlmOnly(tlmMode()) !== tlmOnly(DEFAULT_TLM)
    || !samePenalties(penalties(), DEFAULT_PENALTIES);
  setWeights({ ...DEFAULT_WEIGHTS });
  setClimbRaw({ preset: "hilly" });
  setStrictnessRaw(0.8);
  setMaxSacRaw(3);
  setTlmModeRaw(DEFAULT_TLM);
  setColorBy(DEFAULT_COLOR_BY);
  setPenaltiesRaw({ ...DEFAULT_PENALTIES });
  if (routingChanged) reqCtl.settingsChanged();
}
export const setStrictness = (v: number) => reqCtl.setStrictness(v);
export const setZones = (z: readonly Zone[]) => reqCtl.setZones(z);
export function addZone(p: LatLon, kind: "avoid" | "prefer" = "avoid", hard = false) {
  if (zones().length < MAX_ZONES) setZones([...zones(), { ...p, radius_m: ZONE_DEFAULT_M, kind, ...(hard ? { hard } : {}) }]);
}
export const toggleHard = (i: number) => setZones(zones().map((z, j) => (j === i ? { ...z, hard: !z.hard } : z)));
export const moveZone = (i: number, p: LatLon) => setZones(zones().map((z, j) => (j === i ? { ...z, ...p } : z)));
export const resizeZone = (i: number, m: number) => setZones(zones().map((z, j) => (j === i ? { ...z, radius_m: clampRadius(m) } : z)));
export const removeZone = (i: number) => setZones(zones().filter((_, j) => j !== i));

/** Checkpoints don't change the routing, so no regenerate. */
function setCheckpoints(c: readonly Checkpoint[]) {
  setCheckpointsRaw(c);
  save({ checkpoints: [...c] });
}
/** A checkpoint on the selected loop's track point nearest `p`. */
export function addCheckpoint(p: LatLon) {
  const r = selected();
  if (!r || checkpoints().length >= MAX_CHECKPOINTS) return;
  const [lon, lat] = r.geometry.coordinates[nearestOnRoute(r.geometry.coordinates, p).i]!;
  setCheckpoints([...checkpoints(), { lat, lon, name: `CP${checkpoints().length + 1}` }]);
}
export const renameCheckpoint = (i: number, name: string) =>
  setCheckpoints(checkpoints().map((c, j) => (j === i ? { ...c, name: name.slice(0, 40) } : c)));
export const removeCheckpoint = (i: number) => setCheckpoints(checkpoints().filter((_, j) => j !== i));

/** How the selected route's line and elevation chart are colored (ADR 0018). */
export const DEFAULT_COLOR_BY: ColorBy = "tlm";
export const [colorBy, setColorBy] = createSignal<ColorBy>(DEFAULT_COLOR_BY);
/** `/api/route` takes at most 20 waypoints. */
export const MAX_WAYPOINTS = 20;

const replaceRoute = (id: string, r: Route) => setRoutes((rs) => rs.map((x) => (x.id === id ? r : x)));

/** Edit a loop's waypoints (ADR 0137): a generated loop gets a new copy, a copy changes in place with Undo. */
export async function editWaypoints(id: string, wps: LatLon[], keep?: ([number, number][] | null)[]) {
  const r = routes().find((x) => x.id === id);
  if (!r || wps.length > MAX_WAYPOINTS) return;
  const { signal, isCurrent, done } = reqCtl.editSlot.start();
  setRefreshing(true);
  try {
    if (r.copyOf) {
      const next = await reroute(r, wps, id, signal, keep);
      if (!isCurrent()) return;
      done();
      setHistory((h) => ({ ...h, [id]: [...(h[id] ?? []), r] }));
      replaceRoute(id, next);
    } else {
      const cid = copyId(id);
      const next = { ...(await reroute(r, wps, cid, signal, keep)), copyOf: id };
      if (!isCurrent()) return;
      done();
      setRoutes((rs) => {
        // after the original and its earlier copies
        const i = rs.length - [...rs].reverse().findIndex((x) => x.id === id || x.copyOf === id);
        return [...rs.slice(0, i), next, ...rs.slice(i)];
      });
      setSelectedId(cid);
    }
    setEditError(null);
  } catch (e) {
    done();
    if (!isCurrent() || isAbortError(e)) {
      if (isCurrent() && !reqCtl.findSlot.active && !reqCtl.editSlot.active) setRefreshing(false);
      return;
    }
    setEditError(e instanceof ApiError ? `Couldn't route there: ${e.message}` : "Couldn't reach the route server.");
  }
  if (isCurrent() && !reqCtl.findSlot.active && !reqCtl.editSlot.active) setRefreshing(false);
}
/** Undo the copy's last edit; undoing its first edit deletes the copy. */
export function undoEdit(id: string) {
  const h = history()[id];
  if (!h?.length) return deleteCopy(id);
  replaceRoute(id, h[h.length - 1]!);
  setHistory((x) => ({ ...x, [id]: h.slice(0, -1) }));
  setEditError(null);
}
/** Remove an edited copy and go back to the loop it was made from. */
export function deleteCopy(id: string) {
  const r = routes().find((x) => x.id === id);
  if (!r?.copyOf) return;
  setRoutes((rs) => rs.filter((x) => x.id !== id));
  setHistory(({ [id]: _, ...rest }) => rest);
  if (selectedId() === id) setSelectedId(routes().some((x) => x.id === r.copyOf) ? r.copyOf : (routes()[0]?.id ?? null));
  setEditError(null);
}

/** "Change" (or a query chip): drop the loops and any pending refresh, so nothing regenerates until "Find loops". */
export function editQuery() {
  reqCtl.editQuery();
}
/** Generate loops with `POST /api/generate`. A live refresh keeps the query card as it is and the same loop slot selected. */
export function findRoutes(opts: { keepOpen?: boolean } = {}) {
  return reqCtl.findRoutes(opts);
}

/** A link that reopens this query, the selected loop and its edits (ADR 0127). */
export function shareLink(): string {
  const r = selected();
  // A copy is shared as its original's slot plus the copy's points; opening the link recreates the copy.
  const i = Math.max(0, routes().findIndex((x) => x.id === (r?.copyOf ?? r?.id)));
  const hash = encodeShare({
    start: start()!, km: distanceKm(), climb: climb(), strictness: strictness(),
    weights: weights(), maxSac: maxSac(), zones: [...zones()], checkpoints: [...checkpoints()], loop: i,
    wps: r?.copyOf ? r.waypoints : null, penalties: penalties(), tlm: tlmMode(),
    stops: mode() === "ab" ? stops().map(({ lat, lon }) => ({ lat, lon })) : [],
  });
  // A query, not a hash: link-preview crawlers only send the server the query (ADR 0006).
  return `${location.origin}${location.pathname}?${hash}`;
}

/** Open a share link from the URL query (or an older link's hash): apply it, generate, select and re-edit the loop. */
export async function openShared() {
  const s = decodeShare(location.search) ?? decodeShare(location.hash);
  if (!s) return;
  window.history.replaceState(null, "", location.pathname);
  setStart(s.start); // no name in the link: the label shows the coordinates
  setDistanceKm(s.km);
  setClimbRaw(s.climb);
  setStrictnessRaw(s.strictness);
  setWeights(sharedWeights(s.weights, DEFAULT_WEIGHTS));
  setMaxSacRaw(s.maxSac);
  setPenaltiesRaw(s.penalties);
  setTlmModeRaw(s.tlm);
  setZonesRaw(s.zones);
  setCheckpointsRaw(s.checkpoints);
  // A link with stops is A→B; without, a loop (stored stops stay, hidden).
  setModeRaw(s.stops.length ? "ab" : "loop");
  save({ mode: s.stops.length ? "ab" : "loop" });
  if (s.stops.length) setStops(s.stops.map((p) => ({ ...p, name: null })));
  flush(); // Solid 2.0 batches writes; findRoutes must read the shared values, not the stored ones
  await findRoutes();
  const id = routes()[s.loop]?.id;
  if (!id) return;
  setSelectedId(id);
  flush();
  if (s.wps) await editWaypoints(id, s.wps);
}

/** The served area (union of country boxes) from /api/health; null until it answers. Bounds the map and place search. */
export const [coverage, setCoverage] = createSignal<Bbox | null>(null);
/** Where travel times exist (countries with a timetable), from /api/coverage; null until it answers. */
export const [transitArea, setTransitArea] = createSignal<Area | null>(null);
/** Country codes place search keeps (`coveredCountries` of the health countries); empty until /api/health answers. */
export const [countries, setCountries] = createSignal<string[]>([]);
