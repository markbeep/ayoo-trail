# swisstopo modes, marker clearing, map edit mode, signed sliders — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Ship four owner requests: a three-way swisstopo mode with blue/red gap marking, Clear all that also removes markers, a map edit mode for vias that works on phones, and signed −100…+100 preference sliders.

**Architecture:** The server adds a per-vertex `in_tlm` array to route JSON and a `slope_down` weight. Everything else is client-side. Pure logic (scale math, gradients, mode rules, share-link codec) lives in node-testable modules under `web/src/routes/` and `web/src/map/gradient.ts`. Solid signals in `state.ts` and the MapLibre controller hold the glue, which is checked in the browser. The API keeps exponent weights (ADR 0087); the sliders convert.

**Tech Stack:** Rust (axum server, `cargo test`), Vite + Solid 2 + MapLibre, `node --test` for web unit tests (node 26 runs `.ts` directly; test files import with `.ts` extensions).

**Spec:** `docs/adr/0009-swisstopo-three-way.md`, `0010-clear-all-removes-markers.md`, `0011-map-edit-mode.md`, `0012-signed-preference-sliders.md`. Read all four before starting.

## Global Constraints

- Version control is jj: `jj commit -m "..."` after each task. No git commands.
- Sign rule (ADR 0012): 0 = off, negative = avoid the thing the row names, positive = prefer it, range −100…+100, key factor = `1 + |n|`.
- Stored weights, `DEFAULT_WEIGHTS`, `DEFAULT_PENALTIES` and the `w=`/`n=` share-link formats stay exponent/factor values. Old links must open with the same loop.
- Share link `v`: absent = swisstopo only; `v=0` = OSM routing (opens in "mark gaps").
- Colours: middle mode draws blue on swisstopo and red off it, and includes stretches abroad.
- Edit-mode gating covers vias only; areas and travel origins stay draggable.
- Dev route mode (`DEV_ROUTE`, `setWaypoints`) keeps drawing and dragging every point, with no edit mode.
- `just check` passes at the end of every task.
- UI copy marked *proposed* below is the builder's draft; the owner confirms it at review.

## Review Focus

1. **Old share links.** A link with no `v`, or with `w=` lacking `slope_down`, must give the same loop as before. Tested in Task 2 (`url.test.ts`) and Task 6 (`share.rs`, `cost.rs`).
2. **Middle mode ↔ cost view loops.** Toggling cost view on in "mark" must not regenerate. Picking "mark" with cost view on turns it off; from "swisstopo" nothing changes. Tested in Task 2 (`tlm.test.ts`).
3. **Weights at the slider ends.** ±100 on every row must stay inside server validation (`MAX_WEIGHT` 100, repeat ≥ 0.01, prefer_factor ≥ 0.001), or the request gets a 400. Tested in Task 7 (`signed.test.ts`, "ends stay valid").
4. **Round trip.** Defaults and old fractional `uphill`/`technical` shapes must read back to a sensible slider position, and a value written from the slider must read back as the same number. Tested in Task 7 ("round trip").
5. **Panning in edit mode on touch.** A one-finger pan that starts on the line must pan the map, not add a via. Only a tap (no movement) adds one. Checked in Task 5, step 4.

---

### Task 1: Server sends `in_tlm` per vertex

**Files:**
- Modify: `src/route.rs` (next to `route_cost_per_m`, ~line 433)
- Modify: `src/server.rs:228` (route JSON)
- Test: `tests/api.rs` (next to `route_carries_cost_per_meter_per_vertex`)

**Interfaces:**
- Produces: `pub fn route_in_tlm(g: &Graph, r: &Route) -> Vec<bool>`, which runs per `route_geometry` vertex with the same length and alignment as `route_cost_per_m`. JSON field `"in_tlm": [bool, …]`.

- [ ] **Step 1: Write the failing test** `route_carries_in_tlm_per_vertex` in `tests/api.rs`. Use the `two(...)` request on the test graph and assert `v["in_tlm"].as_array().unwrap().len() == coordinates.len()`. Also assert every entry equals whether the test graph's edges carry `flags::IN_TLM`: all `false` if `graph()` sets no TLM flags. If it does, build the fixture with `tlm_grid` from `tests/generate.rs` and check one flagged and one unflagged edge.
- [ ] **Step 2: Run** `cargo test --test api route_carries_in_tlm` → FAIL (field missing).
- [ ] **Step 3: Implement `route_in_tlm`.** Copy the stepping in `route_cost_per_m`, with the value per step `g.edge_attrs(s.edge).flags & flags::IN_TLM != 0`. Add `"in_tlm"` in `server.rs` and export it from `lib`.
- [ ] **Step 4: Run** `cargo test --test api` → PASS. Run `just check`.
- [ ] **Step 5: Commit** `jj commit -m "feat(api): in_tlm per route vertex (ADR 0009)"`

### Task 2: Three-way swisstopo mode in state and share links

**Files:**
- Create: `web/src/routes/tlm.ts`, `web/src/routes/tlm.test.ts`
- Modify: `web/src/state.ts` (replace `tlmOnly`/`setTlmOnly`; `costView`; `clearAll`; `resetDefaults`; `reroute`/`findRoutes`/`shareLink`/`openShared`)
- Modify: `web/src/url.ts` (`Share.tlmOnly` → `Share.tlm: TlmMode`), `web/src/url.test.ts`
- Modify: `web/src/routes/types.ts` (`Route.in_tlm?: boolean[]`)
- Modify: `web/src/components/Preferences.tsx` (interim: the existing switch reads `tlmOnly(tlmMode())` and toggles between `"swisstopo"` and `"mark"`; Task 3 replaces it)

**Interfaces:**
- Produces in `tlm.ts`:
  - `export type TlmMode = "swisstopo" | "mark" | "osm"`
  - `export const DEFAULT_TLM: TlmMode = "mark"`
  - `export const tlmOnly = (m: TlmMode) => m === "swisstopo"` (what the API gets)
  - `export function withCostView(mode: TlmMode, on: boolean): TlmMode` returns `"osm"` when `on && mode === "mark"`, otherwise `mode`.
  - `export function costViewFor(mode: TlmMode, costOn: boolean): boolean` returns `false` when `mode === "mark"`, otherwise `costOn`.
- Produces in `state.ts`: `tlmMode()`, `setTlmMode(m: TlmMode)`, which calls `settingsChanged()` only when `tlmOnly` changes. `setCostView(on)` now also applies `withCostView`. Every API call passes `tlmOnly(tlmMode())`.

- [ ] **Step 1: Write failing tests.** In `tlm.test.ts`: `withCostView("mark", true) === "osm"`, `withCostView("swisstopo", true) === "swisstopo"`, `withCostView("osm", false) === "osm"`, `costViewFor("mark", true) === false`, `costViewFor("osm", true) === true`. In `url.test.ts`: encoding with `tlm: "mark"` or `"osm"` adds `v=0`, and `"swisstopo"` adds no `v`. Decoding no `v` gives `"swisstopo"` and `v=0` gives `"mark"`. Update the existing `tlmOnly` assertions to the new field.
- [ ] **Step 2: Run** `node --test src/routes/tlm.test.ts src/url.test.ts` (from `web/`) → FAIL.
- [ ] **Step 3: Implement** `tlm.ts` and the `url.ts` change. Then wire up `state.ts`: the signal defaults to `DEFAULT_TLM`; `resetDefaults` and `clearAll` set `DEFAULT_TLM`; `setTlmMode` also runs `setCostView(costViewFor(m, costView()))`.
- [ ] **Step 4: Run** the tests → PASS. Run `just check`.
- [ ] **Step 5: Commit** `jj commit -m "feat(web): three-way swisstopo mode, mark by default; cost view and mark exclude each other (ADR 0009)"`

### Task 3: Blue/red gap colouring and the three-way control

**Files:**
- Create: `web/src/map/gradient.ts`, `web/src/map/gradient.test.ts`
- Modify: `web/src/map/controller.ts` (`costGradient` moves to `gradient.ts`; `redraw()`; `MapColors.tlm`; new `setTlmView(on: boolean)`)
- Modify: `web/src/components/MapView.tsx` (colour tokens; effect `tlmMode() === "mark"` → `ctl.setTlmView`)
- Modify: `web/src/components/Preferences.tsx` (switch → segmented control in the `official` panel)
- Modify: `web/src/components/RouteCard.tsx` (legend while in mark mode)
- Modify: `web/src/styles.css` (`--tlm-on`, `--tlm-off` tokens, light and dark)

**Interfaces:**
- Consumes: `Route.in_tlm` (Task 1), `tlmMode`/`setTlmMode` (Task 2).
- Produces in `gradient.ts`: `export function stepGradient(coords: [number, number, number][], colorAt: (i: number) => string): unknown[] | null`, which returns a `["step", ["line-progress"], c0, p1, c1, …]` expression. It emits one stop per colour change and returns null for fewer than 2 coords or zero length. `costGradient` becomes `stepGradient(coords, i => bucket(cost[i]))`. The tlm view uses `stepGradient(coords, i => r.in_tlm![i] ? on : off)`.
- `controller.redraw()` shows `route-cost` with the tlm gradient when `tlmOn && sel?.in_tlm?.length`, else the cost gradient when `costOn`. Task 2 keeps the two from being on together.

- [ ] **Step 1: Write failing tests** in `gradient.test.ts`. A 4-vertex line with colours `a,a,b,b` gives exactly `["step", ["line-progress"], "a", <progress of vertex 2>, "b"]`. All one colour gives no stops. A single coordinate gives `null`.
- [ ] **Step 2: Run** `node --test src/map/gradient.test.ts` → FAIL.
- [ ] **Step 3: Implement** `stepGradient`, move `costGradient` onto it, then add the controller, MapView and Preferences changes. The control reuses the `seg` radiogroup markup of the T1–T6 control, labelled *proposed* "swisstopo only · OSM, show gaps · OSM only". The RouteCard legend shows while mode is mark: *proposed* "Blue: on swisstopo's map · Red: OSM only, may not exist".
- [ ] **Step 4: Run** the tests → PASS. Run `just check`. In the browser (`just dev`), the default mode shows a red/blue selected loop. Turning on Color by preference switches the control to OSM only, with no "Updating" spinner. Picking mark turns cost colouring off. Picking swisstopo only regenerates.
- [ ] **Step 5: Commit** `jj commit -m "feat(web): mark loop stretches missing from swisstopo in blue/red (ADR 0009)"`

### Task 4: Clear all removes checkpoints and travel origins

**Files:**
- Modify: `web/src/state.ts` (`clearAll`)
- Modify: `web/src/components/Preferences.tsx` (Clear all `title`)

- [ ] **Step 1: Implement.** `clearAll` also calls `setCheckpoints([])` and `setOrigins([])`. Those are the existing private setters, and they persist to storage and refresh travel. New title, *proposed*: "All preferences off, no climb goal, no areas, checkpoints or travel origins: only the distance counts".
- [ ] **Step 2: Verify in the browser.** Add one checkpoint, one area and one travel origin, press Clear all, then reload. All three are gone, and "Defaults" still keeps markers. Run `just check`. There's no unit test: the change is two calls to existing setters, and `state.ts` doesn't load under node.
- [ ] **Step 3: Commit** `jj commit -m "feat(web): Clear all also removes checkpoints and travel origins (ADR 0010)"`

### Task 5: Map edit mode for vias

**Files:**
- Modify: `web/src/state.ts` (`editMode` signal; turned off in `editQuery` and when `selectedId()` becomes null)
- Modify: `web/src/map/controller.ts` (`setEditMode(on)`; `drawHandles` draws nothing when off; gate `onHandle`, the `route-hit` mousedown and the waypoint branch of `end`; insert via on click/tap of the selected line in edit mode; bigger touch hit radius on the `waypoints` layer)
- Modify: `web/src/components/MapView.tsx` (effect `editMode` → `ctl.setEditMode`; floating "Done" button while on)
- Modify: `web/src/components/RouteCard.tsx` (replace `edit-hint` with an "Edit route" button and, while on, the one-line hint)
- Modify: `web/src/styles.css`

**Interfaces:**
- Produces: `export const [editMode, setEditMode] = createSignal(false)` in `state.ts`; `MapController.setEditMode(on: boolean): Promise<void>`.
- Tap insert uses the existing `nearestIndex` and `legAt` and calls `handlers.onWaypointInsert(leg, p)`. In edit mode the `click` handler does this and doesn't call `onRouteClick` when the hit is the selected route; clicking another route still selects it. A touch that moved ≥ 5 px is a pan; MapLibre fires no `click` for it.
- Entering edit mode on narrow screens calls `setSnap("peek")` (`Sheet.ts`).

- [ ] **Step 1: Write failing test.** No new pure logic: `legAt`/`nearestIndex` are reused. If they aren't exported and tested yet, export them from `controller.ts` into `gradient.ts`'s sibling `web/src/map/legs.ts` and add `legs.test.ts`. A point near the middle of leg 1 of a 3-waypoint loop must give `legAt(...) === 1`. Run it → FAIL (module missing).
- [ ] **Step 2: Move the helpers, run** the test → PASS.
- [ ] **Step 3: Implement** the gating, tap insert, Done button and card button. The hint in edit mode, *proposed*: desktop "Click the line to add a point, drag a point to move it, click it to remove it."; narrow "Tap the line to add a point, drag a point to move it, tap it to remove it."
- [ ] **Step 4: Verify in the browser at 390×844 touch emulation and on desktop.** Outside edit mode there are no handles and dragging over the line pans. In edit mode: a tap on the line adds a via and creates an edited copy (ADR 0137); a one-finger drag starting on the line pans; dragging a via moves it; tapping a via removes it; Done hides the handles; the sheet is at peek while editing. Areas and travel origins still drag outside edit mode. Dev route mode is unchanged. Run `just check`.
- [ ] **Step 5: Commit** `jj commit -m "feat(web): map edit mode gates via edits, tap to add on touch (ADR 0011)"`

### Task 6: Separate downhill strength `slope_down`

**Files:**
- Modify: `src/cost.rs` (`Weights.slope_down: Option<f32>`, `#[serde(default)]`; `fn descent_strength(&self) -> f32 { self.slope_down.unwrap_or(self.slope) }`; use it for the descent bands, index `< GRADE_BANDS / 2`, in `weighted_slope` and every other place that weights the slope table, ~lines 290, 345, 393, 418, 557; validation `0..=MAX_WEIGHT`)
- Modify: `src/share.rs` (`WEIGHTS` gets `"slope_down"` at the end; a missing entry stays `None`)
- Modify: `web/src/routes/types.ts` (`slope_down?: number`), `web/src/url.ts` (`WEIGHTS` + `STRENGTH` get `slope_down` at the end; on decode a missing one is left unset), `web/src/state.ts` (`DEFAULT_WEIGHTS.slope_down = 1`, `clearAll` sets 0)
- Test: `tests/cost.rs`, `src/share.rs` tests, `web/src/url.test.ts`

**Interfaces:**
- Produces: `Weights.slope_down`. Uphill bands are weighted by `slope` and descent bands by `descent_strength()`.

- [ ] **Step 1: Write failing tests.** `slope_down_weights_only_descent_bands` in `tests/cost.rs`: with `slope: 0, slope_down: Some(2), downhill: -1`, a steep descent edge costs more than flat and a steep ascent edge equals flat. `slope_down_absent_matches_slope`: `None` gives the same cost as `Some(slope)` on a descent edge. In `share.rs`: a `w=` with 11 entries decodes without `slope_down`, and one with 12 carries it. In `url.test.ts`: round-trip with `slope_down: 2`, and an 11-entry `w=` decodes with `slope_down` undefined. Extend `min_cost_per_m_stays_admissible_for_every_slope_preference` with `slope_down` values.
- [ ] **Step 2: Run** `cargo test` and `node --test src/url.test.ts` → FAIL.
- [ ] **Step 3: Implement** as listed in Files.
- [ ] **Step 4: Run** the tests → PASS. Run `just check`.
- [ ] **Step 5: Commit** `jj commit -m "feat: separate downhill strength slope_down; old links unchanged (ADR 0012)"`

### Task 7: Signed strength math

**Files:**
- Create: `web/src/routes/signed.ts`, `web/src/routes/signed.test.ts`
- Modify: `web/src/routes/multipliers.ts` (keep `scrub`/`parseNumber`, which `ScrubField` uses; delete the rest once Task 8 stops importing it)

**Interfaces (all pure):**
- `export const MAX_N = 100`
- `export type Row = "official" | "surface" | "forest" | "urban" | "traffic" | "view" | "uphill" | "downhill" | "technical"`
- `export function posToN(p: number): number` takes slider position p ∈ [−1, 1] and returns `sign(p)·(101^|p| − 1)`. `export function nToPos(n: number): number` is its inverse.
- `export function tidyN(n: number): number` rounds to one decimal when |n| < 10, otherwise to a whole number, and returns exactly 0 when |n| < 0.05.
- `export function nOf(w: Weights, row: Row): number`: the row's factor `M` (its key factor raised to the weight, or for shape rows the blended key band raised to its strength) shown as `sign·(max(M, 1/M) − 1)`. Keys, copied from `src/cost.rs`: surface 2.0, official 0.7, forest 0.9, urban 2.0, traffic 2.0, view 0.7. Uphill avoid 1.8, seek 0.9 (`ASCENT_FACTORS`). Downhill avoid 2.5, seek 0.9 (`DESCENT_FACTORS`). Technical avoid 1.4, seek 1.4 (`TECH_FACTORS`). The shape blend is `1 + (key − 1)·min(1, |shape|)`, the same as `blend()` in Rust. Downhill uses `slope_down ?? slope`.
- `export function withN(w: Weights, row: Row, n: number): Weights`. Plain rows set `w[row] = sign(n)·ln(1+|n|)/|ln key|`. Shape rows set the shape to `sign(n)`, and the strength (`slope`, `slope_down` or `tech`) to `ln(1+|n|)/|ln key_side|`.
- `export const penaltyN`: `{ repeat: (f) => n, avoid: (f) => n, prefer: (f) => n }` plus inverses `repeatOf(n)`, `avoidOf(n)`, `preferOf(n)`. Factor `1 + |n|`: avoid gives `1+|n|`, prefer gives `1/(1+n)`; repeat is clamped to ≥ 0.01.
- Plain sign check: positive `w` prefers on all six plain rows (verified: official/forest/view keys < 1, surface/urban/traffic keys > 1, and the row names are the "good" side), so `sign(n) = sign(w)` there.

- [ ] **Step 1: Write failing tests** in `signed.test.ts`:
  - "curve": `posToN(0) === 0`, `posToN(1) ≈ 100`, `posToN(-1) ≈ -100`, `nToPos(posToN(0.37)) ≈ 0.37`.
  - "defaults read back": `nOf(DEFAULT_WEIGHTS, "surface") ≈ 1`, `"official" ≈ 0.43`, `"forest" ≈ 0.11`, `"downhill" ≈ -1.5`, `"uphill" === 0`, `"technical" ≈ -0.4`, `"view" === 0`.
  - "round trip": for every row and n in `[-100, -4, -0.5, 0, 0.5, 4, 100]`, `nOf(withN(DEFAULT_WEIGHTS, row, n), row) ≈ n`.
  - "fractional shape": `nOf({...DEFAULT_WEIGHTS, uphill: -0.5, slope: 1}, "uphill") ≈ -0.4` (blend 1.4 → n = −0.4).
  - "ends stay valid": for every row, `withN(..., ±100)` gives plain weights in [−100, 100], strengths in [0, 100] and shapes in {−1, 0, 1}; `repeatOf(99.5) >= 0.01`; `preferOf(100) >= 0.001`.
  - "penalties": `penaltyN.repeat(5) === -4`, `penaltyN.avoid(5) === -4`, `penaltyN.prefer(0.5) === 1`, and back.
  - "tidy": `tidyN(3.14159) === 3.1`, `tidyN(42.6) === 43`, `tidyN(0.04) === 0`.
- [ ] **Step 2: Run** `node --test src/routes/signed.test.ts` → FAIL.
- [ ] **Step 3: Implement** `signed.ts`. Import `Weights` as a type and `DEFAULT_WEIGHTS` only in the test via a literal copy, since `state.ts` doesn't load under node.
- [ ] **Step 4: Run** the tests → PASS.
- [ ] **Step 5: Commit** `jj commit -m "feat(web): signed −100…+100 strength scale for preferences (ADR 0012)"`

### Task 8: Prototype both slider designs and wire them into Preferences

Load the `impeccable` skill first; `.impeccable/surfaces/web-src-app-tsx.md` and `DESIGN.md` are the visual contract.

**Files:**
- Create: `web/src/components/sliders/scale.ts`, `scale.test.ts`, `CentreSlider.tsx`, `RulerSlider.tsx`, `Slider.tsx` (picks one: `?slider=ruler` in the URL, else centre; dev-only switch, removed in Task 9)
- Modify: `web/src/components/Preferences.tsx` (rows and Advanced use `Slider`; `Value` shows `tidyN` signed with a `data-w` of avoid/off/prefer; the Gradient panel has Uphill + Downhill, Technical has Harder grades; `Mult`, `Shape` and the Strength controls go; `ACTS_ON` becomes one hint per row for what + and − mean)
- Modify: `web/src/styles.css`

**Interfaces:**
- `scale.ts` (pure): `export interface SliderScale { min: number; max: number; toPos(v: number): number; fromPos(p: number): number }` with pos ∈ [0, 1].
  - `signedScale(lo = -100, hi = 100)` maps through `nToPos`/`posToN`, keeps 0 at the position of 0, and snaps to 0 within 0.02 of it.
  - `linearScale(min, max, step)`.
- Both slider components share one props type: `{ label: string; value: number; scale: SliderScale; format: (v: number) => string; onCommit: (v: number) => void; tone?: "signed" | "plain" }`. `role="slider"` with `aria-valuenow`/`aria-valuetext`; arrow keys ±0.01 pos (Shift ±0.1), Home/End. It commits once per gesture, as `ScrubField` does, so the live refresh (ADR 0091) runs once. `touch-action: pan-y` so a vertical swipe still scrolls the sheet. Signed tone: avoid side and prefer side use the existing avoid/prefer colours, fill from the zero position.
- Rows: the six plain rows use `signedScale()` with `nOf`/`withN`. Uphill, Downhill and Harder grades use `signedScale()`. Running a trail twice uses `signedScale()` with `repeatOf`. Inside avoid areas uses `signedScale(-100, 0)`; inside prefer areas uses `signedScale(0, 100)`. Stem uses `linearScale(0, 5000, 10)` and overlap `linearScale(0, 1, 0.01)`, both plain tone with their unit.

- [ ] **Step 1: Write failing tests** in `scale.test.ts`: `signedScale().toPos(0) === 0.5`; `signedScale(-100, 0).toPos(0) === 1`; `signedScale().fromPos(0.51) === 0` (snap); `fromPos(toPos(v)) ≈ v` for v in `[-100, -3, 0, 7, 100]`; `linearScale(0, 5000, 10).fromPos(0.12345) === 620`.
- [ ] **Step 2: Run** `node --test src/components/sliders/scale.test.ts` → FAIL.
- [ ] **Step 3: Implement** `scale.ts`, then build both designs with impeccable (centre-fill track; sliding ruler with a fixed centre needle and momentum), then rewire `Preferences.tsx`.
- [ ] **Step 4: Run** the tests → PASS. Run `just check`. In the browser at 390×844 and desktop, with `?slider=ruler` and without: every row starts at the value `nOf` gives for the defaults. Dragging to the far right reaches +100 and the request succeeds (no 400). One drag sends one refresh. A vertical swipe over a slider scrolls the sheet. Keyboard works.
- [ ] **Step 5: Commit** `jj commit -m "feat(web): signed preference sliders, centre-fill and ruler prototypes (ADR 0012)"`
- [ ] **Step 6: Stop and ask the owner** to try both on a phone and pick one (Q28). Don't start Task 9 before the answer.

### Task 9: Keep the chosen slider, update docs

**Files:**
- Delete: the losing slider component and `Slider.tsx`'s URL switch (import the winner directly)
- Modify: `web/src/routes/multipliers.ts`, `multipliers.test.ts` (drop exports nothing imports any more)
- Modify: `docs/design.md` (route JSON `in_tlm`, `slope_down`, edit mode, sliders), `docs/layers.md` (swisstopo modes), `DESIGN.md` (slider, three-way control, Done button), `GLOSSARY.md` (edit mode, mark gaps, signed strength), `docs/brief.md` (Q28 out of the open list), and a new ADR recording the pick

- [ ] **Step 1:** Delete the loser and the dead exports. Run `just check` → PASS; any import of a deleted name fails typecheck here.
- [ ] **Step 2:** Update the docs and write the ADR for the owner's pick.
- [ ] **Step 3: Commit** `jj commit -m "chore(web): keep the <chosen> slider; docs for ADR 0009–0012"`
