# A→B Routes Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Besides loops, generate A→B routes from a start through ordered stops to a finish, at a distance ≥ the direct route, with detours filling the extra distance.

**Architecture:** `generate()` gets an optional ordered `stops` list. Empty = today's loop code. Non-empty = a new path branch that routes the direct path start → stops, then seeds detour vias off the longest legs. It reuses `seed()` (made generic over where vias go and how they are routed) and the shared rank/filter/dedup tail. The client adds a mode signal, a stop list, a debounced `/api/route` call for the direct distance, presets derived from it, `e=` in share links, and a mode switch + stop list UI designed with impeccable.

**Tech Stack:** Rust (axum, rayon), Solid 2 + MapLibre (Vite), `node --test` for pure TS, `cargo test`, `just check`.

**Spec:** `docs/adr/0014-a-to-b-routes.md` and `docs/adr/0015-a-to-b-limits.md` (owner, 2026-11-30).

## Global Constraints

- Version control is jj only (`jj commit -m`), never git.
- Stops visit in list order; the last stop is the finish (ADR 0014).
- Direct distance = length of `/api/route` through start + stops under the current settings (ADR 0014).
- A→B presets: Direct, ×1.25, ×1.5; the custom input rejects values below Direct (ADR 0014).
- `MAX_STOPS = 8` (ADR 0015). Server and client both enforce it.
- Must-pass areas in A→B join the stop sequence where they add the least straight-line distance (ADR 0015).
- Stops persist in localStorage across mode switches (ADR 0015).
- Server error for a too-short distance must contain `need at least <km> km`; the client's `Use N km` button parses that (`QueryCard.tsx`).
- Distances are capped at 80 km in both modes (ADR 0015); presets above 80 km are dropped, the custom input max stays 80.
- Old share links (no `e=`) open as loops, unchanged.
- Every UI change goes through the `impeccable` skill against `.impeccable/surfaces/web-src-app-tsx.md`.
- Settled owner decisions → new ADR in `docs/adr/` in the same turn; `docs/decisions.md` is closed.

## Review Focus

1. **Finish next to the start** (A→B where B ≈ A, direct ≈ 0): should behave like a short open route, not divide by zero or snap error. Test in Task 1 (`stops_close_to_start_still_route`).
2. **Distance below direct reaching the server** (stale min, share link, custom input race): a clear `need at least X km` error with the `Use X km` button, not an empty result. Tests in Task 1 (`too_short_is_an_error_with_min`) and Task 2.
3. **Stop off-network or on an island**: names which stop (`no trail near stop 2`), not a generic failure. Test in Task 2.
4. **Editing an A→B route in edit mode**: removing vias must stop at 2 waypoints (start, finish), not at 3 as loops do; the finish has no handle. Covered in Task 5 step 3.
5. **Mode switch while routes are shown**: switching drops the old routes (like "Change") so a loop isn't shown as an A→B result or vice versa. Covered in Task 5 (`setMode` calls `editQuery`).

---

### Task 1: A→B generation in the engine

**Files:**
- Modify: `src/generate.rs`
- Modify: every `GenerateRequest { .. }` literal (`grep -rn "GenerateRequest {" src tests`): add `stops: vec![]`
- Test: `tests/generate.rs`

**Interfaces:**
- Produces:
  - `GenerateRequest.stops: Vec<LatLon>` — empty = loop; else ordered stops, last = finish.
  - `GenerateError::StopUnreachable { index: usize }` (1-based stop number), `GenerateError::TooShort { min_m: f64 }`.
  - `pub const MAX_STOPS: usize = 8;`
  - `GeneratedRoute.waypoints` for A→B: `[req.start, interior points…, *req.stops.last()]` (free vias and interior stops moved onto the route with `on_route`).

- [ ] **Step 1: Write the failing tests** in `tests/generate.rs`, with a helper `fn ab(start: LatLon, stops: Vec<LatLon>, distance_m: f64) -> GenerateRequest` (as `req` plus `stops`):

```rust
#[test]
fn ab_route_starts_at_a_and_ends_at_b() {
    let g = grid(21, 200.0);
    let (a, b) = (at(400.0, 2000.0), at(3600.0, 2000.0));
    let routes = generate(&g, &ab(a, vec![b], 4000.0)).unwrap();
    assert!(!routes.is_empty());
    for r in &routes {
        let geom = route_geometry(&g, &r.route);
        let (f, l) = (geom[0], *geom.last().unwrap());
        assert!(haversine_m(LatLon { lat: f.0, lon: f.1 }, a) < 50.0);
        assert!(haversine_m(LatLon { lat: l.0, lon: l.1 }, b) < 50.0);
        assert_eq!(*r.waypoints.last().unwrap(), b);
    }
}

#[test]
fn ab_at_direct_distance_returns_the_direct_route() {
    let g = grid(21, 200.0);
    let routes = generate(&g, &ab(at(400.0, 2000.0), vec![at(3600.0, 2000.0)], 3200.0)).unwrap();
    assert_eq!(routes.len(), 1);
    assert!((routes[0].route.distance_m - 3200.0).abs() < 100.0);
}

#[test]
fn ab_extra_distance_adds_detours_that_hit_the_target() {
    let g = grid(31, 200.0);
    let routes = generate(&g, &ab(at(1000.0, 3000.0), vec![at(4000.0, 3000.0)], 6000.0)).unwrap();
    assert!(routes.iter().all(|r| r.distance_met));
    assert!(routes.iter().all(|r| r.route.distance_m > 5000.0));
}

#[test]
fn ab_visits_stops_in_order() {
    // B is west of the start, C east: in order the route goes west first.
    let g = grid(21, 200.0);
    let (a, b, c) = (at(2000.0, 2000.0), at(800.0, 2000.0), at(3200.0, 2000.0));
    let r = &generate(&g, &ab(a, vec![b, c], 3800.0)).unwrap()[0];
    let geom = route_geometry(&g, &r.route);
    let near = |p: LatLon| geom.iter().position(|q| haversine_m(LatLon { lat: q.0, lon: q.1 }, p) < 50.0).unwrap();
    assert!(near(b) < near(c));
}

#[test]
fn too_short_is_an_error_with_min() {
    let g = grid(21, 200.0);
    match generate(&g, &ab(at(400.0, 2000.0), vec![at(3600.0, 2000.0)], 2000.0)) {
        Err(GenerateError::TooShort { min_m }) => assert!((min_m - 3200.0).abs() < 100.0),
        other => panic!("expected TooShort, got {:?}", other.map(|v| v.len())),
    }
}

#[test]
fn stop_off_network_names_the_stop() {
    let g = grid(5, 200.0);
    let r = ab(at(400.0, 400.0), vec![at(600.0, 400.0), at(50_000.0, 0.0)], 5000.0);
    assert!(matches!(generate(&g, &r), Err(GenerateError::StopUnreachable { index: 2 })));
}

#[test]
fn stops_close_to_start_still_route() {
    let g = grid(21, 200.0);
    let a = at(2000.0, 2000.0);
    let routes = generate(&g, &ab(a, vec![at(2010.0, 2000.0)], 3000.0)).unwrap();
    assert!(routes[0].route.distance_m > 2000.0);
}

#[test]
fn ab_must_pass_area_joins_the_route() {
    let g = grid(21, 200.0);
    // Through the area the direct route is ~5.3 km; 6 km leaves room.
    let mut r = ab(at(400.0, 2000.0), vec![at(3600.0, 2000.0)], 6000.0);
    let must = at(2000.0, 3200.0);
    r.profile.exclude = vec![area(must, 150.0, ExclusionMode::Must)];
    let routes = generate(&g, &r).unwrap();
    let geom = route_geometry(&g, &routes[0].route);
    assert!(geom.iter().any(|q| haversine_m(LatLon { lat: q.0, lon: q.1 }, must) < 150.0));
}
```

- [ ] **Step 2: Run** `cargo test --test generate ab_ too_short stop` — Expected: compile FAIL (`stops` field, new variants missing).

- [ ] **Step 3: Implement in `src/generate.rs`**

  - Refactor, no behavior change for loops (existing tests must stay green):
    - `insert_vias(start, order, vias)` → `fn insert_between(fixed: &[Snap], extra: &[Snap]) -> Vec<Snap>`: cheapest straight-line insertion of each `extra` between consecutive `fixed` points, endpoints never move; returns the full sequence. The loop calls it with `[start, order…, start]` and strips the ends; the "no musts: keep seed order" early return stays in the loop caller.
    - `route_loop` → `fn route_seq(g, region, p, snaps: &[Snap], fixed: &[Snap], stem_from: Option<LatLon>) -> Option<Route>`; `stem_from: None` marks every edge as visited; `hold` covers every point in `fixed`. Loop passes `Some(start.pos)` and the musts.
    - `seed()` takes `ideal: impl Fn(f64) -> Vec<LatLon>` (via positions for scale `r`), `r0: f64`, and `assemble: impl Fn(&Profile, &[Snap]) -> Option<Route>` (free vias → full route) instead of `heading`/`bearings`/`musts`. The radius/pressure correction loop is unchanged. `Candidate.vias` keeps the free vias only.
    - The sort / ADR 0123 filter / overlap dedup tail of `generate` becomes `fn pick(cands, req, p) -> Result<Vec<Candidate>, GenerateError>`, used by both modes.
  - `generate`: after snapping the start, `if !req.stops.is_empty() { return generate_path(g, req, start); }`.
  - `fn generate_path(g, req, start: Snap) -> Result<Vec<GeneratedRoute>, GenerateError>`:
    1. Snap each stop like `must_passes` does (home component, traversable, `SNAP_LIMIT_M`); failure → `StopUnreachable { index: i + 1 }`.
    2. `seq = insert_between(&[start, stops…], &must_passes(..)?)`.
    3. `Region::new(g, p, start, (target + max straight distance start→any seq point) / 2.0)` — a point on a path of length D from A to B lies within (D + |AB|)/2 of A.
    4. `direct = route_seq(…, &seq, &seq[1..len-1], None)`; None → `StopUnreachable` of the first leg that fails (route legs one by one to find it).
    5. `direct > target·(1+TOLERANCE)` → `TooShort { min_m }`; `direct ≥ target·(1−TOLERANCE)` → `Ok(vec![direct])` with `distance_met: true`.
    6. Else seeds: the up to 3 longest legs of `seq` (straight line) × side ±1 × `DETOUR_SHAPES: [&[f64]; 4] = [&[0.5], &[0.25], &[0.75], &[0.3, 0.7]]` (via positions as fractions along the leg) = ≤ 24 seeds, in parallel like the loop seeds. A via sits at `a + t·(b−a) + side·r·n̂` (n̂ = leg normal, in `LocalProjection`). `r0 = sqrt(((L + extra/DETOUR)/2)² − (L/2)²)`, `L` = leg length, `extra = target − direct`; use `L.max(1.0)` so a finish next to the start works. `assemble` inserts the free vias into that leg and calls `route_seq(…, None)`.
       Comment: `// shortcut: detours only on the 3 longest legs, spread them over more legs if long stop lists look lopsided.`
    7. `pick`, then waypoints as in Interfaces.
  - `MAX_STOPS` is enforced by the server (Task 2), not here.

- [ ] **Step 4: Run** `cargo test` — Expected: all PASS, including the existing loop tests and `tests/bichelsee.rs`/`tests/churfirsten.rs`.

- [ ] **Step 5: Commit** `jj commit -m "feat(engine): A→B routes through ordered stops with detours (ADR 0014)"`

### Task 2: `/api/generate` and share previews take stops

**Files:**
- Modify: `src/server.rs` (`GenerateBody`, `compute_loops`), `src/share.rs` (`decode`)
- Test: `tests/api.rs`, `src/share.rs` tests

**Interfaces:**
- Consumes: Task 1's `stops`, `StopUnreachable`, `TooShort`, `MAX_STOPS`.
- Produces: `POST /api/generate` body field `stops: [{lat, lon}]` (optional, default `[]`). Errors (422): `"too many stops"` above `MAX_STOPS`; `"invalid coordinates"` for a bad stop; `"no trail near stop {n}"`; `"these stops need at least {km} km"` (same rounding as `MustPassTooFar`). Share `e=lat,lon;lat,lon` → `generate.stops`.

- [ ] **Step 1: Write the failing tests.** In `tests/api.rs` (using its `graph()`; the path is 46.9,7.4–7.402):

```rust
#[tokio::test]
async fn generate_ab_ends_at_the_last_stop() {
    let (s, v) = generate(Some(graph()), json!({"start": {"lat": 46.9, "lon": 7.4}, "stops": [{"lat": 46.9, "lon": 7.402}], "distance_m": 600})).await;
    assert_eq!(s, StatusCode::OK);
    let wps = v["routes"][0]["waypoints"].as_array().unwrap();
    assert_eq!(wps.last().unwrap()["lon"], json!(7.402));
}

#[tokio::test]
async fn generate_ab_too_short_names_the_minimum() {
    // Four back-and-forth legs of ~152 m: direct ~608 m, over 500 m × 1.1.
    let (s, v) = generate(Some(graph()), json!({"start": {"lat": 46.9, "lon": 7.4}, "stops": [{"lat": 46.9, "lon": 7.402}, {"lat": 46.9, "lon": 7.4}, {"lat": 46.9, "lon": 7.402}, {"lat": 46.9, "lon": 7.4}], "distance_m": 500})).await;
    assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(err(&v).contains("need at least"));
}

#[tokio::test]
async fn generate_ab_rejects_too_many_stops_and_names_off_network_stop() {
    let p = json!({"lat": 46.9, "lon": 7.402});
    let (s, v) = generate(Some(graph()), json!({"start": {"lat": 46.9, "lon": 7.4}, "stops": vec![p.clone(); 9], "distance_m": 5000})).await;
    assert_eq!((s, err(&v)), (StatusCode::UNPROCESSABLE_ENTITY, "too many stops"));
    let (_, v) = generate(Some(graph()), json!({"start": {"lat": 46.9, "lon": 7.4}, "stops": [p, {"lat": 47.5, "lon": 8.0}], "distance_m": 5000})).await;
    assert_eq!(err(&v), "no trail near stop 2");
}
```

In `src/share.rs` tests: `decode(&q("s=47.3,9.1&d=10&t=1&x=3&c=max&e=47.31,9.12%3B47.32,9.13"))` → `g["stops"].as_array().unwrap().len() == 2`; a link without `e=` → no `stops` key (or `[]`).

- [ ] **Step 2: Run** `cargo test --test api generate_ab && cargo test share::` — Expected: FAIL.
- [ ] **Step 3: Implement** `stops: Vec<LatLon>` with `#[serde(default)]` on `GenerateBody`; validate count and `valid_point` before `generate`; map the two new errors. `share::decode` reads `e=` with the same point parser as `p=` (≤ `MAX_STOPS`, else `None`). The OG preview needs no other change: it already posts `s.generate`.
- [ ] **Step 4: Run** `cargo test` — Expected: PASS.
- [ ] **Step 5: Commit** `jj commit -m "feat(api): stops in /api/generate and share previews"`

### Task 3: Pure client logic — presets and share links

**Files:**
- Create: `web/src/routes/ab.ts`, `web/src/routes/ab.test.ts`
- Modify: `web/src/url.ts`, `web/src/url.test.ts`

**Interfaces:**
- Produces:
  - `export const MAX_STOPS = 8;` (in `ab.ts`)
  - `export function abPresets(directKm: number): number[]` — `[ceil1(d), round05(d*1.25), round05(d*1.5)]` where `ceil1` rounds up to 0.1 km and `round05` to the nearest 0.5 km, each `≥` the previous and ≥ `ceil1(d)`; deduplicated; values > 80 dropped.
  - `export function minKm(directKm: number | null): number` — `3` when null (loop mode, today's floor), else `max(0.5, ceil1(directKm))` (the server's floor is 500 m).
  - `Share.stops: LatLon[]` — encoded as `e=lat,lon%3Blat,lon` only when non-empty; decode allows ≤ `MAX_STOPS`; missing → `[]`. Decode `d=` floor drops from 3 to 0.5 when `e=` is present.

- [ ] **Step 1: Write failing tests** (`node --test` style as in `url.test.ts`):

```ts
test("presets: direct, ×1.25, ×1.5", () => assert.deepEqual(abPresets(8.32), [8.4, 10.5, 12.5]));
test("presets dedupe", () => assert.deepEqual(abPresets(1.0), [1, 1.5]));
test("presets drop above 80", () => assert.deepEqual(abPresets(60), [60, 75]));
test("min km", () => { assert.equal(minKm(null), 3); assert.equal(minKm(0.21), 0.5); assert.equal(minKm(8.32), 8.4); });
test("stops round-trip in links", () => {
  const s = { ...share, stops: [{ lat: 47.31, lon: 9.12 }, { lat: 47.32, lon: 9.13 }] };
  assert.deepEqual(decodeShare(encodeShare(s))!.stops, s.stops);
});
test("loop links have no e= and decode to no stops", () => {
  assert.ok(!encodeShare({ ...share, stops: [] }).includes("e="));
  assert.deepEqual(decodeShare(encodeShare({ ...share, stops: [] }))!.stops, []);
});
test("too many stops reject the link", () => {
  const s = { ...share, stops: Array(9).fill({ lat: 47.3, lon: 9.1 }) };
  assert.equal(decodeShare(encodeShare(s)), null);
});
```

- [ ] **Step 2: Run** `cd web && node --test src/routes/ab.test.ts src/url.test.ts` — Expected: FAIL.
- [ ] **Step 3: Implement** as in Interfaces. Add `stops: []` to the existing `share` fixture.
- [ ] **Step 4: Run** the same command — Expected: PASS. Pass `stops: []` in `state.ts` `shareLink` so `npm run typecheck` passes (Task 4 wires the real list).
- [ ] **Step 5: Commit** `jj commit -m "feat(web): A→B presets and stops in share links"`

### Task 4: Client state and API wiring

**Files:**
- Modify: `web/src/state.ts`, `web/src/api.ts`, `web/src/components/MapView.tsx`, `web/src/map/controller.ts`

**Interfaces:**
- Consumes: Task 2's `stops` body field; Task 3's `abPresets`, `minKm`, `MAX_STOPS`, `Share.stops`.
- Produces (in `state.ts`):
  - `type RouteMode = "loop" | "ab"`; `mode()`, `setMode(m: RouteMode)` — persists, calls `editQuery()` when routes are shown, clamps distance (below).
  - `stops()`, `setStops(s: readonly RouteStop[])`, `addStop(p: LatLon, name?: string | null)`, `moveStop(i, p)`, `removeStop(i)`, `reorderStop(from, to)` — `RouteStop = LatLon & { name: string | null }` (not `Stop`: `routes/travel` already exports one); persisted in `Stored.stops`; ≤ `MAX_STOPS`.
  - `pickingStop()`/`setPickingStop(v: boolean)` — next map click adds a stop (mirrors `pickingStart`).
  - `directM(): number | null` — `routeVia([start, ...stops], …)` 300 ms after start/stops/weights/maxSac/zones/penalties/tlm change, in A→B mode with ≥ 1 stop; null otherwise or on error (keep a `directError()` signal with the API message).
  - `distancePresets(): readonly number[]` — `DISTANCE_PRESETS_KM` in loop mode, `abPresets(directM()/1000)` in A→B.
  - When `directM` arrives and `distanceKm() < minKm(...)`, `setDistanceKm(abPresets(...)[0])`.
  - `api.generate(...)` gains a trailing `stops: LatLon[]` argument, sent only when non-empty; `findRoutes` passes `mode() === "ab" ? stops() : []` and does nothing in A→B with no stops.
  - `shareLink`/`openShared` carry `stops`; a link with stops sets mode `"ab"`.

- [ ] **Step 1:** Add the state, API arg and share wiring above. No UI yet.
- [ ] **Step 2:** `MapView.tsx` `onWaypointRemove`: keep ≥ 3 waypoints for loops, ≥ 2 for A→B (`r.waypoints.length > (mode() === "ab" ? 2 : 3)`). `onMapClick`: `pickingStop()` → `addStop(p)`, `setPickingStop(false)`.
- [ ] **Step 3:** `controller.ts`: a `setStops(points: LatLon[])` that draws numbered stop markers (finish distinct), draggable via a `onStopMove(i, p)` callback wired to `moveStop`, following how zones/travel origins are drawn and dragged. Visual style is decided in Task 5; use the start marker's style as placeholder.
- [ ] **Step 4: Run** `just check` and `cd web && node --test src/**/*.test.ts` — Expected: PASS.
- [ ] **Step 5: Run the app** (`run` skill, `just dev`): set mode via devtools `setMode("ab")`, add a stop by map pick, see the direct distance arrive (network tab), Find → routes start at A and end at B; drag-edit removes down to 2 waypoints; share link reopens the same A→B route.
- [ ] **Step 6: Commit** `jj commit -m "feat(web): A→B state, direct distance and stop markers"`

### Task 5: Mode switch, stops list and distance UI (impeccable)

**Files:**
- Modify: `web/src/components/QueryCard.tsx`, `web/src/components/StartSearch.tsx` (reuse for stops), `web/src/components/MapMenu.tsx`, `web/src/components/RouteCard.tsx`, `web/src/styles.css`
- Docs: `DESIGN.md` (via `impeccable-documenter` if the skill asks), `GLOSSARY.md`, `docs/design.md`

**Interfaces:**
- Consumes: Task 4's state API.

- [ ] **Step 1: Invoke the `impeccable` skill** for the query card surface (`.impeccable/surfaces/web-src-app-tsx.md`) with this brief:
  - A switch between round trip and A→B in the query card.
  - A→B: the start field, then an ordered stop list (search or map-pick each, reorder, remove, max 8, last = finish), an "add stop" control.
  - Distance presets switch to Direct / ×1.25 / ×1.5 with the direct value shown while it loads/fails; custom input min = Direct.
  - Map context menu: "Add stop here" in A→B mode.
  - Copy that says "loop" ("Find loops", chips, route card text) reads right in A→B mode.
  - Collapsed chips row in A→B mode shows start → finish.
  Show the owner the impeccable direction/mock **before** building (AGENTS.md: ask about UX details). Record their choices as ADR 0016 in the same turn.
- [ ] **Step 2:** Build the approved design. `StartSearch` is generalized to take `value`, `onPick`, `picking`, `setPicking` props so each stop row reuses it (keep the start's behavior identical).
- [ ] **Step 3: Verify in the app** (`run` skill): both modes on desktop and phone width; keyboard reaches the switch and every stop row; `Use N km` from a too-short error works in A→B; switching mode with routes shown clears them; screen-reader labels on the switch (`role="radiogroup"` like the other `seg`s).
- [ ] **Step 4:** `just check` and node tests PASS.
- [ ] **Step 5: Docs:** `GLOSSARY.md` — **A→B route**, **Stop**, **Direct distance** (with `_Avoid_` lines). `docs/design.md` — generation section (path branch, detour seeds) and API section (`stops`). `AGENTS.md` "What it is": loops *and* A→B routes.
- [ ] **Step 6: Commit** `jj commit -m "feat(web): round trip / A→B switch and stop list (ADR 0014–0016)"`
