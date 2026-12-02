# Map and Editing Polish Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Six owner requests: marked trails above loops with a tappable trail popup, a findable Edit/Done, edits that only re-route the touched legs, no Towns overlay, visible 80 km cap, and must-pass/must-not-pass as the menu's default areas.

**Architecture:** Mostly client (`web/`). Item 3 also changes the server. `/api/route` gets an optional `keep` (one polyline or `null` per leg). The server re-routes each kept leg with A* restricted to the graph edges that lie on that polyline, so an untouched leg comes back unchanged and its stats are computed the normal way.

**Tech Stack:** Rust (axum) server, SolidJS 2 + MapLibre GL 6 client, `node --test` for client unit tests, `cargo test`.

**Spec:** the owner's request of 2026-12-01 (six items) plus their answers, restated here as the spec:

1. With Marked trails on, trails draw **above** the loops. Tapping the **already-selected** loop opens the marked-route popup (outside edit mode, ADR 0140). Tapping a candidate still selects it. The selected loop is drawn as a **hollow tube**: two thin edges with a gap (`line-gap-width`), and the marked trail shows inside the gap. The edges carry the Color-by colors. Applies only while Marked trails is on.
2. "Edit" moves into the route card header next to GPX/link. While editing, it inverts to an ink "Done" in the same spot. A full-width ink edit bar at the map top reads `Editing <loop name> · <hint>` with a Done button. It replaces the `.edit-done` pill and is the only Done visible on phones. Esc also exits.
3. Inserting via C between A and B re-routes only A→C and C→B. Moving via i re-routes only the legs touching i. Removing via i re-routes only the merged leg. Every other leg keeps its geometry. Settings changes still re-route everything.
4. Remove the "Towns" overlay (client only; the server tile layer and `town.bin` stay, because the "Away from towns" weight uses them).
5. Custom distance above 80 km: show "Max 80 km" under the field as soon as the typed value exceeds 80. On blur/Enter the value snaps to 80, and 80 is used.
6. The context menu's default area actions become "Must pass here" (prefer, hard) and "Must not pass here" (avoid, hard). Soft areas stay reachable via "Make soft".

## Global Constraints

- Version control is jj only: `jj status`, `jj diff`, `jj commit -m "..."`. Never git.
- Each settled decision gets a new ADR in `docs/adr/` (next free: 0030), written in the task that implements it. `docs/decisions.md` is read-only.
- DESIGN.md rules hold: square corners, pressable things drawn in ink, selection shown by inverting to ink with paper text, signal red only for the active loop and the primary action, US English.
- Copy is fixed as written in the spec above ("Max 80 km", "Must pass here", "Must not pass here", "Done", "Edit").
- Client tests: `node --test web/src/<path>.test.ts`; typecheck: `cd web && npm run typecheck`; server: `cargo test`, full gate `just check`.

## Review Focus

1. **A kept leg whose polyline no longer matches the graph** (graph assembled differently, old share link): the leg must fall back to normal A*, not fail the edit. Test in Task 1 (`keep_falls_back_when_polyline_off_graph`).
2. **A loop that crosses or retraces itself** (out-and-back stem): a kept leg must not shortcut through another leg's edges. Each leg gets its own corridor. Test in Task 1 (`kept_leg_ignores_other_legs_edges`).
3. **Undo after a keep-edit, and editing a copy repeatedly:** `keep` comes from the route as it is *now*, so the slices must use the current geometry and waypoints. Test in Task 2 (`keepAfter` on a copy's coords).
4. **Hostile or huge `keep` payloads** (wrong length, 1e6 points): 422, never a panic or a long scan. Test in Task 1 (`keep_wrong_length_is_422`, cap check).
5. **`line-gap-width` together with `line-gradient`** (Color-by on the tube edges) must render. MapLibre supports both on one layer, but verify by eye in Task 3. If it fails, the tube edges fall back to the plain selected color, and that goes in the ADR.

---

### Task 1: Server — `/api/route` keeps untouched legs

**Files:**
- Modify: `src/route.rs` (A* core gains an edge predicate; new corridor builder)
- Modify: `src/server.rs:131-295` (`RouteRequest.keep`, validation, per-leg dispatch)
- Modify: `docs/design.md` (`/api/route` row in the API table)
- Create: `docs/adr/0030-edits-keep-untouched-legs.md`
- Test: `#[cfg(test)]` in `src/route.rs` and `src/server.rs` (existing modules)

**Interfaces:**
- Produces (Rust): `pub fn route_within_cancellable(g: &Graph, p: &Profile, start: Snap, end: Snap, allowed: &Visited, cancel: &AtomicBool) -> Result<Option<Route>, Cancelled>`. It is the same A* as `route_cancellable` with an empty `visited`, except that edges not in `allowed` are skipped. The start and end snap edges are always allowed.
- Produces (Rust): `pub fn leg_corridors(g: &Graph, legs: &[Option<&[[f64; 2]]>]) -> Vec<Option<Visited>>`. Built in **one pass over all edges**. Key each polyline vertex as `((lon*1e6).round() as i64, (lat*1e6).round() as i64)`, which is the rounding `route_json` uses. An edge belongs to leg k iff every point of `g.edge_geometry(e)` has a key in leg k's key set.
- Produces (HTTP): `POST /api/route` body may carry `"keep": [ [[lon,lat],…] | null, … ]`. It is omitted or empty for "route every leg". Otherwise its length is `waypoints.len() - 1`. Response shape is unchanged.

- [ ] **Step 1: Write the failing tests**

In `src/route.rs` tests (build graphs with `GraphWriter` as the existing tests do):
- `route_within_follows_corridor`: a square A–B–C–D where A→C direct via B is cheapest. With `allowed` = edges of A–D–C, the result's steps are exactly those edges.
- `kept_leg_ignores_other_legs_edges`: a figure-eight where leg 0's corridor and leg 1's corridor share a node. Leg 0 routed within its own corridor never uses a leg-1 edge.
- `leg_corridors_matches_route_geometry`: route any path, feed `route_geometry` rounded to 1e-6 back in, and assert the corridor contains exactly that path's edges.

In `src/server.rs` tests (next to the existing `/api/route` test at ~line 1007):
- `keep_reuses_given_leg`: route 3 waypoints, take the response geometry, and split it at the waypoint indices. Post again with waypoint 1 moved and `keep: [null, null]` vs `keep: [null, <leg-1 slice>]`. Assert leg 1's coordinates are identical to the old slice in the second response.
- `keep_falls_back_when_polyline_off_graph`: a `keep` slice of points 1 km away from any edge. The response is 200 and equals the no-keep route.
- `keep_wrong_length_is_422`: 3 waypoints with `keep` of length 1 → 422 `"keep must have one entry per leg"`.
- `keep_too_many_points_is_422`: more than 50 000 points summed over all slices → 422 `"keep too large"`.

- [ ] **Step 2: Run to see them fail**

Run: `cargo test keep_ route_within leg_corridors`
Expected: compile errors (functions and field missing).

- [ ] **Step 3: Implement**

`route.rs`: pull the A* body of `route_cancellable` into a private core taking `allowed: Option<&Visited>`. `route_cancellable` passes `None`; `route_within_cancellable` passes `Some`. No behavior change for existing callers. `leg_corridors` as specified above.

`server.rs`: `#[serde(default)] keep: Vec<Option<Vec<[f64; 2]>>>` on `RouteRequest`. Validate after the waypoint checks, using the errors named in Step 1. Then compute `corridors = leg_corridors(g, …)` and call `route_legs_with_cancellable` with the same `mark`/`hold` as `route_via_cancellable`. The leg closure is: kept leg i → `route_within_cancellable` with corridor i, and on `Ok(None)` fall back to `route_cancellable`. Unkept → `route_cancellable`. The leg closure needs the leg index: if `route_legs_with_cancellable`'s `leg` callback has none, track it with a `Cell<usize>` counter in the closure. Do not change that function's signature.

- [ ] **Step 4: Run tests**

Run: `just check`
Expected: all pass, clippy clean.

- [ ] **Step 5: ADR + docs + commit**

ADR 0030 (source: owner, 2026-12-01): "Edits re-route only the legs they touch: insert → the two new legs, move → the two legs at the via, remove → the merged leg. Every other leg keeps its geometry through `/api/route`'s `keep`. Settings changes re-route everything. Refines ADR 0137/0011." Update the `/api/route` row in `docs/design.md`.

```bash
jj commit -m "feat(server): /api/route keeps given legs (ADR 0030)"
```

---

### Task 2: Client — send `keep` on via edits

**Files:**
- Modify: `web/src/routes/geo.ts` (add `legSlices`, `keepAfter`)
- Modify: `web/src/api.ts:37-46` (`routeVia` gains `keep`)
- Modify: `web/src/state.ts:186-189, 398` (`reroute`/`editWaypoints` pass `keep`)
- Modify: `web/src/components/MapView.tsx:96-108` (the three handlers)
- Test: `web/src/routes/geo.test.ts`

**Interfaces:**
- Consumes: Task 1's `keep` body field.
- Produces: `legSlices(coords: readonly (readonly number[])[], wps: readonly LatLon[]): [number, number][][]`. There is one slice per leg, split at `waypointIndices` with both ends inclusive, and each point is `[lon, lat]` (z dropped).
- Produces: `type ViaEdit = { insert: number } | { move: number } | { remove: number }`. `insert` is the leg index; `move`/`remove` is the waypoint index.
- Produces: `keepAfter(slices: [number, number][][], e: ViaEdit): ([number, number][] | null)[]`, with length equal to the *new* waypoint count − 1.
- Produces: `routeVia(…, signal?, keep?: ([number, number][] | null)[])` (last param, omitted from the body when undefined). Also `editWaypoints(id, wps, keep?)`.

- [ ] **Step 1: Write the failing tests** in `geo.test.ts`

```ts
test("keepAfter insert nulls the split leg into two", () => {
  const s = [[[0, 0], [1, 0]], [[1, 0], [2, 0]], [[2, 0], [0, 0]]] as [number, number][][];
  assert.deepEqual(keepAfter(s, { insert: 1 }), [s[0], null, null, s[2]]);
});
test("keepAfter move nulls both legs at the via", () => { /* 3 legs, move: 1 → [null, null, s[2]] */ });
test("keepAfter remove merges into one null leg", () => { /* 3 legs, remove: 1 → [null, s[2]] */ });
test("legSlices splits at waypoints, ends inclusive, [lon,lat] only", () => { /* coords with z; 3 wps → 2 slices sharing the middle point */ });
test("legSlices on an edited copy uses its current waypoints", () => { /* wps not at coord vertices: uses waypointIndices' nearest */ });
```

- [ ] **Step 2: Run to see them fail**

Run: `node --test web/src/routes/geo.test.ts`
Expected: FAIL, `keepAfter is not a function`.

- [ ] **Step 3: Implement** the two helpers, then wire them up. In `MapView.tsx` each handler builds `keepAfter(legSlices(r.geometry.coordinates, r.waypoints), edit)` and passes it as `editWaypoints`'s third arg. `reroute` forwards `keep` to `routeVia`. The settings-refresh `reroute` in `requests.ts:311` and the share-link restore at `state.ts:500` pass **no** keep.

- [ ] **Step 4: Run tests + typecheck**

Run: `node --test web/src/routes/geo.test.ts && cd web && npm run typecheck`
Expected: PASS, no type errors.

- [ ] **Step 5: Manual check, then commit**

`just dev`: generate a loop, enter edit mode, tap the line far from the start. Only the tapped stretch changes. Then Undo and move a via. Only its two legs change.

```bash
jj commit -m "feat(web): via edits keep untouched legs (ADR 0030)"
```

---

### Task 3: Marked trails above loops, tube style, tap for trail info

**Files:**
- Modify: `web/src/map/controller.ts` (`addRouteLayers` end ~line 615, `setOverlay` ~569, click handler ~260)
- Create: `docs/adr/0031-marked-trails-above-loops.md`

**Interfaces:**
- Consumes: existing `showInfo(p)`, `visible(layer)`, `editOn`.
- Produces: `private setTube(on: boolean)` in `MapController`. It sets `line-gap-width` and `line-width` on `route-casing`, `route-selected`, `route-cost`.

- [ ] **Step 1: Layer order.** At the end of `addRouteLayers`, `moveLayer("overlay-trails-waymarked", "start-point")` then `moveLayer("overlay-trails", "start-point")`. Trails then sit above all route lines and below every marker and handle. Fix the "Order:" comment in `buildStyle`.

- [ ] **Step 2: Tube.** `setTube(true)`: `route-selected` and `route-cost` get `line-width` 2.5 and `line-gap-width` interpolated 4 @z10 → 6.5 @z15 (the current core width). `route-casing` gets `line-width` 2 with the same gap plus 2.5×2. That gives a white hairline outside each colored edge for contrast. `setTube(false)` restores today's paint values exactly; keep them in one const shared with `addRouteLayers`. Call it from `setOverlay` when `id === "trails"`, and once after `addRouteLayers` from the trails layer's current visibility. Candidates are unchanged.

- [ ] **Step 3: Tap.** In the `click` handler, before `onRouteClick`: if `!this.editOn && this.visible("overlay-trails") && hits.some(f => f.properties?.id === this.selected)`, call `handlers.onMapClick?.(lngLat, e.point)`. That runs MapView's existing gating (picking start/stop, travel tip) and ends in `showInfo`. Otherwise keep the current behavior.

- [ ] **Step 4: Verify by eye** (`just dev`, Switzerland, zoom 14). Check Marked trails on/off with Color by = Mapped way, Elevation, and None. Look for: the trail is visible inside the tube, the edges are colored, and handles and markers sit above the trails. Tapping the selected loop on a trail shows the popup; tapping a grey candidate selects it; in edit mode, tapping adds a via. If `line-gradient` + `line-gap-width` does not render, use the plain selected color for the edges and say so in the ADR (Review Focus 5). Then `cd web && npm run typecheck`.

- [ ] **Step 5: ADR + commit**

ADR 0031 (source: owner, 2026-12-01): trails above loops; tube style only while Marked trails is on; a blue/white style was rejected because blue trails would mix with it; selected-loop tap → trail popup, candidate tap → select. Refines ADR 0029.

```bash
jj commit -m "feat(web): marked trails above loops, tube style, trail info on the selected loop (ADR 0031)"
```

---

### Task 4: Edit entry in the card header, edit bar on the map

**Files:**
- Modify: `web/src/components/RouteCard.tsx:52-80` (header button; remove the old `edit-btn` and in-card hint)
- Modify: `web/src/components/MapView.tsx:204` (pill → bar; Esc listener)
- Modify: `web/src/styles.css:376-381` (`.edit-btn`/`.edit-done` → `.rc-edit`, `.edit-bar`)
- Create: `docs/adr/0032-edit-entry-and-exit.md`

**Interfaces:**
- Consumes: `editMode`/`setEditMode` (state), `loopLabel(routes(), r, ab)` (`web/src/routes/copies.ts`) for the bar's name, `narrow()`/`setSnap` as RouteCard uses them now.

- [ ] **Step 1: Header toggle.** In `.rc-head`, after the link button and before the score, add a button. Off: Pencil icon + "Edit", ink outline like `.icon-btn` but with a label. On: Check icon + "Done", inverted (ink fill, paper text), `aria-pressed="true"`. Clicking Edit keeps today's behavior (`setEditMode(true)`, phone sheet to peek). Hidden under `DEV_ROUTE` as now. Delete the old link-button and the `edit-hint` paragraph (the hint moves to the bar).

- [ ] **Step 2: Map edit bar.** Replace `<button class="edit-done">` with `<div class="edit-bar" role="status">`. It contains `Editing <strong>{name}</strong> · {hint}` and a `Done` button. Use the existing narrow/desktop hint strings from RouteCard. Styling: full width of the map area at top (`left/right: var(--edge)`, top as `.edit-done` now), ink ground, paper text, square, 13px, one row on desktop that wraps to two on phones, Done drawn as a paper-on-ink inverted button. It must not cover the layers card or the attribution. Check both at 375 px and 1280 px.

- [ ] **Step 3: Esc.** While `editMode()`, a `keydown` Escape on `document` calls `setEditMode(false)`, unless the focus is in an input or a menu is open (the MapMenu already owns Escape when open).

- [ ] **Step 4: Verify.** `cd web && npm run typecheck`, then look at it: `.claude/skills/impeccable/scripts/impeccable shot` (or `just dev`) at phone and desktop widths, in edit mode and out of it.

- [ ] **Step 5: ADR + commit**

ADR 0032 (source: owner, 2026-12-01, impeccable recommendation accepted): Edit/Done toggle in the route card header; ink edit bar with hint and Done at the map top; Esc exits. Refines ADR 0011's "Done on the map".

```bash
jj commit -m "feat(web): Edit/Done in the route card header, edit bar on the map (ADR 0032)"
```

---

### Task 5: Remove the Towns overlay

**Files:**
- Modify: `web/src/map/basemaps.ts` (drop the `town` OVERLAYS entry and `TOWN_SOURCE`; keep `heatSource` for roads)
- Modify: `web/src/map/controller.ts:10,131,162` (import, source, layer)
- Modify: `web/src/components/LayersCard.tsx:18` (swatch)
- Create: `docs/adr/0033-drop-towns-overlay.md`
- Test: `web/src/map/basemaps.test.ts`

- [ ] **Step 1: Failing test** in `basemaps.test.ts`: `test("no Towns overlay", () => assert.ok(!OVERLAYS.some((o) => o.id === "town")))`.
- [ ] **Step 2:** `node --test web/src/map/basemaps.test.ts` → FAIL.
- [ ] **Step 3:** Remove the three client pieces. A stored overlay list that still holds `"town"` must not break anything. `setOverlay` already ignores ids without layers; check the place that restores overlays from storage/URL filters unknown ids or tolerates them.
- [ ] **Step 4:** Run the test and `cd web && npm run typecheck` → PASS.
- [ ] **Step 5:** ADR 0033 (owner: "fairly useless"; server `/api/tiles/town` and `town.bin` stay for the "Away from towns" weight), then `jj commit -m "feat(web): drop the Towns overlay (ADR 0033)"`.

---

### Task 6: 80 km cap feedback

**Files:**
- Modify: `web/src/components/QueryCard.tsx:121-128`
- Create: `docs/adr/0034-distance-cap-feedback.md`

- [ ] **Step 1:** Add a local `over` signal. In `onInput`, set `over(v > 80)`, and keep setting the distance only when `minDist() ≤ v ≤ 80`. Add `onChange` (fires on blur/Enter): if `v > 80`, `setDistanceKm(80)`, write `"80"` back to `e.currentTarget.value`, and clear `over`. Under the segment row, `<Show when={over()}><p class="qnote warn" role="status">Max 80 km</p></Show>`, reusing the existing `qnote warn` style.
- [ ] **Step 2: Verify:** `cd web && npm run typecheck`. In the browser: type 95 and "Max 80 km" appears; Tab out and the field shows 80, the note goes away, and 80 is used for Find loops. Type 50 and there is no note.
- [ ] **Step 3:** ADR 0034, then `jj commit -m "feat(web): show and snap to the 80 km cap (ADR 0034)"`.

---

### Task 7: Must pass / Must not pass as the menu's default areas

**Files:**
- Modify: `web/src/state.ts:365-367` (`addZone` gains `hard`)
- Modify: `web/src/components/MapMenu.tsx:85-91`
- Create: `docs/adr/0035-hard-areas-by-default.md`

**Interfaces:**
- Produces: `addZone(p: LatLon, kind: "avoid" | "prefer" = "avoid", hard = false)`. The new zone gets `hard` only when true.

- [ ] **Step 1:** Change `addZone` as above. The menu's two fallback buttons become "Must pass here" (CircleDot, `addZone(p, "prefer", true)`) and "Must not pass here" (CircleSlash, `addZone(p, "avoid", true)`). "Must pass here" is also disabled when `zones().filter(isMust).length >= MAX_MUST`, with `<small>At most {MAX_MUST} must-pass areas</small>`. For consistency, the existing toggle's "Never cross" sub-label becomes "Must not pass". "Remove … area" reads "Remove must-pass area" / "Remove must-not-pass area" for hard zones, and keeps today's wording for soft ones.
- [ ] **Step 2: Verify:** `cd web && npm run typecheck`. In the browser: right-click → Must pass here. A solid-edged green area appears and loops regenerate through it. Right-click it → "Make soft" gives a dashed edge. Check the same for Must not pass.
- [ ] **Step 3:** ADR 0035, then `jj commit -m "feat(web): must pass / must not pass as the default area actions (ADR 0035)"`.

---

---

### Task 8: Editing settings cancels the first search

Owner, 2026-12-01: "When using the initial \"Find loops\", adjusting the distance or climb while the route is generating does not cancel the search. It should cancel the search if the settings are edited. This should also cancel the request on the backend." Owner chose **cancel only**: abort and return to the idle query. The user presses Find loops again; there is no automatic restart.

Cause: `settingsChanged()` returns early while no loops exist (`web/src/requests.ts:223`), and the distance setter (`web/src/state.ts:76`) is a raw signal the controller never hears about. The backend already stops when the client aborts: `CancelGuard` sets the cancel flag when axum drops the `generate_loops` future (`src/server.rs` ~146-161, ~397-404). So no server change is needed, but Step 1 pins it.

**Files:**
- Modify: `web/src/requests.ts` (`settingsChanged`, new `setDistance`)
- Modify: `web/src/state.ts` (export the controller's `setDistance` for UI use; the raw `setDistanceKm` stays for internal snaps and URL restore)
- Modify: `web/src/components/QueryCard.tsx` (distance chips and the custom input call `setDistance`)
- Test: `web/src/requests.test.ts`; `tests/api.rs` only if no test already covers disconnect → cancel
- Create: `docs/adr/0036-settings-cancel-first-search.md`

**Interfaces:**
- Produces: `setDistance(km: number)` on the request controller, re-exported from `state.ts`. No-op when equal; otherwise sets the distance via `deps.setDistanceKm` and calls `settingsChanged()`.
- Behavior: `settingsChanged()` with no loops shown and a first search in flight (`findSlot.active`) → `findSlot.abort()`, `setStatus("idle")`, no new search scheduled. With loops shown, unchanged (debounced live refresh). With no loops and nothing in flight, no-op.
- Programmatic distance snaps (the A→B direct snap in `syncDirect`, URL/share restore) keep using raw `setDistanceKm` and **never** cancel.

- [ ] **Step 1: Failing tests** in `requests.test.ts`, in the style of "editQuery immediately aborts in-flight generate":
  - `editing climb during the first search cancels it`: `findRoutes()` then `setClimb({ m: 500 })`. The signal is aborted, status is `"idle"`, `queryOpen` stays true, `errorMsg` is null after `await p`, and `generateCalls.length` stays 1, even after 300 ms (no restart).
  - `editing distance during the first search cancels it`: the same with `ctl.setDistance(20)`, and the harness distance is 20.
  - `setDistance with loops shown schedules a refresh`: routes set via `setRoutesState`. After 300 ms there are 2 generate calls.
  - `setDistance to the same value does nothing`.
  - Check `tests/api.rs` for a test that dropping a `/api/generate` request trips the cancel flag. If one exists, note it in the report. If none exists and it is cheap with the existing `router()` helper, add one. Otherwise state in the report how the CancelGuard path was verified by reading.
- [ ] **Step 2:** `node --test web/src/requests.test.ts` → the new tests FAIL.
- [ ] **Step 3: Implement** per Interfaces. In QueryCard, the preset chips' `onClick` and the custom input's `onInput`/`onChange` call `setDistance` instead of `setDistanceKm`. Check every other UI-driven distance setter in `web/src` (grep `setDistanceKm(`) and switch it to `setDistance` only if a user gesture triggers it.
- [ ] **Step 4:** `node --test web/src/*.test.ts web/src/**/*.test.ts` and `cd web && npm run typecheck` → PASS.
- [ ] **Step 5:** ADR 0036 (owner: cancel only, no auto-restart; the backend stops through the existing CancelGuard), then `jj commit -m "fix(web): editing settings cancels the first search (ADR 0036)"`.

## Final check

- [ ] `just check` and `cd web && npm run typecheck` pass; all `node --test web/src/**/*.test.ts` pass.
- [ ] `just smoke` passes.
- [ ] `GLOSSARY.md`: add "must-pass area" / "must-not-pass area" if missing.
