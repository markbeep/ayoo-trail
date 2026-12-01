// Run with `node --test web/src/requests.test.ts`.
import { test } from "node:test";
import assert from "node:assert/strict";
import {
  createRequestController,
  sameClimb,
  samePenalties,
  sameWeights,
  sameZones,
} from "./requests.ts";
import { nOf, penaltyN, preferOf, repeatOf, tidyN, withN } from "./routes/signed.ts";
import type { Penalties, Route, Weights } from "./routes/types.ts";

const WEIGHTS: Weights = {
  slope: 1, slope_down: 1, uphill: 0, downhill: -1, surface: 1, tech: 1, technical: -1, official: 1, forest: 1, urban: 1, traffic: 1, view: 0,
};
const PENALTIES: Penalties = { repeat: 5, avoid_factor: 5, prefer_factor: 0.5, stem_m: 500, max_overlap: 0.5 };
const PT = { lat: 47.2, lon: 9.1 };
const STOP = { lat: 47.22, lon: 9.12, name: null };

function fakeRoute(id = "loop-0"): Route {
  return {
    id,
    geometry: { type: "LineString", coordinates: [[9.1, 47.2, 500], [9.12, 47.22, 550]] },
    waypoints: [PT, { lat: 47.22, lon: 9.12 }],
    distance_m: 5000,
    climb_m: 100,
    descent_m: 100,
    score: 80,
    official_share: 0.5,
    breakdown: [],
    distance_met: true,
    climb_pressure: 0,
  };
}

function makeHarness() {
  let routes: Route[] = [];
  let selectedId: string | null = null;
  let queryOpen = true;
  let mode: "loop" | "ab" = "loop";
  let start: { lat: number; lon: number } | null = PT;
  let stops: { lat: number; lon: number; name: string | null }[] = [];
  let distanceKm = 15;
  let climb: { preset: "gentle" | "hilly" | "mountain" } | { m: number } | "max" | "off" = { preset: "hilly" };
  let strictness = 0.8;
  let weights: Weights = { ...WEIGHTS };
  let maxSac = 3;
  let tlmMode: "swisstopo" | "osm" = "swisstopo";
  let penalties: Penalties = { ...PENALTIES };
  let zones: { lat: number; lon: number; radius_m: number; kind?: "avoid" | "prefer"; hard?: boolean }[] = [];
  let status: "idle" | "loading" | "error" = "idle";
  let refreshing = false;
  let errorMsg: string | null = null;
  let directM: number | null = null;
  let directError: string | null = null;

  const generateCalls: { signal: AbortSignal; resolve: (r: Route[]) => void; reject: (e: unknown) => void }[] = [];
  const routeCalls: { signal: AbortSignal; resolve: (r: Route) => void; reject: (e: unknown) => void }[] = [];

  const ctl = createRequestController({
    getStart: () => start,
    getStops: () => stops,
    getMode: () => mode,
    getDistanceKm: () => distanceKm,
    setDistanceKm: (v) => { distanceKm = v; },
    getClimb: () => climb,
    setClimbRaw: (c) => { climb = c; },
    getStrictness: () => strictness,
    setStrictnessRaw: (v) => { strictness = v; },
    getWeights: () => weights,
    setWeightsRaw: (w) => { weights = w; },
    getMaxSac: () => maxSac,
    setMaxSacRaw: (v) => { maxSac = v; },
    getTlmMode: () => tlmMode,
    setTlmModeRaw: (m) => { tlmMode = m; },
    getPenalties: () => penalties,
    setPenaltiesRaw: (p) => { penalties = p; },
    getZones: () => zones,
    setZonesRaw: (z) => { zones = [...z]; },
    getRoutes: () => routes,
    setRoutes: (r) => { routes = r; },
    getSelectedId: () => selectedId,
    setSelectedId: (id) => { selectedId = id; },
    getQueryOpen: () => queryOpen,
    setQueryOpen: (v) => { queryOpen = v; },
    setStatus: (s) => { status = s; },
    setRefreshing: (v) => { refreshing = v; },
    setErrorMsg: (m) => { errorMsg = m; },
    setStale: () => {},
    setEditMode: () => {},
    setHistory: () => {},
    setEditError: () => {},
    setPickingStart: () => {},
    setPickingStop: () => {},
    getDirectM: () => directM,
    setDirectM: (v) => { directM = v; },
    setDirectError: (m) => { directError = m; },
    generate: (_start, _dist, _climb, _w, _sac, _z, _p, _tlm, _stops, signal) =>
      new Promise<Route[]>((resolve, reject) => {
        signal.addEventListener("abort", () => reject(new DOMException("Aborted", "AbortError")), { once: true });
        generateCalls.push({ signal, resolve, reject });
      }),
    routeVia: (_wps, _w, _sac, _climbM, _z, _p, _tlm, signal) =>
      new Promise<Route>((resolve, reject) => {
        signal.addEventListener("abort", () => reject(new DOMException("Aborted", "AbortError")), { once: true });
        routeCalls.push({ signal, resolve, reject });
      }),
    reroute: (_r, _wps, _id, signal) =>
      new Promise<Route>((resolve, reject) => {
        signal.addEventListener("abort", () => reject(new DOMException("Aborted", "AbortError")), { once: true });
        routeCalls.push({ signal, resolve, reject });
      }),
  });

  return {
    ctl,
    distanceKm: () => distanceKm,
    generateCalls,
    routeCalls,
    state: () => ({ routes, selectedId, queryOpen, status, refreshing, errorMsg, directM, directError, mode }),
    setModeState: (m: "loop" | "ab") => { mode = m; },
    setStopsState: (s: typeof stops) => { stops = s; },
    setRoutesState: (r: Route[], qOpen = false) => { routes = r; selectedId = r[0]?.id ?? null; queryOpen = qOpen; },
  };
}

test("no-op setting updates do not trigger regenerate", async () => {
  const h = makeHarness();
  h.setRoutesState([fakeRoute()], false);

  h.ctl.setMaxSac(3);
  h.ctl.setClimb({ preset: "hilly" });
  h.ctl.setStrictness(0.8);
  h.ctl.setPenalty("repeat", 5);
  h.ctl.setWeightsFrom({ ...WEIGHTS });
  await new Promise((r) => setTimeout(r, 300));

  assert.equal(h.generateCalls.length, 0);
  assert.equal(h.state().refreshing, false);
});

test("float round-trip through signed helpers stays equal under tidyN", () => {
  for (const row of ["official", "surface", "forest", "urban", "traffic", "view", "uphill", "downhill", "technical"] as const) {
    for (const n of [-50, -6, -1.5, 0, 1.5, 6, 50]) {
      const w = withN(WEIGHTS, row, n);
      assert.equal(tidyN(nOf(w, row)), n);
    }
  }
  for (const n of [1, 2, 6, 15]) {
    assert.equal(tidyN(penaltyN.prefer(preferOf(n))), n);
    assert.equal(tidyN(penaltyN.repeat(repeatOf(n))), n);
  }
  assert.equal(sameClimb({ preset: "hilly" }, { preset: "hilly" }), true);
  assert.equal(sameClimb({ m: 500 }, { m: 500 }), true);
  assert.equal(sameClimb({ preset: "hilly" }, { m: 900 }), false);
  assert.equal(sameWeights(WEIGHTS, { ...WEIGHTS }), true);
  assert.equal(samePenalties(PENALTIES, { ...PENALTIES }), true);
  assert.equal(sameZones([], []), true);
});

test("settingsChanged aborts in-flight generate immediately without flashing error or clearing refreshing", async () => {
  const h = makeHarness();
  h.setRoutesState([fakeRoute()], false);

  const first = h.ctl.findRoutes({ keepOpen: true });
  assert.equal(h.generateCalls.length, 1);
  const firstSignal = h.generateCalls[0]!.signal;
  assert.equal(firstSignal.aborted, false);

  // Change a single setting while the previous request is still in flight.
  h.ctl.setMaxSac(4);
  // Aborted immediately, before the 250ms debounce timer fires!
  assert.equal(firstSignal.aborted, true);
  assert.equal(h.state().refreshing, true);

  await first;
  // AbortError did NOT flash an error or clear refreshing while the next request is pending.
  assert.equal(h.state().status, "idle");
  assert.equal(h.state().errorMsg, null);
  assert.equal(h.state().refreshing, true);

  // After 250ms, exactly one new generate runs.
  await new Promise((r) => setTimeout(r, 290));
  assert.equal(h.generateCalls.length, 2);
  h.generateCalls[1]!.resolve([fakeRoute("loop-new")]);
  await new Promise((r) => setTimeout(r, 0));
  assert.equal(h.state().refreshing, false);
  assert.equal(h.state().routes[0]?.id, "loop-new");
});

test("editQuery immediately aborts in-flight generate and clears refreshing", async () => {
  const h = makeHarness();
  const p = h.ctl.findRoutes();
  assert.equal(h.generateCalls.length, 1);
  const sig = h.generateCalls[0]!.signal;

  h.ctl.editQuery();
  assert.equal(sig.aborted, true);
  assert.equal(h.state().refreshing, false);
  assert.equal(h.state().status, "idle");
  assert.equal(h.state().queryOpen, true);

  await p;
  assert.equal(h.state().errorMsg, null);
  assert.equal(h.state().status, "idle");
});

const sleep = (ms: number) => new Promise((r) => setTimeout(r, ms));

for (const [name, edit, dist] of [
  ["climb", (h: ReturnType<typeof makeHarness>) => h.ctl.setClimb({ m: 500 }), 15],
  ["distance", (h: ReturnType<typeof makeHarness>) => h.ctl.setDistance(20), 20],
] as const) {
  test(`editing ${name} during the first search cancels it`, async () => {
    const h = makeHarness();
    const p = h.ctl.findRoutes();
    const sig = h.generateCalls[0]!.signal;
    edit(h);
    assert.equal(sig.aborted, true);
    assert.equal(h.state().status, "idle");
    assert.equal(h.state().queryOpen, true);
    assert.equal(h.distanceKm(), dist);
    await p;
    assert.equal(h.state().errorMsg, null);
    assert.equal(h.state().status, "idle");
    await sleep(300);
    assert.equal(h.generateCalls.length, 1);
  });
}

test("setDistance with loops shown schedules a refresh", async () => {
  const h = makeHarness();
  h.setRoutesState([fakeRoute()], false);
  h.ctl.setDistance(20);
  await sleep(300);
  assert.equal(h.generateCalls.length, 1);
});

test("setDistance to the same value does nothing", async () => {
  const h = makeHarness();
  h.setRoutesState([fakeRoute()], false);
  h.ctl.setDistance(15);
  await sleep(300);
  assert.equal(h.generateCalls.length, 0);
  assert.equal(h.state().refreshing, false);
});

test("A->B mode does not fire redundant /api/route when routes are shown, and refreshes direct when returning to query card", async () => {
  const h = makeHarness();
  h.setModeState("ab");
  h.setStopsState([STOP]);
  h.setRoutesState([fakeRoute()], false);

  // Changing a preference with routes shown triggers ONLY /api/generate, NOT /api/route.
  h.ctl.setMaxSac(4);
  h.ctl.syncDirect();
  await new Promise((r) => setTimeout(r, 340));

  assert.equal(h.generateCalls.length, 1);
  assert.equal(h.routeCalls.length, 0);
  h.generateCalls[0]!.resolve([fakeRoute()]);
  await new Promise((r) => setTimeout(r, 0));

  // Returning to the query card sets queryOpen=true and refreshes stale directM once.
  h.ctl.editQuery();
  h.ctl.syncDirect();
  await new Promise((r) => setTimeout(r, 340));
  assert.equal(h.routeCalls.length, 1);
  h.routeCalls[0]!.resolve({ ...fakeRoute(), distance_m: 4200 });
  await new Promise((r) => setTimeout(r, 0));
  assert.equal(h.state().directM, 4200);
});
