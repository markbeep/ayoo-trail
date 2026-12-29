import { createEffect, createSignal, onSettled, Show, untrack } from "solid-js";
import { MapMenu, type MenuState } from "./MapMenu";
import { DEV_ROUTE, addWaypoint, devHealth, devWaypoints } from "../dev/routeDebug";
import { MapController } from "../map/controller";
import { overlayChanges } from "../map/basemaps";
import { getCoverage, getHealth } from "../api";
import { setCountries, setCoverage, setTransitArea } from "../state";
import { coveredCountries } from "../search";
import { keepAfter, legSlices, nearestIndex, type ViaEdit } from "../routes/geo";
import type { LatLon } from "../routes/types";
import {
  hoverIndex, selected, setHoverIndex, baseMap, overlays, pickingStart, routes, selectedId, setPickingStart, setSelectedId, setStart, start,
  checkpoints, colorBy, slopeMax, shadeDate, editWaypoints, MAX_WAYPOINTS, refreshing, zones, moveZone, resizeZone,
  origins, moveOrigin, travelReach, travelFocus, refreshTravel, editMode, setEditMode,
  mode, stops, addStop, moveStop, pickingStop, setPickingStop, stopPickIndex,
} from "../state";
import { reachImage, timeTo } from "../routes/travel";
import { loopLabel } from "../routes/copies";
import { narrow } from "../layout";

/** Old legs to keep through a via edit, so the far side of a loop stays put (ADR 0030). */
const keepFor = (r: { geometry: { coordinates: number[][] }; waypoints: LatLon[] }, e: ViaEdit) => keepAfter(legSlices(r.geometry.coordinates, r.waypoints), e);

/** Reads a CSS custom property so map paint colors follow the design tokens. */
function token(name: string): string {
  return getComputedStyle(document.documentElement).getPropertyValue(name).trim();
}

export let mapController: MapController | undefined;

export function MapView(props: { padding: () => { left: number; right: number; top: number; bottom: number } }) {
  let el!: HTMLDivElement;
  let ctl: MapController | undefined;
  const [menu, setMenu] = createSignal<MenuState | null>(null);
  // Travel time per origin at the pointer, or at a tap on touch screens (ADR 0005).
  const [tip, setTip] = createSignal<{ p: LatLon; x: number; y: number } | null>(null);
  // "Not available yet" note over a dimmed country: at the pointer, or at a tap on touch screens.
  const [outside, setOutside] = createSignal<{ x: number; y: number } | null>(null);
  const picking = () => pickingStart() || pickingStop();
  // Stops stay stored but hidden in loop mode (ADR 0015).
  const shownStops = (): LatLon[] => (mode() === "ab" ? stops().map(({ lat, lon }) => ({ lat, lon })) : []);
  const travelOn = () => overlays().includes("travel") && travelReach() !== null;
  const tipLines = () => {
    const r = travelReach(), t = tip();
    if (!r || !t || !overlays().includes("travel")) return null;
    const lines = r.origins.map((o, i) => {
      const s = timeTo(r.stops[i] ?? [], o.minutes, t.p);
      return { n: i + 1, text: s === null ? "over budget" : `${Math.round(s / 60)} min` };
    });
    return { x: t.x, y: t.y, lines };
  };

  // 2.0 forbids creating effects inside onSettled, so they live here, deferred, and
  // onSettled applies their initial values once the controller exists.
  onSettled(() => {
    const c = new MapController(el, untrack(baseMap), untrack(overlays), {
      selected: token("--route-active"),
      candidate: token("--route-candidate"),
      casing: token("--route-casing"),
      start: token("--ink"),
      here: token("--here"),
      shade: token("--map-shade"),
      forest: token("--map-forest"),
      cost: [1, 2, 3, 4, 5].map((i) => token(`--cost-${i}`)),
      tlm: { on: token("--tlm-on"), off: token("--tlm-off") },
      surface: [1, 2, 3, 4, 5, 6, 7, 8, 9].map((i) => token(`--surface-${i}`)),
      unavailable: token("--muted"),
      unavailableEdge: token("--ink"),
      palette: {
        land: token("--map-land"), wood: token("--map-wood"), grass: token("--map-grass"),
        rock: token("--map-rock"), ice: token("--map-ice"), water: token("--map-water"),
        road: token("--map-road"), roadCasing: token("--map-road-casing"), path: token("--map-path"),
        label: token("--map-label"), halo: token("--map-halo"),
      },
    }, {
      onRouteClick: (id) => setSelectedId(id),
      onMapClick: (p, at) => {
        const touch = matchMedia("(hover: none)").matches;
        if (untrack(travelOn) && touch) setTip({ p, ...at });
        else if (touch && !untrack(picking) && ctl?.unavailableAt(at)) setOutside(at);
        else if (pickingStart()) {
          setStart(p);
          setPickingStart(false);
        } else if (pickingStop()) {
          const i = stopPickIndex();
          if (i === null) addStop(p); else moveStop(i, p);
          setPickingStop(false);
        } else if (DEV_ROUTE) addWaypoint(p);
        else void ctl?.showInfo(p);
      },
      onContextMenu: (p, at, hit) => setMenu({ p, x: at.x, y: at.y, ...hit }),
      onZoneMove: moveZone,
      onZoneResize: resizeZone,
      onOriginMove: moveOrigin,
      onStopMove: moveStop,
      onPointer: (p, at) => {
        setTip(p && untrack(travelOn) ? { p, ...at } : null);
        setOutside(p && ctl?.unavailableAt(at) ? at : null);
      },
      onMoveStart: () => { setMenu(null); setTip(null); setOutside(null); },
      onWaypointMove: (i, p) => {
        const r = untrack(selected);
        if (r) void editWaypoints(r.id, r.waypoints.map((w, j) => (j === i ? p : w)), keepFor(r, { move: i }));
      },
      onWaypointInsert: (leg, p) => {
        const r = untrack(selected);
        if (r && !untrack(picking) && r.waypoints.length < MAX_WAYPOINTS) void editWaypoints(r.id, [...r.waypoints.slice(0, leg + 1), p, ...r.waypoints.slice(leg + 1)], keepFor(r, { insert: leg }));
      },
      onWaypointRemove: (i) => {
        const r = untrack(selected);
        // A loop keeps the start, the finish and one point to turn at; A→B only its two ends.
        if (r && r.waypoints.length > (untrack(mode) === "ab" ? 2 : 3)) void editWaypoints(r.id, r.waypoints.filter((_, j) => j !== i), keepFor(r, { remove: i }));
      },
      onRouteHover: (p) => {
        const r = untrack(selected);
        setHoverIndex(p && r ? nearestIndex(r.geometry.coordinates, p.lon, p.lat) : null);
      },
    });
    ctl = mapController = c;
    void c.setColoring(untrack(colorBy));
    void c.setSlopeMax(untrack(slopeMax));
    void c.setShadeDate(untrack(shadeDate));
    const s0 = untrack(start);
    // No default start (ADR 0147): show the whole graph until one is picked.
    if (s0) c.flyTo(s0, 12);
    void getHealth().then((h) => {
      setCoverage(h.bbox);
      setCountries(coveredCountries(h.countries.map((c) => c.code)));
      if (!h.bbox) return;
      c.setCoverage(h.bbox);
      if (!s0) c.fitBounds(h.bbox, props.padding());
    }).catch(() => {});
    void getCoverage().then((cov) => {
      const area = (kind: string) => cov.features.find((f) => f.properties.kind === kind);
      const routing = area("routing"), transit = area("transit");
      if (routing) void c.setUnavailable(routing);
      setTransitArea(transit ?? null);
    }).catch(() => {});
    if (DEV_ROUTE) {
      void devHealth().then((b) => b && c.fitBounds(b, props.padding()));
      void c.setWaypoints(untrack(devWaypoints));
    }
    void c.setStart(untrack(start));
    void c.setZones(untrack(zones));
    void c.setCheckpoints(untrack(checkpoints));
    void c.setOrigins(untrack(origins));
    void c.setStops(untrack(shownStops));
    refreshTravel(); // stored origins with the overlay on
    el.classList.toggle("picking", untrack(picking));
    return () => c.destroy();
  });

  if (DEV_ROUTE) createEffect(devWaypoints, (w) => void ctl?.setWaypoints(w), { defer: true });
  createEffect(baseMap, (id) => ctl?.setBaseMap(id), { defer: true });
  // A deferred effect gets no `prev` on its first run: diff against what the map was built with.
  let shown = untrack(overlays);
  createEffect(overlays, (on) => {
    for (const [id, vis] of overlayChanges(on, shown)) ctl?.setOverlay(id, vis);
    shown = on;
  }, { defer: true });
  createEffect(start, (p) => void ctl?.setStart(p), { defer: true });
  createEffect(zones, (z) => void ctl?.setZones(z), { defer: true });
  createEffect(checkpoints, (c) => void ctl?.setCheckpoints(c), { defer: true });
  createEffect(origins, (o) => void ctl?.setOrigins(o), { defer: true });
  createEffect(shownStops, (s) => void ctl?.setStops(s), { defer: true });
  createEffect(() => ({ r: travelReach(), f: travelFocus() }), ({ r, f }) => {
    if (!r) return void ctl?.setTravel(null);
    // A hovered list row shows only that origin's reach.
    const only = f !== null && r.stops[f] && r.origins[f] ? f : null;
    void ctl?.setTravel(only === null
      ? reachImage(r.stops, r.origins.map((o) => o.minutes))
      : reachImage([r.stops[only]!], [r.origins[only]!.minutes]));
  }, { defer: true });
  createEffect(routes, (rs) => {
    const id = untrack(selectedId);
    void ctl?.setRoutes(rs, id);
    // Edits and live refreshes keep the view where the user is working.
    if (id && !DEV_ROUTE && !untrack(refreshing)) ctl?.fitRoute(id, untrack(props.padding));
  }, { defer: true });
  createEffect(selectedId, (id) => {
    void ctl?.select(id);
    if (id && !DEV_ROUTE) ctl?.fitRoute(id, untrack(props.padding));
  }, { defer: true });
  createEffect(() => {
    const i = hoverIndex(), c = selected()?.geometry.coordinates[i ?? -1];
    return c ? { lon: c[0], lat: c[1] } : null;
  }, (p) => void ctl?.setHover(p), { defer: true });
  createEffect(selectedId, () => { setHoverIndex(null); }, { defer: true });
  if (!DEV_ROUTE) createEffect(() => selected()?.waypoints ?? ([] as LatLon[]), (w) => void ctl?.setHandles(w), { defer: true });
  if (!DEV_ROUTE) createEffect(editMode, (on) => void ctl?.setEditMode(on), { defer: true });
  createEffect(selectedId, (id) => { if (id === null) setEditMode(false); }, { defer: true });
  onSettled(() => {
    const esc = (e: KeyboardEvent) => {
      const t = e.target as HTMLElement | null;
      if (e.key === "Escape" && editMode() && !menu() && !t?.closest("input, textarea, select")) setEditMode(false);
    };
    document.addEventListener("keydown", esc);
    return () => document.removeEventListener("keydown", esc);
  });
  createEffect(colorBy, (by) => void ctl?.setColoring(by), { defer: true });
  createEffect(slopeMax, (d) => void ctl?.setSlopeMax(d), { defer: true });
  createEffect(shadeDate, (d) => void ctl?.setShadeDate(d), { defer: true });
  createEffect(picking, (p) => { el.classList.toggle("picking", p); }, { defer: true });

  return (
    <>
      <div ref={el} class="map" role="region" aria-label="Map" />
      <Show when={tipLines()}>
        {(t) => (
          <div class="travel-tip" role="status" style={{ left: `${t().x}px`, top: `${t().y}px` }}>
            {t().lines.map((l) => <div><span class="travel-n">{l.n}</span> {l.text}</div>)}
          </div>
        )}
      </Show>
      <Show when={!tipLines() && outside()}>
        {(o) => <div class="travel-tip" role="status" style={{ left: `${o().x}px`, top: `${o().y}px` }}>Trail finding isn't available here yet</div>}
      </Show>
      {/* On the map, so Done stays reachable with the sheet at peek (ADR 0032). */}
      <Show when={editMode() && selected()}>
        {(r) => (
          <div class="edit-bar">
            <span>Editing <strong>{(() => { const l = loopLabel(routes(), r(), mode() === "ab"); return l.name + l.star; })()}</strong> · {narrow()
              ? "Tap the line to add a point, drag a point to move it, tap it to remove it."
              : "Click the line to add a point, drag a point to move it, click it to remove it."}</span>
            <button onClick={() => setEditMode(false)}>Done</button>
          </div>
        )}
      </Show>
      <Show when={menu()}>{(m) => <MapMenu menu={m()} onClose={() => setMenu(null)} />}</Show>
    </>
  );
}
