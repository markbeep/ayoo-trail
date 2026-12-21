// Route payload, mirroring the API in `src/server.rs`. The server returns this
// shape from `POST /api/generate` and `POST /api/route`.

export interface LatLon {
  lat: number;
  lon: number;
}

/** GeoJSON LineString whose positions are [lon, lat, elevation_m]. */
export interface RouteGeometry {
  type: "LineString";
  coordinates: [number, number, number][];
}

/** Cost weights (ADR 0087): each term is `factor^w`, w in 0–4, 0 ignores it, 1 is the default.
 * `uphill`/`downhill` run −1 gentle … 0 any … +1 steep (ADR 0089). */
/** User-set penalties (ADR 0145), sent in the profile. */
export interface Penalties { repeat: number; avoid_factor: number; prefer_factor: number; stem_m: number; max_overlap: number }

export interface Weights {
  slope: number;
  /** Descent-band strength (ADR 0012); unset follows `slope`. */
  slope_down?: number;
  uphill: number;
  downhill: number;
  surface: number;
  tech: number;
  /** −1 avoid harder grades … 0 any … +1 seek them (ADR 0117). */
  technical: number;
  official: number;
  forest: number;
  urban: number;
  /** Busy roads (ADR 0129). */
  traffic: number;
  /** 360° view (ADR 0136), off by default. */
  view: number;
  /** 0–1, set by the generator per route (ADR 0088); 0 for anything the user asks for. */
  climb_pressure?: number;
}

export type BreakdownKey = "climb" | "official" | "surface" | "slope" | "tech" | "forest" | "urban" | "traffic" | "view";
/** The cost terms; "climb" is the Elevation bar, present only with a climb target (ADR 0099). */
export type TermKey = Exclude<BreakdownKey, "climb">;

/** One term of the score, normalized so 1 is ideal. */
export interface BreakdownItem {
  key: BreakdownKey;
  value: number;
  /** Plain-language fact about this route, e.g. "0.8 km of steep downhill". */
  detail: string;
}

export interface Route {
  id: string;
  geometry: RouteGeometry;
  waypoints: LatLon[];
  distance_m: number;
  climb_m: number;
  descent_m: number;
  /** 0–100, how close the route gets to the best the weights allow (ADR 0120). */
  score: number;
  /** Share of distance on the official hiking network, 0–1. */
  official_share: number;
  breakdown: BreakdownItem[];
  distance_met: boolean;
  /** Climb pressure this route was generated with; drag edits re-route with it. */
  climb_pressure: number;
  /** Cost per meter at each coordinate (the step leaving it). */
  cost_per_m: number[];
  in_tlm?: boolean[];
  /** `Surface` byte (0 asphalt … 6 rock, 7 unknown, 8 unpaved) of the step leaving each coordinate (ADR 0018). */
  surface?: number[];
  /** From coordinate `i` on, each term relative to its best possible value (1 = ideal), ADR 0097. */
  terms: ({ i: number } & Record<TermKey, number>)[];
  graph_date: string | null;
  /** Set on an edited copy (ADR 0137): the id of the generated loop it was made from. */
  copyOf?: string;
}

/** A named GPX checkpoint the user placed on the route (ADR 0134). */
export interface Checkpoint { lat: number; lon: number; name: string }
