// Run with `node --test web/src/map/basemaps.test.ts`.
import { test } from "node:test";
import assert from "node:assert/strict";
import { OVERLAYS, overlayChanges, ROADS_SOURCE, VIEW_SOURCE } from "./basemaps.ts";

test("overlayChanges: what turned on and off", () => {
  assert.deepEqual(overlayChanges(["relief"], ["relief", "forest"]), [["forest", false]]);
  assert.deepEqual(overlayChanges(["relief", "view"], ["relief"]), [["view", true]]);
  assert.deepEqual(overlayChanges(["relief"], ["relief"]), []);
});

test("no Towns overlay", () => assert.ok(!OVERLAYS.some((o) => o.id === "town")));

test("server overlay sources start at zoom 9", () => {
  assert.equal(VIEW_SOURCE.minzoom, 9);
  assert.equal(ROADS_SOURCE.minzoom, 9);
});
