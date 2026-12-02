import type { LatLon, Penalties, Route, Weights } from "./routes/types";
import { zoneMode, type Zone } from "./routes/zones.ts";
import type { Stop, TravelOrigin } from "./routes/travel";
import type { Coverage } from "./map/coverage";

export interface Health {
  status: string;
  graph_date: string | null;
  bbox: { min_lat: number; min_lon: number; max_lat: number; max_lon: number } | null;
  /** The server has 360° view scores (ADR 0136). */
  view: boolean;
  countries: { code: string; bbox: { min_lat: number; min_lon: number; max_lat: number; max_lon: number }; osm_date: string; view: boolean }[];
}

export class ApiError extends Error {}

export function isAbortError(e: unknown): boolean {
  return typeof e === "object" && e !== null && "name" in e && (e as { name: unknown }).name === "AbortError";
}

async function call<T>(path: string, init?: RequestInit): Promise<T> {
  const res = await fetch(path, init);
  const body = await res.json().catch(() => null);
  if (!res.ok) throw new ApiError(body?.error ?? res.statusText);
  return body as T;
}

export const getHealth = (signal?: AbortSignal) => call<Health>("/api/health", signal ? { signal } : undefined);

/** Each country's border, for dimming the map outside them. */
export const getCoverage = () => call<Coverage>("/api/coverage");

/** Zones as server exclusions (ADR 0126, 0133). */
const exclude = (zones: readonly Zone[]) => zones.map((z) => ({ lat: z.lat, lon: z.lon, radius_m: z.radius_m, mode: zoneMode(z) }));

/** `climb_target_m` adds the Elevation bar and counts it in the score (ADR 0099). */
export const routeVia = (
  waypoints: LatLon[], weights: Weights, max_sac: number, climb_target_m: number | null, zones: readonly Zone[], penalties: Penalties,
  tlm_only: boolean, signal?: AbortSignal, keep?: ([number, number][] | null)[],
) =>
  call<Route>("/api/route", {
    method: "POST",
    headers: { "content-type": "application/json" },
    body: JSON.stringify({ waypoints, profile: { weights, max_sac, tlm_only, exclude: exclude(zones), ...penalties }, climb_target_m, ...(keep && { keep }) }),
    signal,
  });

/** `target_m: null` asks for as much climb as possible (ADR 0088). */
export interface ClimbGoal { target_m: number | null; strictness: number }

export const generate = (
  start: LatLon, distance_m: number, climb: ClimbGoal | null, weights: Weights, max_sac: number, zones: readonly Zone[], penalties: Penalties,
  tlm_only: boolean, stops: LatLon[], signal?: AbortSignal,
) =>
  call<{ routes: Route[] }>("/api/generate", {
    method: "POST",
    headers: { "content-type": "application/json" },
    body: JSON.stringify({
      start, distance_m, climb, profile: { weights, max_sac, tlm_only, exclude: exclude(zones), ...penalties },
      ...(stops.length ? { stops } : {}), // A→B (ADR 0014); none = a loop
    }),
    signal,
  }).then((r) => r.routes);

/** Per travel origin, the places it reaches within its budget (ADR 0005). */
export const travel = (origins: readonly TravelOrigin[], signal?: AbortSignal) =>
  call<{ origins: Stop[][] }>("/api/travel", {
    method: "POST",
    headers: { "content-type": "application/json" },
    body: JSON.stringify({ origins }),
    signal,
  });
