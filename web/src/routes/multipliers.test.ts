// Run with `node --test web/src/routes/multipliers.test.ts`.
import { test } from "node:test";
import assert from "node:assert/strict";
import { parseNumber, scrub } from "./multipliers.ts";

const near = (a: number, b: number, rel = 0.01) => assert.ok(Math.abs(a - b) <= Math.abs(b) * rel, `${a} vs ${b}`);

test("scrubbing moves log or linear and clamps", () => {
  near(scrub(2, 100, { scale: "log", step: 0, min: 0.001, max: 1000 }), 2 * 1.01 ** 100);
  assert.equal(scrub(2, 1e5, { scale: "log", step: 0, min: 0.001, max: 1000 }), 1000);
  assert.equal(scrub(500, 10, { scale: "linear", step: 10, min: 0, max: 5000 }), 600);
  assert.equal(scrub(500, 10, { scale: "linear", step: 10, min: 0, max: 5000, fast: true }), 1500);
  assert.equal(scrub(500, -100, { scale: "linear", step: 10, min: 0, max: 5000 }), 0);
});

test("typed numbers keep their units out and refuse text without digits", () => {
  for (const s of ["", "abc", "m", "x", " "]) assert.equal(parseNumber(s), null, s);
  assert.equal(parseNumber("500 m"), 500);
  assert.equal(parseNumber("−1.00"), -1);
  assert.equal(parseNumber("0.8"), 0.8);
});
