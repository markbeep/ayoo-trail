// Run with `node --test web/src/map/menuPlace.test.ts`.
import { test } from "node:test";
import assert from "node:assert/strict";
import { placeMenu } from "./menuPlace.ts";

const menu = { w: 240, h: 284 };
const phone = { w: 390, h: 844 };

test("opens beside the point where it fits", () => {
  assert.deepEqual(placeMenu({ x: 40, y: 140 }, menu, phone), { left: 40, top: 140 });
  // Exactly touching the far edge still fits.
  assert.deepEqual(placeMenu({ x: 150, y: 560 }, menu, phone), { left: 150, top: 560 });
});

test("flips to the other side of the point where only that fits", () => {
  assert.deepEqual(placeMenu({ x: 300, y: 700 }, menu, phone), { left: 60, top: 416 });
});

test("slides when neither side fits", () => {
  // The middle strip of a phone: 170 + 240 > 390 and 170 - 240 < 0.
  assert.equal(placeMenu({ x: 170, y: 140 }, menu, phone).left, 150);
  assert.equal(placeMenu({ x: 130, y: 140 }, menu, { w: 360, h: 640 }).left, 120);
  // A landscape phone: 200 + 284 > 390 and 200 - 284 < 0.
  assert.equal(placeMenu({ x: 40, y: 200 }, menu, { w: 844, h: 390 }).top, 106);
});

test("a menu larger than the area starts at the edge", () => {
  assert.deepEqual(placeMenu({ x: 100, y: 200 }, { w: 400, h: 400 }, { w: 390, h: 360 }), { left: 0, top: 0 });
});
