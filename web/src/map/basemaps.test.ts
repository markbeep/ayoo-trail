// Run with `node --test web/src/map/basemaps.test.ts`.
import { test } from "node:test";
import assert from "node:assert/strict";
import { overlayChanges } from "./basemaps.ts";

test("overlayChanges: what turned on and off", () => {
  assert.deepEqual(overlayChanges(["relief"], ["relief", "forest"]), [["forest", false]]);
  assert.deepEqual(overlayChanges(["relief", "view"], ["relief"]), [["view", true]]);
  assert.deepEqual(overlayChanges(["relief"], ["relief"]), []);
});
