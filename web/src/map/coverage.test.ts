// Run with `node --test web/src/map/coverage.test.ts`.
import { test } from "node:test";
import assert from "node:assert/strict";
import { inside, maskOf } from "./coverage.ts";

const square = (x: number, y: number, d = 1) => [[x, y], [x + d, y], [x + d, y + d], [x, y + d], [x, y]];
const WORLD = [[-180, -85], [180, -85], [180, 85], [-180, 85], [-180, -85]];

test("the mask is the world minus the covered area, plus the area's own holes", () => {
  const mask = maskOf({
    type: "Feature",
    properties: { kind: "routing" },
    geometry: { type: "MultiPolygon", coordinates: [[square(7, 46), square(7.4, 46.4, 0.2)], [square(9, 46)]] },
  });
  assert.equal(mask.geometry.type, "MultiPolygon");
  const [world, ...enclaves] = mask.geometry.coordinates;
  assert.deepEqual(world, [WORLD, square(7, 46), square(9, 46)]);
  // An uncovered enclave inside the covered area is dimmed too.
  assert.deepEqual(enclaves, [[square(7.4, 46.4, 0.2)]]);
});

test("no coverage masks everything", () => {
  const mask = maskOf({ type: "Feature", properties: { kind: "routing" }, geometry: { type: "MultiPolygon", coordinates: [] } });
  assert.deepEqual(mask.geometry.coordinates, [[WORLD]]);
});

test("inside: in a polygon, not in its hole, not elsewhere", () => {
  const area = {
    type: "Feature" as const,
    properties: { kind: "transit" as const },
    geometry: { type: "MultiPolygon" as const, coordinates: [[square(7, 46), square(7.4, 46.4, 0.2)], [square(9, 46)]] },
  };
  assert.equal(inside({ lat: 46.2, lon: 7.2 }, area), true);
  assert.equal(inside({ lat: 46.5, lon: 7.5 }, area), false, "in the hole");
  assert.equal(inside({ lat: 46.5, lon: 9.5 }, area), true, "second polygon");
  assert.equal(inside({ lat: 46.5, lon: 8.5 }, area), false, "between them");
  assert.equal(inside({ lat: 46.5, lon: 8.5 }, null), false, "no area yet");
});
