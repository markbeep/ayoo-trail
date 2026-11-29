import test from "node:test";
import assert from "node:assert/strict";
import { MAX_N, nOf, nToPos, penaltyN, posToN, repeatOf, preferOf, tidyN, withN, type Row } from "./signed.ts";
import type { Weights } from "./types.ts";

const DEFAULT_WEIGHTS: Weights = { slope: 1, slope_down: 1, uphill: 0, downhill: -1, surface: 1, tech: 1, technical: -1, official: 1, forest: 1, urban: 1, traffic: 1, view: 0 };
const ROWS: Row[] = ["official", "surface", "forest", "urban", "traffic", "view", "uphill", "downhill", "technical"];
const near = (a: number, b: number, eps = 0.01) => assert.ok(Math.abs(a - b) < eps, `${a} ≉ ${b}`);

test("curve", () => {
  assert.equal(posToN(0), 0);
  near(posToN(1), 100, 1e-9);
  near(posToN(-1), -100, 1e-9);
  near(nToPos(posToN(0.37)), 0.37, 1e-9);
});

test("defaults read back", () => {
  const d = DEFAULT_WEIGHTS;
  near(nOf(d, "surface"), 1);
  near(nOf(d, "official"), 0.43);
  near(nOf(d, "forest"), 0.11);
  near(nOf(d, "downhill"), -1.5);
  assert.equal(nOf(d, "uphill"), 0);
  near(nOf(d, "technical"), -0.4);
  assert.equal(nOf(d, "view"), 0);
});

test("round trip", () => {
  for (const row of ROWS) for (const n of [-100, -4, -0.5, 0, 0.5, 4, 100]) near(nOf(withN(DEFAULT_WEIGHTS, row, n), row), n, 1e-6);
});

test("fractional shape", () => near(nOf({ ...DEFAULT_WEIGHTS, uphill: -0.5, slope: 1 }, "uphill"), -0.4));

test("uphill leaves downhill alone", () => {
  const w = withN({ ...DEFAULT_WEIGHTS, slope_down: undefined, slope: 2 }, "uphill", 5);
  assert.equal(w.slope_down, 2);
});

test("ends stay valid", () => {
  for (const row of ROWS) for (const n of [-MAX_N, MAX_N]) {
    const w = withN(DEFAULT_WEIGHTS, row, n);
    for (const k of ["official", "surface", "forest", "urban", "traffic", "view"] as const) assert.ok(Math.abs(w[k]) <= 100);
    for (const k of ["slope", "slope_down", "tech"] as const) assert.ok(w[k]! >= 0 && w[k]! <= 100);
    for (const k of ["uphill", "downhill", "technical"] as const) assert.ok([-1, 0, 1].includes(w[k]));
  }
  assert.ok(repeatOf(99.5) >= 0.01);
  assert.ok(preferOf(100) >= 0.001);
});

test("penalties", () => {
  assert.equal(penaltyN.repeat(5), -4);
  assert.equal(penaltyN.avoid(5), -4);
  assert.equal(penaltyN.prefer(0.5), 1);
  assert.equal(repeatOf(-4), 5);
  assert.equal(preferOf(1), 0.5);
});

test("tidy", () => {
  assert.equal(tidyN(3.14159), 3.1);
  assert.equal(tidyN(42.6), 43);
  assert.equal(tidyN(0.04), 0);
});

test("repeat prefer side", () => {
  assert.equal(repeatOf(1), 0.5);
  assert.equal(penaltyN.repeat(0.5), 1);
  near(repeatOf(4), 0.2, 1e-9);
  for (const n of [-100, -4, 0, 1, 4, 98]) near(penaltyN.repeat(repeatOf(n)), n, 1e-9);
});
