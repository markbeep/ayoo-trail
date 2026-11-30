// A→B route distance presets (ADR 0015). Pure: no state imports, so `node --test` can run it.
export const MAX_STOPS = 8;
const MAX_KM = 80;

// Round off float noise first so 8.4 doesn't become 8.5.
const ceil1 = (d: number) => Math.ceil(Math.round(d * 10 * 1e9) / 1e9) / 10;
const round05 = (d: number) => Math.round(d * 2) / 2;

/** Direct distance, then ×1.25 and ×1.5 detours; never below the previous, deduped, capped at 80 km. */
export function abPresets(directKm: number): number[] {
  const a = ceil1(directKm);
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
