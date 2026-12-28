# Sun Shade Overlay Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A "Sun shade" map overlay that colours every spot by the clock time of its last direct sun on a chosen date, plus a popup line with the exact first and last sun for a clicked spot.

**Architecture:** Pure sun and shadow maths in `web/src/map/shade.ts`, tested with `node --test`. A Web Worker fetches the Mapterhorn elevation tile and its 8 neighbours, runs the shadow sweep for every 10 min step of the day and returns a PNG. A MapLibre `shade://` protocol hands tile requests to the worker, like `slope://` does on the main thread.

**Tech Stack:** TypeScript, SolidJS, MapLibre GL 6, Vite worker (`new Worker(new URL(...), { type: "module" })`). No new dependency.

**Spec:** `docs/superpowers/specs/2026-12-28-sun-shade-overlay-design.md` (ADR 0159).

## Global Constraints

- Version control is jj: `jj commit -m "<one short line>"` after each task. No git commands that change state.
- Overlay id `sunshade`, label `Sun shade`, off by default, map layer `overlay-sunshade`, source `shade`.
- Source zoom 8 to 10, 512 px tiles. Sun steps every 10 min (`STEP_MIN = 10`).
- Clear where the last sun is within 20 min of the flat-horizon sunset: the last two steps of the tile's day.
- Clock times are `Europe/Zurich`, 24 h, `HH:MM`.
- The date is `YYYY-MM-DD`, default today in `Europe/Zurich`, never stored.
- Colours are data, not decoration: pick the ramp with the `dataviz` skill and `DESIGN.md`; they are starting points to tune.
- A shortcut with a known limit gets a `shortcut: <limit>, <when to upgrade>` comment.
- Checks: `node --test web/src/map/shade.test.ts`, `cd web && npm run typecheck`, `just check` at the end.

## Review Focus

1. The date field is emptied or holds an impossible date → the overlay keeps the last valid date; no tile request is made with a bad date.
2. A tile at the edge of the terrain coverage: a missing neighbour counts as sea level, a missing centre tile gives a clear tile, never an error.
3. Fast panning or several date changes in a row → abandoned tiles are dropped from the worker's queue, so the visible tiles are not stuck behind stale ones.
4. A summer date → scale and popup show summer time (2026-06-21: sunset about 21:26 in Zurich), not UTC+1.
5. A tile whose day has no sunlit step → a clear tile, no division by zero in the colour scale.

## File Structure

| File | Responsibility |
|---|---|
| `web/src/map/shade.ts` | pure: sun position, day steps, shadow sweep, colours, clock formatting, date helpers |
| `web/src/map/shade.test.ts` | tests for all of the above |
| `web/src/map/terrain.ts` | browser: fetch and decode one elevation tile with the coarser-tile fallback (moved out of the `slope://` handler) |
| `web/src/map/shade.worker.ts` | worker: mosaic of 9 tiles, runs the sweep, answers tile and point requests, job queue with cancel |
| `web/src/map/controller.ts` | `shade://` protocol, source, layer, `setShadeDate`, sun line in `showInfo` |
| `web/src/map/basemaps.ts` | `sunshade` in `OVERLAYS` |
| `web/src/state.ts` | `shadeDate`, `setShadeDate` |
| `web/src/components/MapView.tsx` | passes `shadeDate` to the controller |
| `web/src/components/LayersCard.tsx`, the stylesheet with `.slope-max` | swatch, date field, colour scale |
| `docs/layers.md` | source, derivation, limits, measured time per tile |

---

### Task 1: Sun position and day steps

**Files:**
- Create: `web/src/map/shade.ts`, `web/src/map/shade.test.ts`

**Interfaces:**
- Produces:
  - `interface Sun { t: number; az: number; el: number }` (`t` epoch ms; radians; `az` clockwise from north; `el` above the horizon)
  - `sunPosition(t: number, lat: number, lon: number): { az: number; el: number }` (degrees in, radians out)
  - `STEP_MIN = 10`
  - `daySteps(day: string, lat: number, lon: number): Sun[]`: the 10 min marks of the UTC day `day` at which `el > 0`, in time order
  - `validDay(s: string): boolean`: `YYYY-MM-DD` and a real date
  - `todayCET(): string`: today's date in `Europe/Zurich`
  - `clock(t: number): string`: `HH:MM` in `Europe/Zurich`

- [ ] **Step 1: Write the failing tests**

```ts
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
```

- [ ] **Step 2: Run** `node --test web/src/map/shade.test.ts` → FAIL, module not found.

- [ ] **Step 3: Implement the Task 1 exports in `web/src/map/shade.ts`**

`sunPosition` uses the usual low-precision solar formulas (the SunCalc set), with `d` = days since J2000:

```
M = 357.5291° + 0.98560028°·d
C = 1.9148°·sin M + 0.02°·sin 2M + 0.0003°·sin 3M
L = M + C + 102.9372° + 180°
dec = asin(sin L · sin 23.4397°)      ra = atan2(sin L · cos 23.4397°, cos L)
H = 280.16° + 360.9856235°·d + lon − ra
el = asin(sin lat · sin dec + cos lat · cos dec · cos H)
az = 180° + atan2(sin H, cos H · sin lat − tan dec · cos lat)
```

`daySteps` walks `Date.parse(day + "T00:00:00Z")` to +24 h. Comment: `shortcut: the UTC day holds the whole daylight only near Europe's longitudes, use the local day when a country far from them is added`. `clock` and `todayCET` use `Intl.DateTimeFormat` with `timeZone: "Europe/Zurich"`.

- [ ] **Step 4: Run** the tests → PASS.
- [ ] **Step 5:** `jj commit -m "web: sun position and day steps for the sun shade overlay"`

---

### Task 2: Shadow sweep

**Files:**
- Modify: `web/src/map/shade.ts`, `web/src/map/shade.test.ts`

**Interfaces:**
- Consumes: `Sun` from Task 1.
- Produces: `sunWindow(elev: Float32Array, size: number, mPerPx: number, suns: readonly Sun[], ox: number, oy: number, out: number): { first: Uint8Array; last: Uint8Array }`. `elev` is a `size`² grid, north row first. The result covers the `out`² square whose top-left pixel is (`ox`, `oy`). Values are 1-based indexes into `suns` of the first and last sunlit step, 0 = never lit.

- [ ] **Step 1: Write the failing tests**

```ts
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
```

- [ ] **Step 2: Run** → FAIL, `sunWindow` is not exported.

- [ ] **Step 3: Implement `sunWindow`**

One pass per sun. Light travels along `(−sin az, cos az)` in (x east, y south). Take the axis with the larger component as the major axis and walk it downstream, one pixel per step `i`; a light line is all pixels with `minor − round(i · slope) = constant`. Each line keeps the running maximum of `w = z + i · stepLength · tan(el)`, with `stepLength = mPerPx · √(1 + slope²)`. A pixel is lit when `w + BIAS ≥` the maximum of its line before it, `BIAS = 1` m against DEM noise. Lit pixels inside the output square get `last = k + 1`, and `first = k + 1` when `first` is still 0.

- [ ] **Step 4: Run** the tests → PASS.

- [ ] **Step 5: Measure.** Time `sunWindow` on a 1536² grid of random hills with `daySteps("2026-06-21", 47, 8.5)` and `out = 512`, in node. Note the number for `docs/layers.md` (Task 7). If it is above 1.5 s: stop the walk once it is past the output square, then keep a transposed copy of the grid for x-major walks, and measure again. If it is still above 1.5 s, set `STEP_MIN = 15` and update the Task 1 step-count test.

- [ ] **Step 6:** `jj commit -m "web: shadow sweep gives first and last sun per pixel"`

---

### Task 3: Colours and scale

**Files:**
- Modify: `web/src/map/shade.ts`, `web/src/map/shade.test.ts`

**Interfaces:**
- Consumes: `Sun`, `daySteps`.
- Produces:
  - `dayScale(day: string): { t0: number; t1: number }`: first and last step time at the reference point 47°N 8.5°E; the colour ramp's ends. `t0 = t1 = 0` when that day has no step.
  - `shadeColor(f: number): [number, number, number, number]`: ramp colour at `f` in 0..1, 0 = sun lost at `t0` (darkest), 1 = at `t1` (lightest)
  - `NO_SUN: [number, number, number, number]`: the neutral colour
  - `shadeRgba(last: Uint8Array, suns: readonly Sun[], t0: number, t1: number): Uint8ClampedArray<ArrayBuffer>`

- [ ] **Step 1: Invoke the `dataviz` skill** and choose a sequential ramp of 5 stops with alpha, readable on the Outdoor, topo and satellite base maps, plus a neutral that is not on the ramp. Check them against `DESIGN.md`.

- [ ] **Step 2: Write the failing tests**

```ts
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
```

- [ ] **Step 3: Run** → FAIL. **Step 4: Implement**, reusing the `mix` idea of `slope.ts` (a lookup table per call, no allocation per pixel). **Step 5: Run** → PASS.
- [ ] **Step 6:** `jj commit -m "web: sun shade colours and scale"`

---

### Task 4: Worker, protocol and map layer

**Files:**
- Create: `web/src/map/terrain.ts`, `web/src/map/shade.worker.ts`
- Modify: `web/src/map/controller.ts` (slope handler lines 58–90, `buildStyle` sources and layers, next to `setSlopeMax`), `web/src/map/basemaps.ts` (`OVERLAYS`)

**Interfaces:**
- Consumes: `daySteps`, `sunWindow`, `shadeRgba`, `dayScale`, `validDay`, `todayCET`; `ancestor`, `upsample`, `terrariumToElev`, `onceOk` from `slope.ts`.
- Produces:
  - `terrain.ts`: `terrainTemplate(): Promise<string>` and `fetchElev(z: number, x: number, y: number, signal?: AbortSignal): Promise<{ elev: Float32Array; size: number } | null>` (`null` outside coverage). Works on the main thread and in a worker.
  - Worker messages in: `{ id: number; kind: "tile"; z: number; x: number; y: number; day: string }`, `{ id: number; kind: "cancel" }`. Out: `{ id: number; png: ArrayBuffer | null }` (`null` = clear tile).
  - `controller.ts`: `SHADE_MIN_ZOOM = 8`, `SHADE_MAX_ZOOM = 10`, `MapController.setShadeDate(day: string): Promise<void>`.

- [ ] **Step 1:** Move tile fetch, decode and the coarser-tile fallback from the `slope://` handler into `terrain.ts`; the handler calls `fetchElev`. Run `cd web && npm ci && npm run typecheck` and `node --test web/src/map/slope.test.ts` → PASS. Open the app (`just web`), switch Slope on: unchanged.

- [ ] **Step 2:** Write `shade.worker.ts`. A tile job: `fetchElev` for the tile and its 8 neighbours (a missing neighbour is filled with 0, a missing centre answers `png: null`), build the 3·size mosaic, `daySteps(day, lat, lon)` at the tile centre, `sunWindow(mosaic, 3·size, mPerPx, suns, size, size, size)`, `shadeRgba`, PNG through `OffscreenCanvas.convertToBlob`, transferred back. Jobs run one at a time from a queue; a `cancel` removes a queued job and makes a running one answer `png: null` before its sweep starts. Decoded tiles stay in a small LRU (36 tiles), results `{ first, last, suns }` per `z/x/y/day` in another (16 entries, used by Task 6). Any error answers `png: null`.

- [ ] **Step 3:** In `controller.ts`: create the worker lazily on the first request; `addProtocol("shade", …)` parses `shade://{z}/{x}/{y}?date=YYYY-MM-DD`, rejects a date that fails `validDay` with a clear tile, posts the job, sends `cancel` on abort, and returns the PNG or the blank PNG. Add the source `shade: { type: "raster", tiles: shadeTiles(todayCET()), tileSize: 512, minzoom: SHADE_MIN_ZOOM, maxzoom: SHADE_MAX_ZOOM }`, the layer `overlay-sunshade` right after `overlay-slope` (`minzoom: SHADE_MIN_ZOOM`, `raster-fade-duration: 0`), and `setShadeDate` like `setSlopeMax`. Add `{ id: "sunshade", label: "Sun shade", defaultOn: false }` to `OVERLAYS` after `slope`, and a swatch in `LayersCard.tsx`'s `SWATCH` built from the ramp.

- [ ] **Step 4: Verify in the browser.** `just web`, switch Sun shade on at zoom 10–12 over the Lauterbrunnen valley (46.59, 7.91). Expected for today's date: the valley floor and north faces are coloured or neutral, the south-facing slopes above are clear or light, flat Mittelland near 47.2, 7.9 is clear. The map can be dragged while tiles compute. Pan fast for a few seconds, stop: the visible tiles appear within a few seconds (Review Focus 3). Pan to the edge of Mapterhorn coverage or the sea: no errors in the console (Review Focus 2). Save a screenshot.

- [ ] **Step 5:** `npm run typecheck` → PASS. `jj commit -m "web: sun shade overlay computed in a worker (ADR 0159)"`

---

### Task 5: Date field and colour scale

**Files:**
- Modify: `web/src/state.ts` (next to `slopeMax`), `web/src/components/MapView.tsx` (lines 121 and 200, next to the `slopeMax` wiring), `web/src/components/LayersCard.tsx`, the stylesheet that holds `.slope-max`

**Interfaces:**
- Consumes: `todayCET`, `validDay`, `dayScale`, `shadeColor`, `NO_SUN`, `clock`; `MapController.setShadeDate`.
- Produces: `shadeDate: Accessor<string>`, `setShadeDate(day: string): void` in `state.ts`. `setShadeDate` ignores a value that fails `validDay` (Review Focus 1). Not saved.

- [ ] **Step 1: Add the test that pins Review Focus 4** to `shade.test.ts`. It passes at once if Task 3 is right; the state setter's guard is `validDay`, tested in Task 1.

```ts
test("the scale for a summer date ends in summer time", () => {
  const { t0, t1 } = dayScale("2026-06-21");
  assert.ok(clock(t1) >= "21:00" && clock(t1) <= "21:30", clock(t1));
  assert.ok(clock(t0) >= "05:20" && clock(t0) <= "05:50", clock(t0));
});
```

- [ ] **Step 2:** Add the signal and setter; wire `MapView.tsx` exactly like `slopeMax` (initial call and deferred effect).
- [ ] **Step 3:** In `LayersCard.tsx`, under the switches, `<Show when={overlays().includes("sunshade")}>`: a row "Last sun on" with `<input type="date">` bound to `shadeDate` (label for screen readers: "Date for sun shade"), then the scale: a gradient bar from `shadeColor` at five stops, a chip in `NO_SUN` labelled "no sun", and three clock labels from `dayScale(shadeDate())`: `clock(t1)`, the middle, `clock(t0)`. One note line: "Clear: sun until sunset. Colour: the time the sun leaves." Reuse `.travel`, `.travel-note` and the `.slope-max` row; add only the rules the bar needs.
- [ ] **Step 4: Verify in the browser.** Switch the overlay on: the field shows today. Pick 2026-06-21: tiles redraw, the valley is clear far longer, the scale ends near 21:20. Clear the field with the keyboard: the overlay and the scale stay on the last date, no console error. Check the card on a 360 px wide screen and with the keyboard (Tab reaches the field). Save a screenshot.
- [ ] **Step 5:** tests and typecheck → PASS. `jj commit -m "web: date field and colour scale for the sun shade overlay"`

---

### Task 6: Popup line with first and last sun

**Files:**
- Modify: `web/src/map/shade.worker.ts`, `web/src/map/controller.ts` (`showInfo`, lines 615–641), `web/src/map/info.ts`, `web/src/map/info.test.ts`

**Interfaces:**
- Consumes: the worker's result cache from Task 4; `clock`.
- Produces:
  - Worker message in: `{ id: number; kind: "point"; lat: number; lon: number; day: string }`, out: `{ id: number; sun: { first: number; last: number } | null | undefined }` (epoch ms; `null` = no direct sun; `undefined` = no terrain data).
  - `info.ts`: `sunLine(sun: { first: number; last: number } | null): HTMLElement` with the text `Sun 09:40–15:10` or `No direct sun`.

- [ ] **Step 1: Failing test** in `info.test.ts`, on the text builder (keep the DOM out of the test as the file's other tests do):

```ts
test("sun line text", () => {
  assert.equal(sunText({ first: Date.UTC(2026, 11, 28, 8, 40), last: Date.UTC(2026, 11, 28, 14, 10) }), "Sun 09:40–15:10");
  assert.equal(sunText(null), "No direct sun");
});
```

  `sunText(sun): string` is exported from `info.ts`; `sunLine` wraps it in a `<p class="info-sun">`.

- [ ] **Step 2: Run** → FAIL. **Step 3: Implement**: the worker answers a point from the zoom-10 tile that holds it (cache hit, or the same job as a tile). In `showInfo`, while `overlay-sunshade` is visible and no webcam was hit: show the busy badge, ask the worker, open a popup with the sun line; when Marked trails is on and finds routes, the routes list follows the sun line in the same popup. A webcam click is unchanged. Nothing is shown when the answer is `undefined`.
- [ ] **Step 4: Run** tests → PASS. **Verify in the browser:** click the Lauterbrunnen valley floor and a south-facing slope above it; the times differ and agree with the colours. Click with the overlay off: no sun line.
- [ ] **Step 5:** `jj commit -m "web: popup shows first and last sun while the sun shade overlay is on"`

---

### Task 7: Docs and final check

**Files:**
- Modify: `docs/layers.md` (new section after "Slope overlay"), `GLOSSARY.md` if it lists the overlays

- [ ] **Step 1:** Write the "Sun shade overlay (ADR 0159)" section: source, derivation, the measured time per tile from Task 2, and the limits from the spec's "Known limits".
- [ ] **Step 2:** `just check` and all `node --test web/src/map/*.test.ts` → PASS.
- [ ] **Step 3:** `jj commit -m "docs: sun shade overlay in layers.md"`, then the pull request steps of the pod instructions.
