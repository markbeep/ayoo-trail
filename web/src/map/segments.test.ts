// Run with `node --test web/src/map/segments.test.ts`.
import { test } from "node:test";
import assert from "node:assert/strict";
import { costBucket, gradientStops, grades, segmentColors, segmentLabel, type SegmentPalette } from "./segments.ts";
import type { Route } from "../routes/types.ts";

const D_LON = 100 / 111320; // ~100 m on the equator
const line = (zs: number[]): [number, number, number][] => zs.map((z, i) => [i * D_LON, 0, z]);
const route = (zs: number[], extra: Partial<Route> = {}) =>
  ({ geometry: { type: "LineString", coordinates: line(zs) }, cost_per_m: [], terms: [], ...extra }) as unknown as Route;
const p: SegmentPalette = {
  ramp: ["r0", "r1", "r2", "r3", "r4"],
  surface: ["s0", "s1", "s2", "s3", "s4", "s5", "s6", "s7", "s8"],
  tlm: { on: "on", off: "off" },
};

test("grades: absolute percent grade per vertex", () => {
  for (const g of grades(line([0, 10, 20, 30]))) assert.ok(Math.abs(g - 10) < 0.5, `${g}`);
  for (const g of grades(line([30, 20, 10, 0]))) assert.ok(Math.abs(g - 10) < 0.5, `${g}`);
  assert.deepEqual(grades(line([5, 5, 5])), [0, 0, 0]);
});

test("grades: duplicate vertices stay finite", () => {
  const c = line([0, 10, 20]);
  c.splice(1, 0, c[1]!);
  for (const g of grades(c)) assert.ok(Number.isFinite(g), `${g}`);
});

test("elevation: relative to the route's own range", () => {
  assert.deepEqual(segmentColors(route([100, 150, 200]), "elevation", p), ["r0", "r2", "r4"]);
  assert.deepEqual(segmentColors(route([100, 100, 100]), "elevation", p), ["r0", "r0", "r0"]);
  assert.equal(segmentColors(route([100, 120]), "elevation", p)!.length, 2);
});

test("gradient: 10 % falls in the 8–15 band", () => {
  assert.deepEqual(segmentColors(route([0, 10, 20, 30]), "gradient", p), ["r2", "r2", "r2", "r2"]);
});

test("surface: one color per surface byte, null without data", () => {
  assert.deepEqual(segmentColors(route([0, 0, 0], { surface: [3, 0, 0] }), "surface", p), ["s3", "s0", "s0"]);
  assert.equal(segmentColors(route([0, 0, 0]), "surface", p), null);
});

test("surface 8 is Unpaved, anything above is Unknown", () => {
  assert.deepEqual(segmentColors(route([0, 0, 0], { surface: [8, 9, 7] }), "surface", p), ["s8", "s7", "s7"]);
  assert.equal(segmentLabel(route([0, 0, 0], { surface: [8, 0, 0] }), "surface", 0), "Unpaved");
  assert.equal(segmentLabel(route([0, 0, 0], { surface: [9, 0, 0] }), "surface", 0), "Unknown");
});

test("off, mapped ways and cost", () => {
  assert.equal(segmentColors(route([0, 0, 0]), "off", p), null);
  assert.deepEqual(segmentColors(route([0, 0, 0], { in_tlm: [true, false, false] }), "tlm", p), ["on", "off", "off"]);
  assert.equal(segmentColors(route([0, 0, 0]), "tlm", p), null);
  assert.deepEqual(segmentColors(route([0, 0, 0], { cost_per_m: [0.5, 1.0, 99] }), "cost", p), ["r0", "r1", "r4"]);
  assert.equal(costBucket(99), 4);
});

test("labels", () => {
  assert.equal(segmentLabel(route([0, 0, 0], { surface: [3, 0, 0] }), "surface", 0), "Gravel");
  assert.equal(segmentLabel(route([0, 10, 20, 30]), "gradient", 0), "10 % grade");
  assert.equal(segmentLabel(route([0, 0], { in_tlm: [false, false] }), "tlm", 0), "other OSM way");
  assert.equal(segmentLabel(route([0, 0]), "cost", 0), null);
});

test("gradientStops: hard stops at each color change", () => {
  assert.deepEqual(gradientStops([0, 100, 200, 300], ["a", "a", "b", "b"]),
    [{ offset: 0, color: "a" }, { offset: 2 / 3, color: "a" }, { offset: 2 / 3, color: "b" }, { offset: 1, color: "b" }]);
  assert.deepEqual(gradientStops([0, 100], ["a", "a"]), [{ offset: 0, color: "a" }, { offset: 1, color: "a" }]);
});
