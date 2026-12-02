// Pure request cancellation, debouncing, and setting equality guards (testable under `node --test`).
import { ApiError, isAbortError, type ClimbGoal } from "./api.ts";
import { abPresets, directMessage, minKm } from "./routes/ab.ts";
import { mergeCopies } from "./routes/copies.ts";
import { tlmOnly, type TlmMode } from "./routes/tlm.ts";
import type { LatLon, Penalties, Route, Weights } from "./routes/types";
import type { Zone } from "./routes/zones.ts";

export type ClimbLike = { preset: "gentle" | "hilly" | "mountain" } | { m: number } | "max" | "off";

export const HILLINESS_M_PER_KM: Record<"gentle" | "hilly" | "mountain", number> = {
  gentle: 30,
  hilly: 60,
  mountain: 90,
};

export function sameClimb(a: ClimbLike, b: ClimbLike): boolean {
  if (typeof a === "string" || typeof b === "string") return a === b;
  if ("preset" in a && "preset" in b) return a.preset === b.preset;
  if ("m" in a && "m" in b) return a.m === b.m;
  return false;
}

const WEIGHT_KEYS: (keyof Weights)[] = [
  "slope", "slope_down", "uphill", "downhill", "surface", "tech", "technical",
  "official", "forest", "urban", "traffic", "view", "climb_pressure",
];

export function sameWeights(a: Weights, b: Weights): boolean {
  return WEIGHT_KEYS.every((k) => a[k] === b[k]);
}

const PENALTY_KEYS: (keyof Penalties)[] = ["repeat", "avoid_factor", "prefer_factor", "stem_m", "max_overlap"];

export function samePenalties(a: Penalties, b: Penalties): boolean {
  return PENALTY_KEYS.every((k) => a[k] === b[k]);
}

export function sameZones(a: readonly Zone[], b: readonly Zone[]): boolean {
  if (a.length !== b.length) return false;
  return a.every((z, i) => {
    const o = b[i]!;
    return z.lat === o.lat && z.lon === o.lon && z.radius_m === o.radius_m && z.kind === o.kind && Boolean(z.hard) === Boolean(o.hard);
  });
}

/** Coordinates one debounced/in-flight request stream with immediate AbortController cancellation. */
export class RequestSlot {
  private timer: ReturnType<typeof setTimeout> | undefined;
  private ctl: AbortController | null = null;
  private seq = 0;

  abort(): number {
    clearTimeout(this.timer);
    this.timer = undefined;
    this.ctl?.abort();
    this.ctl = null;
    return ++this.seq;
  }

  get active(): boolean {
    return this.timer !== undefined || this.ctl !== null;
  }

  schedule(delayMs: number, fn: () => void): void {
    this.abort();
    this.timer = setTimeout(() => {
      this.timer = undefined;
      fn();
    }, delayMs);
  }

  start(): { signal: AbortSignal; isCurrent: () => boolean; done: () => void } {
    const mine = this.abort();
    const ctl = (this.ctl = new AbortController());
    return {
      signal: ctl.signal,
      isCurrent: () => this.seq === mine && !ctl.signal.aborted,
      done: () => { if (this.ctl === ctl) this.ctl = null; },
    };
  }
}

export interface RequestDeps {
  getStart: () => LatLon | null;
  getStops: () => readonly (LatLon & { name: string | null })[];
  getMode: () => "loop" | "ab";
  getDistanceKm: () => number;
  setDistanceKm: (v: number) => void;
  getClimb: () => ClimbLike;
  setClimbRaw: (c: ClimbLike) => void;
  getStrictness: () => number;
  setStrictnessRaw: (v: number) => void;
  getWeights: () => Weights;
  setWeightsRaw: (w: Weights) => void;
  getMaxSac: () => number;
  setMaxSacRaw: (v: number) => void;
  getTlmMode: () => TlmMode;
  setTlmModeRaw: (m: TlmMode) => void;
  getPenalties: () => Penalties;
  setPenaltiesRaw: (p: Penalties) => void;
  getZones: () => readonly Zone[];
  setZonesRaw: (z: readonly Zone[]) => void;
  saveZones?: (z: readonly Zone[]) => void;
  getRoutes: () => Route[];
  setRoutes: (r: Route[]) => void;
  getSelectedId: () => string | null;
  setSelectedId: (id: string | null) => void;
  getQueryOpen: () => boolean;
  setQueryOpen: (v: boolean) => void;
  setStatus: (s: "idle" | "loading" | "error") => void;
  setRefreshing: (v: boolean) => void;
  setErrorMsg: (m: string | null) => void;
  setStale: (v: boolean) => void;
  setEditMode: (v: boolean) => void;
  setHistory: (h: Record<string, Route[]>) => void;
  setEditError: (m: string | null) => void;
  setPickingStart: (v: boolean) => void;
  setPickingStop: (v: boolean) => void;
  getDirectM: () => number | null;
  setDirectM: (v: number | null) => void;
  setDirectError: (m: string | null) => void;
  generate: (
    start: LatLon, distance_m: number, climb: ClimbGoal | null, weights: Weights, max_sac: number,
    zones: readonly Zone[], penalties: Penalties, tlm_only: boolean, stops: LatLon[], signal: AbortSignal,
  ) => Promise<Route[]>;
  routeVia: (
    waypoints: LatLon[], weights: Weights, max_sac: number, climb_target_m: number | null,
    zones: readonly Zone[], penalties: Penalties, tlm_only: boolean, signal: AbortSignal,
  ) => Promise<Route>;
  reroute: (r: Route, wps: LatLon[], id: string, signal: AbortSignal) => Promise<Route>;
}

export function createRequestController(deps: RequestDeps) {
  const findSlot = new RequestSlot();
  const directSlot = new RequestSlot();
  const editSlot = new RequestSlot();
  let snapToDirect = false;
  let lastDirectKey: string | null = null;

  const directTooFar = () => {
    const d = deps.getDirectM();
    return d !== null && abPresets(d / 1000).length === 0;
  };

  const climbTargetM = (): number | null => {
    const c = deps.getClimb();
    if (c === "max" || c === "off") return null;
    return "preset" in c ? HILLINESS_M_PER_KM[c.preset] * deps.getDistanceKm() : c.m;
  };

  const climbGoal = (): ClimbGoal | null =>
    deps.getClimb() === "off" ? null : { target_m: climbTargetM(), strictness: deps.getStrictness() };

  const directKey = (from: LatLon, via: readonly LatLon[]) =>
    JSON.stringify([
      from, via.map(({ lat, lon }) => ({ lat, lon })),
      deps.getWeights(), deps.getMaxSac(), deps.getZones(), deps.getPenalties(), tlmOnly(deps.getTlmMode()),
    ]);

  function clearDirect() {
    directSlot.abort();
    lastDirectKey = null;
    deps.setDirectM(null);
    deps.setDirectError(null);
  }

  function setSnapToDirect(v: boolean) {
    snapToDirect = v;
  }

  function syncDirect() {
    const from = deps.getStart(), via = deps.getStops();
    if (deps.getMode() !== "ab" || !from || via.length === 0) {
      clearDirect();
      return;
    }
    if (!deps.getQueryOpen()) {
      directSlot.abort();
      return;
    }
    const key = directKey(from, via);
    if (deps.getDirectM() !== null && key === lastDirectKey && !directSlot.active) return;
    directSlot.schedule(300, () => {
      const f = deps.getStart(), v = deps.getStops();
      if (!deps.getQueryOpen() || deps.getMode() !== "ab" || !f || v.length === 0) return;
      const wps = [f, ...v.map(({ lat, lon }) => ({ lat, lon }))];
      const fetchedKey = directKey(f, v);
      const { signal, isCurrent, done } = directSlot.start();
      deps.routeVia(wps, deps.getWeights(), deps.getMaxSac(), null, deps.getZones(), deps.getPenalties(), tlmOnly(deps.getTlmMode()), signal).then(
        (r) => {
          done();
          if (!isCurrent()) return;
          lastDirectKey = fetchedKey;
          deps.setDirectM(r.distance_m);
          deps.setDirectError(null);
          const km = r.distance_m / 1000, first = abPresets(km)[0];
          // Too far: leave the distance alone, findRoutes won't run.
          if (first !== undefined && (snapToDirect || deps.getDistanceKm() < minKm(km))) deps.setDistanceKm(first);
          if (first !== undefined) snapToDirect = false;
        },
        (e: unknown) => {
          done();
          if (!isCurrent() || isAbortError(e)) return;
          // The finish next to the start: direct ≈ 0, any distance from 0.5 km will do.
          if (e instanceof ApiError && e.message === "waypoints are too close together") {
            lastDirectKey = fetchedKey;
            deps.setDirectM(0);
            deps.setDirectError(null);
            if (snapToDirect || deps.getDistanceKm() < minKm(0)) deps.setDistanceKm(minKm(0));
            snapToDirect = false;
            return;
          }
          lastDirectKey = null;
          deps.setDirectM(null);
          deps.setDirectError(e instanceof ApiError ? directMessage(e.message, wps.length) : "Couldn't reach the route server.");
        },
      );
    });
  }

  function settingsChanged() {
    if (!deps.getRoutes().length) {
      // ADR 0036: editing during the first search cancels it, no restart.
      if (findSlot.active) {
        findSlot.abort();
        deps.setStatus("idle");
      }
      return;
    }
    deps.setRefreshing(true); // fade the old numbers right away, and abort any stale in-flight generate immediately
    findSlot.schedule(250, () => void findRoutes({ keepOpen: true }));
  }

  function setDistance(km: number) {
    if (km === deps.getDistanceKm()) return;
    deps.setDistanceKm(km);
    settingsChanged();
  }

  function setMaxSac(v: number) {
    if (v === deps.getMaxSac()) return;
    deps.setMaxSacRaw(v);
    settingsChanged();
  }

  function setWeightsFrom(next: Weights) {
    if (sameWeights(deps.getWeights(), next)) return;
    deps.setWeightsRaw(next);
    settingsChanged();
  }

  function setClimb(c: ClimbLike) {
    if (sameClimb(deps.getClimb(), c)) return;
    deps.setClimbRaw(c);
    settingsChanged();
  }

  function setTlmMode(m: TlmMode) {
    if (m === deps.getTlmMode()) return;
    const was = tlmOnly(deps.getTlmMode());
    deps.setTlmModeRaw(m);
    if (was !== tlmOnly(m)) settingsChanged();
  }

  function setPenalty(k: keyof Penalties, v: number) {
    const cur = deps.getPenalties();
    if (cur[k] === v) return;
    deps.setPenaltiesRaw({ ...cur, [k]: v });
    settingsChanged();
  }

  function setStrictness(v: number) {
    if (v === deps.getStrictness()) return;
    deps.setStrictnessRaw(v);
    settingsChanged();
  }

  function setZones(z: readonly Zone[]) {
    if (sameZones(deps.getZones(), z)) return;
    deps.setZonesRaw(z);
    deps.saveZones?.(z);
    settingsChanged();
  }

  function editQuery() {
    findSlot.abort();
    editSlot.abort();
    deps.setRoutes([]);
    deps.setSelectedId(null);
    deps.setEditMode(false);
    deps.setHistory({});
    deps.setEditError(null);
    deps.setStale(false);
    deps.setRefreshing(false);
    deps.setStatus("idle");
    deps.setQueryOpen(true);
  }

  async function findRoutes(opts: { keepOpen?: boolean } = {}) {
    const from = deps.getStart();
    if (!from) return;
    const via = deps.getMode() === "ab" ? deps.getStops().map(({ lat, lon }) => ({ lat, lon })) : [];
    if (deps.getMode() === "ab" && (via.length === 0 || directTooFar())) return;
    const { signal, isCurrent, done } = findSlot.start();
    const slot = Math.max(0, deps.getRoutes().findIndex((r) => r.id === deps.getSelectedId()));
    if (opts.keepOpen) deps.setRefreshing(true);
    else deps.setStatus("loading");
    deps.setErrorMsg(null);
    deps.setPickingStart(false);
    deps.setPickingStop(false);
    try {
      const rs = await deps.generate(
        from, deps.getDistanceKm() * 1000, climbGoal(), deps.getWeights(), deps.getMaxSac(),
        deps.getZones(), deps.getPenalties(), tlmOnly(deps.getTlmMode()), via, signal,
      );
      if (!isCurrent()) return;
      let all = rs;
      if (opts.keepOpen) {
        // Generated loops are re-picked; edited copies keep their points and re-route under the new settings (ADR 0137).
        const copies = await Promise.all(
          deps.getRoutes()
            .filter((x) => x.copyOf)
            .map((c) => deps.reroute(c, c.waypoints, c.id, signal).catch((e) => {
              if (isAbortError(e)) throw e;
              return c;
            })),
        );
        if (!isCurrent()) return;
        all = mergeCopies(rs, copies);
      } else {
        deps.setHistory({});
      }
      done();
      deps.setRoutes(all);
      const keep = opts.keepOpen && all.some((r) => r.id === deps.getSelectedId());
      deps.setSelectedId(keep ? deps.getSelectedId() : (all[opts.keepOpen ? Math.min(slot, all.length - 1) : 0]?.id ?? null));
      deps.setStale(false);
      deps.setStatus("idle");
      if (!opts.keepOpen) deps.setQueryOpen(false);
      if (!editSlot.active) deps.setRefreshing(false);
    } catch (e) {
      done();
      if (!isCurrent() || isAbortError(e)) {
        if (isCurrent()) {
          if (!opts.keepOpen) deps.setStatus("idle");
          if (!findSlot.active && !editSlot.active) deps.setRefreshing(false);
        }
        return;
      }
      deps.setErrorMsg(e instanceof ApiError ? e.message : "Couldn't reach the route server.");
      deps.setStatus("error");
      if (!findSlot.active && !editSlot.active) deps.setRefreshing(false);
    }
  }

  return {
    editSlot,
    findSlot,
    directTooFar,
    climbTargetM,
    climbGoal,
    clearDirect,
    setSnapToDirect,
    syncDirect,
    settingsChanged,
    setDistance,
    setMaxSac,
    setWeightsFrom,
    setClimb,
    setTlmMode,
    setPenalty,
    setStrictness,
    setZones,
    editQuery,
    findRoutes,
  };
}
