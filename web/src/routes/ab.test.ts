// Run with `node --test web/src/routes/ab.test.ts` (Node strips the types).
import { test } from "node:test";
import assert from "node:assert/strict";
import { abPresets, directMessage, loadStops, MAX_STOPS, minKm, moveItem } from "./ab.ts";

test("presets: direct, ×1.25, ×1.5", () => assert.deepEqual(abPresets(8.32), [8.4, 10.5, 12.5]));
test("presets dedupe", () => assert.deepEqual(abPresets(1.0), [1, 1.5]));
test("presets drop above 80", () => assert.deepEqual(abPresets(60), [60, 75]));
test("presets: float noise doesn't round up", () => assert.equal(abPresets(8.4)[0], 8.4));
test("min km", () => { assert.equal(minKm(null), 3); assert.equal(minKm(0.21), 0.5); assert.equal(minKm(8.32), 8.4); });
test("move item", () => {
  assert.deepEqual(moveItem(["a", "b", "c"], 0, 2), ["b", "c", "a"]);
  assert.deepEqual(moveItem(["a", "b", "c"], 2, 0), ["c", "a", "b"]);
  assert.deepEqual(moveItem(["a", "b"], 0, 5), ["a", "b"]);
});
test("load stops: drops junk, keeps names, caps", () => {
  assert.deepEqual(loadStops(undefined), []);
  assert.deepEqual(loadStops("nope"), []);
  assert.deepEqual(loadStops([{ lat: 47, lon: 8, name: "A" }, { lat: 91, lon: 8 }, { lat: NaN, lon: 8 }, { lat: "47", lon: 8 }, null, { lat: 46, lon: 7, name: 3 }]),
    [{ lat: 47, lon: 8, name: "A" }, { lat: 46, lon: 7, name: null }]);
  assert.equal(loadStops(Array.from({ length: 12 }, () => ({ lat: 1, lon: 1 }))).length, MAX_STOPS);
});
test("presets never below 0.5 km", () => {
  assert.deepEqual(abPresets(0), [0.5]);
  assert.deepEqual(abPresets(0.01), [0.5]);
  assert.deepEqual(abPresets(0.35), [0.5]);
});
test("direct-distance errors name the station list's points", () => {
  // Start + 2 stops + finish: waypoints 1..4.
  assert.equal(directMessage("no trail near waypoint 1", 4), "no trail near the start");
  assert.equal(directMessage("waypoint 2 is blocked", 4), "stop 1 is blocked");
  assert.equal(directMessage("no trail near waypoint 3", 4), "no trail near stop 2");
  assert.equal(directMessage("no trail near waypoint 4", 4), "no trail near the finish");
  assert.equal(directMessage("no path between waypoints", 4), "A stop can't be reached from the start.");
  assert.equal(directMessage("invalid coordinates", 4), "invalid coordinates");
});
