// A→B route distance presets (ADR 0015). Pure: no state imports, so `node --test` can run it.
export const MAX_STOPS = 8;
const MAX_KM = 80;

// Round off float noise first so 8.4 doesn't become 8.5.
const ceil1 = (d: number) => Math.ceil(Math.round(d * 10 * 1e9) / 1e9) / 10;
const round05 = (d: number) => Math.round(d * 2) / 2;

/** Direct distance (at least 0.5 km), then ×1.25 and ×1.5 detours; never below the previous, deduped, capped at 80 km. */
export function abPresets(directKm: number): number[] {
  const a = minKm(directKm);
  const b = Math.max(a, round05(directKm * 1.25));
  const c = Math.max(b, round05(directKm * 1.5));
  return [...new Set([a, b, c])].filter((v) => v <= MAX_KM);
}

/** Smallest distance the slider allows: loops 3 km, A→B the direct distance (server floor 500 m). */
export const minKm = (directKm: number | null): number => (directKm === null ? 3 : Math.max(0.5, ceil1(directKm)));

/** Stop reorder: the item at `from` moves to `to`; an index out of range changes nothing. */
export function moveItem<T>(list: readonly T[], from: number, to: number): T[] {
  if (from < 0 || to < 0 || from >= list.length || to >= list.length) return [...list];
  const out = [...list];
  out.splice(to, 0, ...out.splice(from, 1));
  return out;
}

/** Stops from localStorage, which may hold anything. */
export function loadStops(v: unknown): { lat: number; lon: number; name: string | null }[] {
  if (!Array.isArray(v)) return [];
  const ok = (x: unknown, lim: number) => typeof x === "number" && Number.isFinite(x) && Math.abs(x) <= lim;
  return v
    .filter((s) => ok(s?.lat, 90) && ok(s?.lon, 180))
    .slice(0, MAX_STOPS)
    .map((s) => ({ lat: s.lat, lon: s.lon, name: typeof s.name === "string" ? s.name : null }));
}

/** /api/route's waypoint numbers as the station list names them: the start, stop 1..n-2, the finish. */
export function directMessage(msg: string, n: number): string {
  if (msg === "no path between waypoints") return "A stop can't be reached from the start.";
  return msg.replace(/waypoint (\d+)/, (_, k) => (k === "1" ? "the start" : Number(k) === n ? "the finish" : `stop ${Number(k) - 1}`));
}
