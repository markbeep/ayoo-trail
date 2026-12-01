// Run with `node --test web/src/search.test.ts`.
import { test } from "node:test";
import assert from "node:assert/strict";
import { coveredCountries, searchPlaces, toPlace } from "./search.ts";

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

test("covered countries are the two-letter shards, plus LI with CH", () => {
  assert.deepEqual(coveredCountries(["ch", "de", "demo"]), ["CH", "DE", "LI"]);
  assert.deepEqual(coveredCountries(["de"]), ["DE"]);
  assert.deepEqual(coveredCountries(["demo"]), []);
});

test("results outside the covered countries are dropped", async () => {
  const feat = (name: string, countrycode?: string) => ({ geometry: { coordinates: [11.4, 47.3] }, properties: { name, countrycode } });
  const features = [feat("Innsbruck", "AT"), feat("Freiburg", "DE"), feat("Vaduz", "LI"), feat("Basel", "ch"), feat("Nowhere")];
  globalThis.fetch = (async () => ({ ok: true, json: async () => ({ features }) })) as unknown as typeof fetch;
  const names = async (cc: string[]) => (await searchPlaces("x", undefined, null, cc)).map((p) => p.name);
  assert.deepEqual(await names(["CH", "DE", "LI"]), ["Freiburg", "Vaduz", "Basel"]);
  assert.deepEqual(await names([]), ["Innsbruck", "Freiburg", "Vaduz", "Basel", "Nowhere"]);
});
