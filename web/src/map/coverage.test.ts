// Run with `node --test web/src/map/coverage.test.ts`.
import { test } from "node:test";
import assert from "node:assert/strict";
import { maskOf } from "./coverage.ts";

const square = (x: number, y: number) => [[x, y], [x + 1, y], [x + 1, y + 1], [x, y + 1], [x, y]];

test("the mask is the world with each covered country's outer ring cut out", () => {
  const mask = maskOf({
    type: "FeatureCollection",
    features: [
      { type: "Feature", properties: { code: "aa" }, geometry: { type: "MultiPolygon", coordinates: [[square(7, 46), square(7.2, 46.2)], [square(9, 46)]] } },
      { type: "Feature", properties: { code: "bb" }, geometry: { type: "MultiPolygon", coordinates: [] } },
    ],
  });
  assert.equal(mask.geometry.type, "Polygon");
  const [world, ...holes] = mask.geometry.coordinates;
  assert.deepEqual(world, [[-180, -85], [180, -85], [180, 85], [-180, 85], [-180, -85]]);
  // Only outer rings: an enclave inside a covered country is not dimmed (shortcut in maskOf).
  assert.deepEqual(holes, [square(7, 46), square(9, 46)]);
});

test("no countries masks everything", () => {
  assert.equal(maskOf({ type: "FeatureCollection", features: [] }).geometry.coordinates.length, 1);
});
