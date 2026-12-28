// Run with `node --test web/src/map/shade.test.ts`.
import { test } from "node:test";
import assert from "node:assert/strict";
import { clock, daySteps, sunPosition, validDay } from "./shade.ts";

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
