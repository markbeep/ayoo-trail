# Map Menu Stays On Screen Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** The map menu is fully on screen wherever the map is pressed, on every screen size, with rows big enough to tap.

**Architecture:** A pure function places the menu along each axis: beside the pressed point where it fits, on the other side where that fits, otherwise slid back inside. `MapMenu` measures its own size and the area it sits in, and sets `left`/`top` from that function. CSS caps the menu's height so a menu taller than the screen scrolls inside itself.

**Tech Stack:** SolidJS 2.0 + TypeScript, plain CSS, `node --test`. Playwright only for the browser check, installed in a temp directory, not in the repo.

**Spec:** `docs/superpowers/specs/2026-12-20-map-menu-on-screen-design.md` (decision: ADR 0157)

## Global Constraints

- Version control is jj: after each task `jj describe -m "<one line>"` then `jj new`. No git state commands.
- Each task: failing test, implement, pass, commit. Do not widen a task.
- No new dependency in `web/package.json`.
- The menu keeps its 6 px margin on every side; the margin is read from the element, not repeated as a number in TypeScript.
- Where the menu fits beside the point, its box opens at the same place as today (6 px right of and below the point).
- No fixed menu sizes in TypeScript: `240`, `290` and `390` go, and the `transform` goes.
- Touch rows: `min-height: 40px` under `@media (pointer: coarse)`.
- Street View subtitle, exact copy: `Photos on Google Maps`.
- Before finishing: `cd web && npm run typecheck`, `node --test web/src/map/menuPlace.test.ts`, and the browser check of Task 2.

## Base branch

This branch starts from `main`, where the menu has at most seven rows. The Street View and Komoot rows are on `feature/i-m-working-on-a-tra-6e95a1`. Tasks 1–3 work on either base. Task 4 needs the Street View row: do it when that row exists in `web/src/components/MapMenu.tsx`, otherwise leave it unchecked and say so in the hand-off. When the two branches meet, both change the `style()` lines in `MapMenu.tsx`: keep this branch's version (the `innerHeight - 390` line is deleted).

## Review Focus

1. Press in the middle strip of a narrow phone (360 px wide, x = 130): neither side fits, so the menu slides and stays fully on screen (Task 1 test `slides when neither side fits`, Task 2 browser check).
2. Menu taller than the screen (640×360, all rows, touch): it is capped to the screen and scrolls to its first and last row (Task 1 test `a menu larger than the area starts at the edge`, Task 2 browser check column `scrolls`).
3. Long-press at a second point while the menu is open: the same component instance moves, and must be placed again from its new size (Task 2 browser check opens the menu at every point without closing it in between for one pass).
4. The menu changes height while open: "Copy coordinates" becomes "Copied" and loses its subtitle. A menu flipped upward must stay inside and not jump off screen (Task 2, step 5).
5. Desktop right-click where the menu fits: same position as before the change (Task 1 test `opens beside the point where it fits`, Task 2 step 6).

---

### Task 1: `placeMenu`, the position rule

**Files:**
- Create: `web/src/map/menuPlace.ts`
- Test: `web/src/map/menuPlace.test.ts`

**Interfaces:**
- Produces: `export function placeMenu(at: { x: number; y: number }, size: { w: number; h: number }, area: { w: number; h: number }): { left: number; top: number }`. `size` is the menu's outer size (box plus margin); the result is where that outer box starts.

- [ ] **Step 1: Write the failing test**

```ts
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
```

- [ ] **Step 2: Run** `node --test web/src/map/menuPlace.test.ts` — expected: FAIL, cannot find `./menuPlace.ts`.

- [ ] **Step 3: Implement `placeMenu`** in `web/src/map/menuPlace.ts`. Both axes use one rule: with point `p`, menu length `s` and area length `S`, the start is `p` when `p + s <= S`, else `p - s` when `p - s >= 0`, else `max(0, S - s)`. A doc comment says what the three cases are and that `size` includes the margin.

- [ ] **Step 4: Run** `node --test web/src/map/menuPlace.test.ts` — expected: 4 tests pass.

- [ ] **Step 5: Commit** `jj describe -m "web: placeMenu, flip then slide into the area (ADR 0157)" && jj new`

### Task 2: `MapMenu` places itself from its measured size

**Files:**
- Modify: `web/src/components/MapMenu.tsx` (the `style()` block at lines 51–55, `style={style()}` on the root `div`, the `onSettled` block, the reopen effect at lines 23–27)
- Modify: `web/src/styles.css:250` (`.map-menu`)
- Test: browser check script below, run from a temp directory

**Interfaces:**
- Consumes: `placeMenu` from Task 1.

- [ ] **Step 1: Write the browser check** as `menu-check.mjs` in a new temp directory (`mktemp -d`), with `npm init -y && npm i playwright && npx playwright install chromium` run there. It is not committed.

```js
// Opens the map menu at a grid of points on phone-sized screens and fails when it leaves the screen.
// Usage: node menu-check.mjs [url] [minRowPx]
import { chromium } from "playwright";
const url = process.argv[2] ?? "http://localhost:5173/";
const minRow = Number(process.argv[3] ?? 0);
const VIEWS = [[360, 640], [390, 844], [844, 390], [640, 360]];
const route = {
  id: "r1", geometry: { type: "LineString", coordinates: [[8.49, 47.35, 500], [8.5, 47.36, 600], [8.51, 47.35, 550], [8.49, 47.35, 500]] },
  waypoints: [{ lat: 47.35, lon: 8.49 }, { lat: 47.36, lon: 8.5 }, { lat: 47.35, lon: 8.51 }, { lat: 47.35, lon: 8.49 }],
  distance_m: 15000, climb_m: 900, descent_m: 900, score: 80, official_share: 0.7, breakdown: [], distance_met: true,
  climb_pressure: 0, cost_per_m: [1, 1, 1, 1], terms: [], graph_date: null,
};
const browser = await chromium.launch({ args: ["--use-gl=swiftshader", "--enable-unsafe-swiftshader"] });
let failed = false;
for (const [width, height] of VIEWS) {
  const ctx = await browser.newContext({ viewport: { width, height }, hasTouch: true, isMobile: true });
  const page = await ctx.newPage();
  await page.goto(url);
  await page.waitForSelector(".maplibregl-canvas");
  await page.waitForTimeout(2500);
  for (const allRows of [false, true]) {
    await page.evaluate(async ([r, on]) => {
      (await import("/src/components/Sheet.ts")).setSnap("closed");
      if (!on) return;
      const s = await import("/src/state.ts");
      s.setMode("ab"); s.setRoutes([r]); s.setSelectedId(r.id);
    }, [route, allRows]);
    await page.waitForTimeout(800);
    // Pass 1 closes the menu before each press; pass 2 presses again while it is open.
    for (const reopen of [false, true]) {
      const r = await page.evaluate(async (reopen) => {
        const canvas = document.querySelector(".maplibregl-canvas");
        const frame = () => new Promise((res) => requestAnimationFrame(() => requestAnimationFrame(res)));
        const out = { pressed: 0, cropped: 0, worst: 0, rows: 0, minRow: 999, menuH: 0, scrolls: false, lastRowReachable: true };
        for (let y = 10; y < innerHeight; y += 20) for (let x = 10; x < innerWidth; x += 20) {
          const open = document.querySelector(".map-menu");
          if (open && !reopen) { document.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true })); await frame(); }
          const under = document.elementFromPoint(x, y);
          if (under !== canvas && !(reopen && under?.closest(".map-menu"))) continue;
          // MapLibre ignores a contextmenu with no press before it, and fires it on release.
          for (const t of ["mousedown", "contextmenu", "mouseup"]) canvas.dispatchEvent(new MouseEvent(t, { clientX: x, clientY: y, button: 2, bubbles: true, cancelable: true }));
          await frame();
          const m = document.querySelector(".map-menu");
          if (!m) { out.cropped++; continue; }
          const b = m.getBoundingClientRect();
          const over = Math.max(0, -b.left, -b.top, b.right - innerWidth, b.bottom - innerHeight);
          out.pressed++;
          if (over > 0.5) { out.cropped++; out.worst = Math.max(out.worst, Math.round(over)); }
          const rows = [...m.querySelectorAll("button, input")];
          out.rows = rows.length; out.menuH = Math.round(b.height);
          out.minRow = Math.min(out.minRow, ...rows.map((e) => Math.round(e.getBoundingClientRect().height)));
          if (m.scrollHeight > m.clientHeight + 1) {
            out.scrolls = true;
            m.scrollTop = m.scrollHeight;
            if (rows.at(-1).getBoundingClientRect().bottom > innerHeight + 0.5 || m.scrollTop === 0) out.lastRowReachable = false;
            m.scrollTop = 0;
          }
        }
        return out;
      }, reopen);
      const ok = r.pressed > 0 && r.cropped === 0 && r.lastRowReachable && r.minRow >= minRow;
      failed ||= !ok;
      console.log(`${ok ? "ok  " : "FAIL"} ${width}x${height} ${allRows ? "all rows" : "round trip"} ${reopen ? "reopen" : "fresh"}:`, JSON.stringify(r));
    }
  }
  await ctx.close();
}
await browser.close();
process.exit(failed ? 1 : 0);
```

- [ ] **Step 2: Run it against the unchanged code.** Start the client with `cd web && npm run dev` (the API answering 502 is fine: the menu needs no server). Run `node menu-check.mjs`. Expected: exit 1, with `FAIL` lines whose `cropped` is above 0, at least on `360x640` and `390x844` (on 2026-12-20, with the Street View and Komoot rows: all 16 lines fail, `worst` 92 on `360x640` and 336 on `844x390`).

- [ ] **Step 3: Implement in `MapMenu.tsx`.** Delete `style()` and `style={style()}`. Add one function `place()` that:
  - reads the area from `el.offsetParent` (`clientWidth`, `clientHeight`): the pressed point is relative to that element, not to the window;
  - reads the margin from `getComputedStyle(el).marginTop` and passes `{ w: el.offsetWidth + 2 * margin, h: el.offsetHeight + 2 * margin }` as `size`;
  - writes `el.style.left` and `el.style.top` from `placeMenu(props.menu, size, area)`.

  Call `place()` at three moments: in `onSettled` before the existing `focus()` call; in the reopen effect before its `focus()` call; and from a `ResizeObserver` on `el`, created in `onSettled` and disconnected in its cleanup. The comment above `place()` says why it measures (the rows shown vary) in one line.

- [ ] **Step 4: Implement in `styles.css`.** Add to `.map-menu`: `max-height: calc(100% - 12px); overflow-y: auto; overscroll-behavior: contain;` with a comment that 12 px is the margin on both sides.

- [ ] **Step 5: Run** `cd web && npm run typecheck` and `node menu-check.mjs` — expected: typecheck clean; every line starts with `ok`, `cropped` is 0 everywhere, exit 0. Then check the "Copied" case by hand in the dev tools' phone mode: press near the bottom edge so the menu opens upward, tap "Copy coordinates", and see the menu stay inside the screen until it closes.

- [ ] **Step 6: Check desktop by eye.** At a desktop window size, right-click the map in the middle, near the right edge and near the bottom edge: the menu opens at the pointer, to its left, and above it, with a small gap and never over the pointer.

- [ ] **Step 7: Commit** `jj describe -m "web: map menu measures itself and stays on screen (ADR 0157)" && jj new`

### Task 3: 40 px rows on touch screens

**Files:**
- Modify: `web/src/styles.css:261` (the `@media (pointer: coarse)` rule for `.map-menu`)
- Test: the browser check from Task 2 with a minimum row height

- [ ] **Step 1: Run** `node menu-check.mjs http://localhost:5173/ 40` — expected: exit 1, `minRow` is 34.

- [ ] **Step 2: Implement.** In the existing `@media (pointer: coarse)` block for the menu, add `.map-menu button, .map-menu input { min-height: 40px; }`.

- [ ] **Step 3: Run** `node menu-check.mjs http://localhost:5173/ 40` — expected: every line `ok`, `minRow` at least 40, `cropped` 0, exit 0. On `640x360 all rows` the line shows `"scrolls":true` and `"lastRowReachable":true` when the menu is taller than 348 px.

- [ ] **Step 4: Commit** `jj describe -m "web: map menu rows are 40 px on touch screens (ADR 0157)" && jj new`

### Task 4: Street View subtitle on one line

Only on a base that has the "Street View here" row (see Base branch).

**Files:**
- Modify: `web/src/components/MapMenu.tsx` (the `<small>` of the "Street View here" button)

- [ ] **Step 1: Measure before.** With the dev server running, open the menu in the dev tools' phone mode at 390×844 and read the height of the "Street View here" row — expected: 56 px, the subtitle on two lines.

- [ ] **Step 2: Implement.** Replace the subtitle text `Google Maps, where it has photos` with `Photos on Google Maps`.

- [ ] **Step 3: Measure after** — expected: the row is 40 px, the same as "Komoot here", and `node menu-check.mjs http://localhost:5173/ 40` still exits 0 with nine rows on the `all rows` lines.

- [ ] **Step 4: Commit** `jj describe -m "web: Street View subtitle fits one line" && jj new`
