// Run with `node --test web/src/map/gradient.test.ts`.
import { test } from "node:test";
import assert from "node:assert/strict";
import { stepGradient } from "./gradient.ts";
import { cumulative } from "../routes/geo.ts";

const line: [number, number, number][] = [[0, 0, 0], [0.01, 0, 0], [0.02, 0, 0], [0.03, 0, 0]];

test("one stop per colour change, at the progress of the first vertex of the new colour", () => {
  const d = cumulative(line);
  const cols = ["a", "a", "b", "b"];
  assert.deepEqual(stepGradient(line, (i) => cols[i]!), ["step", ["line-progress"], "a", d[2]! / d[3]!, "b"]);
});

test("a single colour still has a stop, so MapLibre applies it as a gradient", () => {
  assert.deepEqual(stepGradient(line, () => "a"), ["step", ["line-progress"], "a", 1, "a"]);
});

test("fewer than 2 coords, or zero length, gives null", () => {
  assert.equal(stepGradient([[0, 0, 0]], () => "a"), null);
  assert.equal(stepGradient([[0, 0, 0], [0, 0, 0]], () => "a"), null);
});
