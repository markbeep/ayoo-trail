// Run with `node --test web/src/map/slope.test.ts`.
import { test } from "node:test";
import assert from "node:assert/strict";
import { onceOk, slopeColor, slopeLut, slopeRgba, terrariumToElev } from "./slope.ts";

const SIZE = 8, M_PER_PX = 10;
/** A plane rising `rise` m per m eastward. */
const plane = (rise: number) => {
  const z = new Float32Array(SIZE * SIZE);
  for (let i = 0; i < z.length; i++) z[i] = (i % SIZE) * M_PER_PX * rise;
  return z;
};
const pixels = (rgba: Uint8ClampedArray) => Array.from({ length: rgba.length / 4 }, (_, i) => [...rgba.slice(i * 4, i * 4 + 4)]);

test("terrarium decodes sea level", () => {
  assert.equal(terrariumToElev(new Uint8ClampedArray([128, 0, 0, 255]))[0], 0);
});

test("flat ground is clear", () => {
  for (const [, , , a] of pixels(slopeRgba(plane(0), SIZE, M_PER_PX, 35))) assert.equal(a, 0);
});

test("45° with max 35° is red", () => {
  for (const [r, g, , a] of pixels(slopeRgba(plane(1), SIZE, M_PER_PX, 35))) assert.ok(a! > 0 && r! > g!, `${r} ${g} ${a}`);
});

test("10° with max 35° is green", () => {
  for (const [r, g, , a] of pixels(slopeRgba(plane(Math.tan((10 * Math.PI) / 180)), SIZE, M_PER_PX, 35))) {
    assert.ok(a! > 0 && g! > r!, `${r} ${g} ${a}`);
  }
});

test("clear under 15 % of the max, clamped above it", () => {
  assert.equal(slopeColor(0.1 * 35, 35)[3], 0);
  assert.deepEqual(slopeColor(60, 35), slopeColor(35, 35));
});

test("onceOk retries after a failure and caches a success", async () => {
  let calls = 0;
  const get = onceOk(async () => { calls++; if (calls === 1) throw new Error("blip"); return "ok"; });
  await assert.rejects(get());
  assert.equal(await get(), "ok");
  assert.equal(await get(), "ok");
  assert.equal(calls, 2);
});

test("slopeLut matches slopeColor at its steps", () => {
  const lut = slopeLut(35);
  for (const k of [0, 40, 128, 200, 255]) assert.deepEqual([...lut.slice(k * 4, k * 4 + 4)], slopeColor((k / 255) * 35, 35));
});
