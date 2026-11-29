import test from "node:test";
import assert from "node:assert/strict";
import { linearScale, signedScale, stepPos } from "./scale.ts";

const near = (a: number, b: number, eps = 0.01) => assert.ok(Math.abs(a - b) < eps, `${a} ≉ ${b}`);

test("zero sits at its position", () => {
  assert.equal(signedScale().toPos(0), 0.5);
  assert.equal(signedScale(-100, 0).toPos(0), 1);
  assert.equal(signedScale(0, 100).toPos(0), 0);
});

test("snaps to zero near it", () => assert.equal(signedScale().fromPos(0.51), 0));

test("round trip", () => {
  const s = signedScale();
  for (const v of [-100, -3, 0, 7, 100]) near(s.fromPos(s.toPos(v)), v);
});

test("one-sided ends", () => {
  near(signedScale(-100, 0).fromPos(0), -100);
  near(signedScale(0, 100).fromPos(1), 100);
});

test("linear steps", () => {
  assert.equal(linearScale(0, 5000, 10).fromPos(0.12345), 620);
  assert.equal(linearScale(0, 1, 0.01).fromPos(2), 1);
});

test("a key press leaves 0 past the snap", () => {
  const s = signedScale();
  assert.ok(s.fromPos(stepPos(s, 0, 0.01)) > 0);
  assert.ok(s.fromPos(stepPos(s, 0, -0.01)) < 0);
  assert.equal(stepPos(s, 100, 0.01), 1);
});
