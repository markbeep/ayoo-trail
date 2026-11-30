/** Which ways a route may use (ADR 0009, 0018): swisstopo's only, or all of OSM. */
export type TlmMode = "swisstopo" | "osm";
export const DEFAULT_TLM: TlmMode = "osm";
/** What the API gets: only "swisstopo" limits the ways. */
export const tlmOnly = (m: TlmMode) => m === "swisstopo";
