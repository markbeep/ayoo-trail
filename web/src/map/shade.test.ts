// Run with `node --test web/src/map/shade.test.ts`.
import { test } from "node:test";
import assert from "node:assert/strict";
import { clock, dayScale, daySteps, NO_SUN, shadeColor, shadeRgba, sunPosition, sunWindow, tilePixel, todayCET, validDay } from "./shade.ts";

const DEG = Math.PI / 180, ZH = [47.3769, 8.5417] as const;
const highest = (day: string) => daySteps(day, ...ZH).reduce((a, b) => (b.el > a.el ? b : a));

test("noon sun height at Zurich on the solstices", () => {
  const june = highest("2026-06-21"), dec = highest("2026-12-21");
  assert.ok(Math.abs(june.el / DEG - 66.06) < 0.3, `${june.el / DEG}`);
  assert.ok(Math.abs(dec.el / DEG - 19.19) < 0.3, `${dec.el / DEG}`);
  assert.ok(Math.abs(dec.az / DEG - 180) < 3, `${dec.az / DEG}`);
});

test("the sun sets due west at the equinox", () => {
  const last = daySteps("2026-03-20", ...ZH).at(-1)!;
  assert.ok(Math.abs(last.az / DEG - 270) < 3, `${last.az / DEG}`);
});

test("Zurich sunset on 2026-12-21 is about 16:37 local", () => {
  const { el } = sunPosition(Date.UTC(2026, 11, 21, 15, 37), ...ZH);
  assert.ok(Math.abs(el / DEG + 0.83) < 0.5, `${el / DEG}`);
});

test("day steps are 10 min apart and all above the horizon", () => {
  const s = daySteps("2026-12-21", ...ZH);
  assert.ok(s.length >= 49 && s.length <= 52, `${s.length}`);
  assert.ok(s.every((x) => x.el > 0));
  assert.equal(s[1]!.t - s[0]!.t, 600_000);
});

test("no steps when the sun never rises", () => {
  assert.equal(daySteps("2026-12-21", 80, 8.5).length, 0);
});

test("clock is Central European time with summer time", () => {
  assert.equal(clock(Date.UTC(2026, 11, 28, 15, 40)), "16:40");
  assert.equal(clock(Date.UTC(2026, 5, 21, 19, 26)), "21:26");
});

test("validDay", () => {
  assert.ok(validDay("2026-12-28"));
  for (const s of ["", "2026-13-01", "2026-02-30", "28.12.2026", "2026-12-28T10"]) assert.ok(!validDay(s), s);
});

test("today is a valid day", () => assert.ok(validDay(todayCET())));

const N = 64, M = 100; // 64² grid, 100 m pixels
const grid = (z: (x: number, y: number) => number) => Float32Array.from({ length: N * N }, (_, i) => z(i % N, Math.floor(i / N)));
const SUNS = [{ t: 0, az: 180 * DEG, el: 30 * DEG }, { t: 1, az: 225 * DEG, el: 20 * DEG }, { t: 2, az: 270 * DEG, el: 5 * DEG }];
const win = (z: (x: number, y: number) => number) => sunWindow(grid(z), N, M, SUNS, 0, 0, N);
const px = (a: Uint8Array, x: number, y: number) => a[y * N + x];

test("flat ground is lit from the first to the last step", () => {
  const { first, last } = win(() => 500);
  assert.ok(first.every((v) => v === 1) && last.every((v) => v === 3));
});

test("a 1000 m ridge takes the evening sun from the ground east of it", () => {
  const { first, last } = win((x) => (x === 40 ? 1000 : 0));
  assert.equal(px(last, 10, 10), 3);  // west of the ridge: sun to the end
  assert.equal(px(last, 45, 10), 1);  // 500 m east: shaded from the south-west sun on
  assert.equal(px(last, 63, 10), 2);  // 2.3 km east: only the 5° sun is cut off
  assert.equal(px(first, 45, 10), 1);
});

test("a pit between high walls never sees the sun", () => {
  const { first, last } = win((x, y) => (Math.hypot(x - 32, y - 32) < 2 ? 0 : 5000));
  assert.equal(px(last, 32, 32), 0);
  assert.equal(px(first, 32, 32), 0);
});

test("a slope facing the sun does not shade itself", () => {
  const south = [SUNS[0]!];
  const { last } = sunWindow(grid((_, y) => (N - y) * M * Math.tan(10 * DEG)), N, M, south, 0, 0, N);
  assert.ok(last.every((v) => v === 1));
});

test("a north face steeper than the sun is in shade", () => {
  const south = [SUNS[0]!];
  const { last } = sunWindow(grid((_, y) => y * M * Math.tan(40 * DEG)), N, M, south, 0, 0, N);
  assert.equal(px(last, 30, 20), 0);
});

test("only the requested square is returned", () => {
  const { last } = sunWindow(grid(() => 0), N, M, SUNS, 16, 16, 32);
  assert.equal(last.length, 32 * 32);
});

test("a side slope along an off-axis light is fully lit", () => {
  const az = 200 * DEG, sun = [{ t: 0, az, el: 10 * DEG }];
  const { last } = sunWindow(grid((x, y) => (x * Math.cos(az) + y * Math.sin(az)) * M * Math.tan(30 * DEG)), N, M, sun, 0, 0, N);
  assert.equal(last.filter((v) => v === 0).length, 0);
});

test("ground lit to within 20 min of the flat sunset is clear", () => {
  const suns = daySteps("2026-12-28", 47, 8.5), { t0, t1 } = dayScale("2026-12-28");
  const rgba = shadeRgba(Uint8Array.of(suns.length, suns.length - 1, suns.length - 2, 0), suns, t0, t1);
  assert.equal(rgba[3], 0);
  assert.equal(rgba[7], 0);
  assert.ok(rgba[11]! > 0);
  assert.deepEqual([...rgba.slice(12, 16)], NO_SUN);
});

test("an earlier last sun is a different colour", () => {
  const suns = daySteps("2026-12-28", 47, 8.5), { t0, t1 } = dayScale("2026-12-28");
  const rgba = shadeRgba(Uint8Array.of(10, 40), suns, t0, t1);
  assert.notDeepEqual([...rgba.slice(0, 4)], [...rgba.slice(4, 8)]);
});

test("a day without sun gives a clear tile", () => {
  assert.ok(shadeRgba(new Uint8Array(4), [], 0, 0).every((v) => v === 0));
});

test("times outside the scale are clamped", () => {
  assert.deepEqual(shadeColor(-1), shadeColor(0));
  assert.deepEqual(shadeColor(2), shadeColor(1));
});

test("the scale for a summer date ends in summer time", () => {
  const { t0, t1 } = dayScale("2026-06-21");
  assert.ok(clock(t1) >= "21:00" && clock(t1) <= "21:30", clock(t1));
  assert.ok(clock(t0) >= "05:20" && clock(t0) <= "05:50", clock(t0));
});

test("a point's tile and pixel: row 0 is north, a tile edge belongs to the east and south tile", () => {
  // Zurich, slippy-map tile 10/536/358.
  const zh = tilePixel(...ZH, 10, 512);
  assert.deepEqual([zh.z, zh.x, zh.y], [10, 536, 358]);
  assert.equal(tilePixel(0, -90, 1, 4).i, 2); // z1, 4 px: lon -90 is a quarter across tile x 0
  assert.deepEqual(tilePixel(0, 0, 1, 4), { z: 1, x: 1, y: 1, i: 0 });
  assert.equal(tilePixel(0.01, 0.01, 1, 4).i, 3 * 4); // just north of the equator: the bottom row of tile y 0
  assert.equal(tilePixel(1, 0, 1, 4).y, 0);
  for (let k = 0; k < 2000; k++) {
    const { i } = tilePixel(Math.random() * 170 - 85, Math.random() * 359.99 - 180, 9, 509);
    assert.ok(i >= 0 && i < 509 * 509 && Number.isInteger(i), `${i}`);
  }
});
