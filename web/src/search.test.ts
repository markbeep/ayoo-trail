// Run with `node --test web/src/search.test.ts`.
import { test } from "node:test";
import assert from "node:assert/strict";
import { searchPlaces, toPlace } from "./search.ts";

const f = (properties: Record<string, string | undefined>) => ({ geometry: { coordinates: [8.004, 47.874] }, properties });

test("a Photon feature becomes a place; area falls back to the state", () => {
  assert.deepEqual(
    toPlace(f({ name: "Feldberg", osm_value: "peak", city: undefined, state: "Baden-Württemberg", country: "Deutschland" })),
    { name: "Feldberg", kind: "Peak", area: "Baden-Württemberg", pos: { lat: 47.874, lon: 8.004 } },
  );
});

test("the city is the area when there is one", () => {
  assert.equal(toPlace(f({ name: "Uetliberg", osm_value: "peak", city: "Zürich", state: "Zürich" })).area, "Zürich");
});

test("the search is bounded to the coverage box", async () => {
  let url = "";
  globalThis.fetch = (async (u: string) => { url = u; return { ok: true, json: async () => ({ features: [] }) }; }) as unknown as typeof fetch;
  await searchPlaces("x", undefined, { min_lat: 45, min_lon: 5, max_lat: 55, max_lon: 15 });
  assert.match(url, /^https:\/\/photon\.komoot\.io\/api\/\?/);
  assert.match(url, /bbox=5%2C45%2C15%2C55/);
  assert.match(url, /limit=6/);
});
