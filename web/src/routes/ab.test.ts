// Run with `node --test web/src/routes/ab.test.ts` (Node strips the types).
import { test } from "node:test";
import assert from "node:assert/strict";
import { abPresets, minKm, moveItem } from "./ab.ts";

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
