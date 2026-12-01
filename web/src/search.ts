// Place search for the start field: Photon (OSM data), called from the browser (ADR 0022).
import type { LatLon } from "./routes/types";

/** `area` is the city, else county, else state. */
export interface Place { name: string; kind: string; area: string | null; pos: LatLon }
export interface Bbox { min_lat: number; min_lon: number; max_lat: number; max_lon: number }

const URL_BASE = "https://photon.komoot.io/api/";
/** Photon only serves these languages. */
const LANGS = ["de", "en", "fr", "it"];

interface PhotonFeature { geometry: { coordinates: number[] }; properties: Record<string, string | undefined> }

export function toPlace(f: PhotonFeature): Place {
  const p = f.properties;
  const k = typeof p.osm_value === "string" ? p.osm_value : "place";
  return {
    name: p.name ?? "",
    kind: k.charAt(0).toUpperCase() + k.slice(1).replaceAll("_", " "),
    area: p.city ?? p.county ?? p.state ?? null,
    pos: { lat: f.geometry.coordinates[1]!, lon: f.geometry.coordinates[0]! },
  };
}

export async function searchPlaces(text: string, signal?: AbortSignal, bbox?: Bbox | null): Promise<Place[]> {
  const q = new URLSearchParams({ q: text, limit: "6" });
  if (bbox) q.set("bbox", [bbox.min_lon, bbox.min_lat, bbox.max_lon, bbox.max_lat].join(","));
  const lang = globalThis.navigator?.language?.slice(0, 2);
  if (lang && LANGS.includes(lang)) q.set("lang", lang);
  const res = await fetch(`${URL_BASE}?${q}`, { signal });
  if (!res.ok) throw new Error(`search failed (${res.status})`);
  const body = (await res.json()) as { features?: PhotonFeature[] };
  return (body.features ?? []).map(toPlace).filter((p) => p.name && Number.isFinite(p.pos.lat) && Number.isFinite(p.pos.lon));
}
