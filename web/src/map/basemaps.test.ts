// Run with `node --test web/src/map/basemaps.test.ts`.
import { test } from "node:test";
import assert from "node:assert/strict";
import { overlayChanges, ROADS_SOURCE, TOWN_SOURCE, VIEW_SOURCE } from "./basemaps.ts";

test("overlayChanges: what turned on and off", () => {
  assert.deepEqual(overlayChanges(["relief"], ["relief", "forest"]), [["forest", false]]);
  assert.deepEqual(overlayChanges(["relief", "view"], ["relief"]), [["view", true]]);
  assert.deepEqual(overlayChanges(["relief"], ["relief"]), []);
});

test("server overlay sources start at zoom 9", () => {
  assert.equal(VIEW_SOURCE.minzoom, 9);
  assert.equal(TOWN_SOURCE.minzoom, 9);
  assert.equal(ROADS_SOURCE.minzoom, 9);
});
