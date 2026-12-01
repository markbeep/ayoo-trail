// Run with `node --test web/src/routes/geo.test.ts` (Node strips the types).
import { test } from "node:test";
import assert from "node:assert/strict";
import { keepAfter, legAt, legSlices, nearestIndex, waypointIndices } from "./geo.ts";

// A square loop east, north, west, south: start at [0,0], vias at the far corners.
const coords = [[0, 0], [1, 0], [2, 0], [2, 1], [2, 2], [1, 2], [0, 2], [0, 1], [0, 0]].map(([x, y]) => [x! * 0.01, y! * 0.01]);
const at = (x: number, y: number) => ({ lon: x * 0.01, lat: y * 0.01 });
const wps = [at(0, 0), at(2, 0), at(2, 2), at(0, 0)];

test("waypoints map to increasing coordinate indices, loop ends at the end", () => {
  assert.deepEqual(waypointIndices(coords, wps), [0, 2, 4, 8]);
});

test("a coordinate falls on the leg between the waypoints around it", () => {
  assert.equal(legAt(coords, wps, 1), 0);
  assert.equal(legAt(coords, wps, 3), 1);
  assert.equal(legAt(coords, wps, 6), 2);
  assert.equal(legAt(coords, wps, 8), 2);
});

test("a tap is matched to the nearest coordinate and its leg (ADR 0011)", () => {
  const k = nearestIndex(coords, 0.0201, 0.0099); // beside [2, 1], mid leg 1
  assert.equal(k, 3);
  assert.equal(legAt(coords, wps, k), 1);
});

const s = [[[0, 0], [1, 0]], [[1, 0], [2, 0]], [[2, 0], [0, 0]]] as [number, number][][];
test("keepAfter insert nulls the split leg into two", () => {
  assert.deepEqual(keepAfter(s, { insert: 1 }), [s[0], null, null, s[2]]);
});
test("keepAfter move nulls both legs at the via", () => {
  assert.deepEqual(keepAfter(s, { move: 1 }), [null, null, s[2]]);
});
test("keepAfter remove merges into one null leg", () => {
  assert.deepEqual(keepAfter(s, { remove: 1 }), [null, s[2]]);
});
test("keepAfter at the ends: one entry per leg of the new waypoint list", () => {
  // `s` has 4 waypoints: insert makes 5, move keeps 4, remove makes 3.
  const cases: [Parameters<typeof keepAfter>[1], (typeof s[0] | null)[], number][] = [
    [{ insert: 0 }, [null, null, s[1], s[2]], 5],
    [{ insert: 2 }, [s[0], s[1], null, null], 5],
    [{ move: 1 }, [null, null, s[2]], 4],
    [{ move: 2 }, [s[0], null, null], 4],
    [{ remove: 1 }, [null, s[2]], 3],
    [{ remove: 2 }, [s[0], null], 3],
  ];
  for (const [e, want, n] of cases) {
    const k = keepAfter(s, e);
    assert.equal(k.length, n - 1, JSON.stringify(e));
    assert.deepEqual(k, want, JSON.stringify(e));
  }
});
test("legSlices splits at waypoints, ends inclusive, [lon,lat] only", () => {
  const c = [[0, 0, 5], [1, 0, 6], [2, 0, 7], [3, 0, 8]];
  const w = [{ lon: 0, lat: 0 }, { lon: 2, lat: 0 }, { lon: 3, lat: 0 }];
  assert.deepEqual(legSlices(c, w), [[[0, 0], [1, 0], [2, 0]], [[2, 0], [3, 0]]]);
});
test("legSlices uses the nearest vertex for waypoints off the line", () => {
  const w = [at(0, 0), { lon: 0.0201, lat: 0.0003 }, at(0, 0)];
  assert.equal(legSlices(coords, w).length, 2);
  assert.deepEqual(legSlices(coords, w)[0]!.at(-1), [0.02, 0]);
});
