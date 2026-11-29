/** Which ways a route may use (ADR 0009): swisstopo's only, swisstopo preferred ("mark"), or all of OSM (cost view). */
export type TlmMode = "swisstopo" | "mark" | "osm";
export const DEFAULT_TLM: TlmMode = "mark";
/** What the API gets: only "swisstopo" limits the ways. */
export const tlmOnly = (m: TlmMode) => m === "swisstopo";
/** Cost view shows the OSM weights, so it swaps "mark" for "osm" (same routing). */
export const withCostView = (mode: TlmMode, on: boolean): TlmMode => (on && mode === "mark" ? "osm" : mode);
export const costViewFor = (mode: TlmMode, costOn: boolean) => (mode === "mark" ? false : costOn);
