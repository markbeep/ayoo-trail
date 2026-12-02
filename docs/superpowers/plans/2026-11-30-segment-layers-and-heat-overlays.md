# Segment Colorings and Heat/Slope Overlays Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** One "Color by" picker (Off / Preference / Elevation / Gradient / Surface / swisstopo) colours the route line and the elevation chart together. Three new map overlays: Towns, Loud roads, Slope.

**Architecture:** The server adds a per-vertex `surface` array to the route payload. Everything else about route colouring stays in the client, in a pure `web/src/map/segments.ts`, and the map line and the SVG chart both use it. Towns and Loud roads are 100 m LV95 `u8` grids built at import (`town.bin`, `roads.bin`, in the `view.bin` format) and served as raster tiles through the view-tile handler, which gains a layer parameter. Slope is computed in the browser from the Mapterhorn terrarium tiles, through a MapLibre custom protocol.

**Tech Stack:** Rust (axum, rayon, rstar, geo, png); TypeScript, Solid, MapLibre GL 6.19; `node --test` for web unit tests, `cargo test` for Rust.

**Spec:** `docs/adr/0018-color-by-picker.md`, `docs/adr/0019-town-and-road-heat-overlays.md`, `docs/adr/0020-slope-overlay.md`.

## Global Constraints

- Version control is jj. Commit with `jj commit -m "..."`; never run git.
- Each task: failing test, implement, pass, commit. `just check` passes before every commit.
- "Color by" options and labels, in order: `Off`, `Preference`, `Elevation`, `Gradient`, `Surface`, `swisstopo`.
- Elevation colouring is relative to the route (lowest green, highest red). Gradient is absolute |grade|, with bands `< 3, 3–8, 8–15, 15–25, ≥ 25 %` over a ±25 m window.
- Both green→red ramps reuse the five `--cost-1..5` tokens (`MapColors.cost`).
- The swisstopo choice has two modes, `"swisstopo"` ("swisstopo only") and `"osm"` ("OSM"). `"mark"` no longer exists.
- Default and Clear all colouring: `"tlm"` (swisstopo). It is always available and always compares swisstopo with OSM (`in_tlm`), whatever the routing mode. With swisstopo only, the whole line is blue.
- Slope max: default 35°, range 10–60°, step 1. Clear below 15 % of the max.
- Heat grids: 100 m cells. Road weights: tertiary 0.3, secondary 0.6, primary 0.8, trunk and motorway 1.0 (`_link` variants the same). Glow radius about 300 m for roads, about 500 m for towns. Towns are settlement polygons of at least 1 ha (ADR 0113).
- Tiles answer 204 where there's no data and 404 when the grid file is missing, like `/api/tiles/view`.
- Third-party text never goes through innerHTML. Mark every starting-point constant as tunable in a one-line comment.

## Review Focus

1. **Degenerate routes**: a flat route (all elevations equal), a 2-vertex route and duplicate consecutive vertices (zero-length steps) must give finite colours and labels, never NaN, Infinity or a crash. Tests in Task 2.
2. **Routes without the data a colouring needs**: a route with no `in_tlm` or no `surface` (an old share or an older server) draws a plain line and a plain chart, never a crash. Changing the routing mode keeps the chosen colouring. Tests in Task 2 (the null cases).
3. **Old share links and state**: a link with `v=0` must open with OSM routing (`"osm"`), never `"mark"`. Test in Task 3.
4. **Outside the grids**: a heat tile outside the LV95 grid, or over a region with no heat, answers 204. A server without `town.bin` or `roads.bin` still starts and answers 404 for that layer only. Tests in Task 6.
5. **Missing terrain tile and max changes**: when the slope protocol's terrain fetch fails (outside coverage or a 404), it returns a transparent tile and doesn't throw. Changing the max re-renders the visible tiles. Pure-function test in Task 7; check by hand in the browser.

---

### Task 1: Per-vertex surface in the route payload

**Files:**
- Modify: `src/route.rs:431-466` (`route_cost_per_m`, `route_in_tlm`)
- Modify: `src/server.rs:25,229` (import, JSON field)
- Modify: `web/src/routes/types.ts` (`Route`)
- Test: `tests/api.rs` (fixture `graph()` and the new test)

**Interfaces:**
- Produces: `pub fn route_surface(g: &Graph, r: &Route) -> Vec<u8>`, aligned with `route_in_tlm` (one entry per `route_geometry` vertex, the step leaving it). JSON `"surface": [u8]`. TS: `surface?: number[]` on `Route` (values are `Surface` discriminants 0–7).

- [ ] **Step 1: Write the failing test.** In `graph()` give the first edge `surface: Surface::Gravel` (next to its `flags`). Add:

```rust
#[tokio::test]
async fn route_carries_surface_per_vertex() {
    let (status, v) = post(Some(graph()), two((LAT, 7.4), (LAT, 7.402))).await;
    assert_eq!(status, StatusCode::OK, "{v}");
    let n = v["geometry"]["coordinates"].as_array().unwrap().len();
    let s: Vec<u64> = v["surface"].as_array().unwrap().iter().map(|x| x.as_u64().unwrap()).collect();
    assert_eq!(s.len(), n);
    assert_eq!(s[0], Surface::Gravel as u64);
    assert_eq!(s[1], s[2]);
    assert_ne!(s[1], s[0]);
}
```

- [ ] **Step 2:** `cargo test --test api route_carries_surface` should FAIL (`as_array` on null).
- [ ] **Step 3: Implement.** Pull the vertex-alignment loop out of `route_in_tlm` and `route_cost_per_m` into a private `fn per_vertex<T: Copy>(g: &Graph, r: &Route, f: impl Fn(&RouteStep) -> T) -> Vec<T>`. Rewrite both on top of it, and add `route_surface` as `per_vertex(g, r, |s| g.edge_attrs(s.edge).surface as u8)`. Add `"surface": route_surface(g, r)` next to `"in_tlm"` in `server.rs`. Add the TS field. In `docs/design.md` §10, document `surface` next to `in_tlm`.
- [ ] **Step 4:** `cargo test` should PASS, including the existing `route_carries_in_tlm_per_vertex` and `route_carries_cost_per_meter_per_vertex`.
- [ ] **Step 5:** `jj commit -m "feat(api): per-vertex surface on routes (ADR 0018)"`

---

### Task 2: Pure segment colouring module

**Files:**
- Create: `web/src/map/segments.ts`, `web/src/map/segments.test.ts`
- Modify: `web/src/map/controller.ts:41-47` (move `COST_STOPS` and `costBucket` out and import them back; `TERM_STOPS` and `termBucket` stay), and every importer of `costBucket` (`RouteCard.tsx`)

**Interfaces:**
- Consumes: `Route.surface` (Task 1), `cumulative` from `web/src/routes/geo.ts`.
- Produces:
  - `type ColorBy = "off" | "cost" | "elevation" | "gradient" | "surface" | "tlm"`
  - `COLOR_BY: readonly [ColorBy, string][]`, the option labels in the order of Global Constraints
  - `COST_STOPS`, `costBucket(c: number): number` (moved here unchanged)
  - `GRADE_STOPS = [3, 8, 15, 25]` (percent); `SURFACES = ["Asphalt", "Paved", "Compacted", "Gravel", "Dirt", "Grass", "Rock", "Unknown"] as const`
  - `interface SegmentPalette { ramp: string[]; surface: string[]; tlm: { on: string; off: string } }`, where `ramp` has 5 colours and `surface` has 8
  - `grades(coords: [number, number, number][], windowM = 25): number[]`, |grade| in % per vertex
  - `segmentColors(r: Route, by: ColorBy, p: SegmentPalette): string[] | null`, one colour per vertex, or null for `"off"` or when the data is missing (`surface`, `in_tlm` or `cost_per_m` absent or empty)
  - `segmentLabel(r: Route, by: ColorBy, i: number): string | null`: `"gradient"` → `` `${Math.round(g)} % grade` ``, `"surface"` → `SURFACES[s]`, `"tlm"` → `"on swisstopo's map"` / `"OSM only"`, anything else → null (RouteCard keeps its own cost readout)

- [ ] **Step 1: Write failing tests** (`node:test`, like `gradient.test.ts`). Use a line along the equator with a vertex every 100 m (`dLon = 100 / 111320`):
  - `grades`: elevations rising 10 m per vertex → every value within 0.5 of 10. The same line descending → also ≈ 10 (absolute). Flat → all 0. A line with a duplicated vertex → every value finite.
  - `segmentColors(…, "elevation", p)` with elevations `[100, 150, 200]` → `[ramp[0], ramp[2], ramp[4]]`. All-equal elevations → all `ramp[0]`. A 2-vertex route → length 2.
  - `"gradient"` at 10 % → every entry `ramp[2]`.
  - `"surface"` with `surface: [3, 0, 0]` → `[surface[3], surface[0], surface[0]]`. Without `surface` → `null`.
  - `"off"` → `null`. `"tlm"` with `in_tlm: [true, false, false]` → `[on, off, off]`. `"cost"` maps through `costBucket`, clamped to `ramp.length - 1`.
  - `segmentLabel(r, "surface", 0) === "Gravel"`, and `segmentLabel(r, "gradient", 0) === "10 % grade"` on the 10 % line.
- [ ] **Step 2:** `node --test web/src/map/segments.test.ts` should FAIL (module not found).
- [ ] **Step 3: Implement.** Elevation bucket: `min(4, floor(5 * (z - lo) / (hi - lo)))`, or 0 when `hi === lo`. Gradient bucket: the index of the first `GRADE_STOPS` entry ≥ g, or 4 when there is none. `grades`: for vertex i, take the stretch from `d[i] − W` to `d[i+1] + W`, clamped to the line (the last vertex uses its incoming step). Its ends are the nearest vertices at or beyond those distances. The grade is `|Δz| / Δd · 100`, or 0 when `Δd = 0`. Move `COST_STOPS` and `costBucket` here, because `node --test` can't import `controller.ts` (it pulls in maplibre). Update the imports.
- [ ] **Step 4:** Run `node --test web/src/map/*.test.ts`, then `cd web && npm run typecheck`. Both should PASS.
- [ ] **Step 5:** `jj commit -m "feat(web): segment colouring module (ADR 0018)"`

---

### Task 3: "Color by" picker replaces the cost switch and the "mark" mode

**Files:**
- Modify: `web/src/routes/tlm.ts`, `web/src/routes/tlm.test.ts`, `web/src/url.ts:25,122`, `web/src/url.test.ts:92-93`
- Modify: `web/src/state.ts` (`costView`/`setCostView` at 380-385, `applyTlm`/`setTlmMode` at 306-315, `resetDefaults`, `clearAll`)
- Modify: `web/src/components/Preferences.tsx:24`, `web/src/components/RouteCard.tsx:6,30-39,77-95`, `web/src/components/MapView.tsx:54-55,102,157-158`, `web/src/map/controller.ts` (`MapColors`, `costOn`/`tlmOn`, `setCostView`/`setTlmView` at 649-660, `redraw`)
- Modify: `web/src/styles.css` (`--surface-1..8` tokens in light and dark, next to `--cost-*`)

**Interfaces:**
- Consumes: Task 2's `ColorBy`, `COLOR_BY`, `segmentColors`, `SegmentPalette`.
- Produces:
  - `TlmMode = "swisstopo" | "osm"`, `DEFAULT_TLM = "osm"`. `withCostView` and `costViewFor` are deleted.
  - state: `colorBy`/`setColorBy` (signal, default `"tlm"`), independent of `tlmMode`. Task 4 uses it.
  - controller: `setColoring(by: ColorBy)` replaces `setCostView` and `setTlmView`. `MapColors.surface: string[]` (8 entries).

- [ ] **Step 1: Write failing tests.** Delete `tlm.test.ts`'s `withCostView` and `costViewFor` cases and keep a `tlmOnly` case (`tlmOnly("swisstopo")` true, `tlmOnly("osm")` false). In `url.test.ts`, `encodeShare({ ...share, tlm: "osm" })` includes `"&v=0"`, and `decodeShare(…v=0…)?.tlm === "osm"`.
- [ ] **Step 2:** `node --test web/src/routes/tlm.test.ts web/src/url.test.ts` should FAIL.
- [ ] **Step 3: Implement.**
  - **Mode and URL:** remove `"mark"` from `TlmMode`, and set `TLM_CHOICES` to `[["swisstopo", "swisstopo only"], ["osm", "OSM"]]`. In `url.ts`, `v=0` decodes to `"osm"`.
  - **state.ts:** `setTlmMode` regenerates only when `tlmOnly` changes, as today. `resetDefaults` and `clearAll` also set `colorBy` to `"tlm"`.
  - **RouteCard:** the switch becomes a `role="radiogroup"` with the label "Color by". Build it from `COLOR_BY` with the radio markup and classes from `Preferences.tsx:66`.
  - **Legends**, keyed on `colorBy()`:
    - `cost`: the existing legend.
    - `tlm`: the existing blue/red legend.
    - `elevation`: the cost ramp with "Low {lo} m" and "High {hi} m".
    - `gradient`: the ramp with "Flat" and "25 %+".
    - `surface`: one swatch per surface that occurs on this route.
  - **Hover readout:** with `segmentLabel` set, show "Here: <label>". `termsHere` checks `colorBy() === "cost"`.
  - **Controller:** `redraw` calls `segmentColors(sel, this.coloring, { ramp: colors.cost, surface: colors.surface, tlm: colors.tlm })`, then `stepGradient` on the result.
  - **MapView:** one effect on `colorBy` calls `ctl.setColoring`. Read `--surface-1..8` like `--cost-*`.
  - **Surface tokens** (starting values, to tune against `DESIGN.md`): asphalt `#59636b`, paved `#8f99a3`, compacted `#c9a66b`, gravel `#b9893f`, dirt `#8a5a2b`, grass `#6aa84f`, rock `#7b6f93`, unknown `#c9c9c9`.
- [ ] **Step 4:** Run `node --test web/src/**/*.test.ts` and `cd web && npm run typecheck`, which should PASS. Then check by hand in `just dev`. Each option recolours the selected line. With swisstopo colouring on, switch Preferences to swisstopo only: the colouring stays and the regenerated line is all blue. Switch back to OSM and the red stretches can return.
- [ ] **Step 5:** `jj commit -m "feat(web): Color by picker for the route line (ADR 0018)"`

---

### Task 4: Elevation chart in the same colours, with the hover label

**Files:**
- Modify: `web/src/components/ElevationProfile.tsx`, `web/src/components/RouteCard.tsx:60`, `web/src/styles.css` (`.profile-area`, `.profile-line`)

**Interfaces:**
- Consumes: `colorBy()` (Task 3), `segmentColors` and `segmentLabel` (Task 2). The chart reads the same `MapColors` tokens through a `segmentPalette()` helper. Put it in `MapView.tsx` next to the token reads and export it, so the map and the chart can't drift.
- Produces: `ElevationProfile(props: { route: Route; colors: string[] | null; label: (i: number) => string | null })`

- [ ] **Step 1: Write the failing test.** Add a pure `export function gradientStops(d: number[], colors: string[]): { offset: number; color: string }[]` to `segments.ts`. It returns hard stops: two at each colour change (end of the old colour, start of the new), with offsets as `d[i] / total`. Test: `d = [0, 100, 200, 300]`, colours `[a, a, b, b]` → `[{0, a}, {1/3, a}, {1/3, b}, {1, b}]`. `[a, a]` → `[{0, a}, {1, a}]`.
- [ ] **Step 2:** `node --test web/src/map/segments.test.ts` should FAIL.
- [ ] **Step 3: Implement** `gradientStops`. In the chart, when `colors` is set, render a `<linearGradient gradientUnits="userSpaceOnUse" x1="0" x2={W}>` whose id comes from `createUniqueId()`, with those stops. Use it as the line's `stroke` and the area's `fill`; the area keeps a lower `fill-opacity` from CSS. When `colors` is null, keep today's look. In the figcaption, append `· {label(i)}` to the hover readout when it isn't null. RouteCard passes the props from `colorBy()`.
- [ ] **Step 4:** Run the tests and the typecheck, which should PASS. Then check by hand: in every mode the chart's colour bands line up with the map line, and hovering either one shows the same label.
- [ ] **Step 5:** `jj commit -m "feat(web): elevation chart follows Color by (ADR 0018)"`

---

### Task 5: Import builds `town.bin` and `roads.bin`

**Files:**
- Create: `src/heat.rs` (register it in `src/lib.rs`)
- Modify: `src/import/osm.rs` (`OsmExtras` at 26-35, pass 2 at ~327, node-id collection, way resolution after pass 3)
- Modify: `src/import/landcover.rs` (`PolyIndex` becomes `pub(crate)`; extract `pub(crate) fn settlements(extras: &OsmExtras) -> Vec<Polygon<f64>>` from `apply_landcover`'s ≥ 1 ha filter)
- Modify: `src/bin/import.rs:~155-165` (write the grids next to `out`)
- Test: unit tests in `src/heat.rs`; `tests/import_osm.rs` for the extras

**Interfaces:**
- Produces:
  - `OsmExtras.loud_roads: Vec<(Vec<LatLon>, f32)>`: every way tagged `highway` = tertiary, secondary, primary, trunk or motorway (each with its `_link`), with the weight from Global Constraints. Walkability doesn't matter here.
  - `heat::CELL_M = 100.0`
  - `heat::town_grid(towns: &[Polygon<f64>], bbox: [f64; 4]) -> ViewGrid`
  - `heat::road_grid(roads: &[(Vec<LatLon>, f32)], bbox: [f64; 4]) -> ViewGrid`. `bbox` is LV95 `[e_min, n_min, e_max, n_max]`.
  - `heat::town_ramp(v: u8) -> [u8; 4]` and `heat::road_ramp(v: u8) -> [u8; 4]`, both 0 → fully transparent

- [ ] **Step 1: Write failing tests.**
  - In `heat.rs`: one 1 km square town in a 5 km bbox gives its centre cell 255, a cell 2 km away 0, and a cell 300 m outside the edge between 1 and 254.
  - One motorway line (weight 1.0) gives 255 on the line, 0 more than 600 m away, and a rising value from 400 m in toward the line.
  - A tertiary line (0.3) peaks at about `0.3 × 255`.
  - `town_ramp(0)[3] == 0` and `road_ramp(255)[3] > 0`.
  - In `tests/import_osm.rs`: a fixture with a `highway=motorway` way gives one `loud_roads` entry with weight 1.0, and no graph edge.
- [ ] **Step 2:** `cargo test heat` and `cargo test --test import_osm` should FAIL.
- [ ] **Step 3: Implement.**
  - **Towns:** rasterize the mask of cell centres inside `PolyIndex` (rayon over rows), then blur.
  - **Roads:** stamp each segment, sampled every `CELL_M / 2`, as the max weight per cell, then blur.
  - **Blur:** three separable box passes. Radius 2 cells for roads and 3 for towns, so the reach is about 300 m and 500 m.
  - **Scaling:** scale so a cell deep inside a town, or on a lone weight-1 line, reads 255, and clamp.
  - **Colours** (tunable starting points): town ramp is smog brown-grey `rgba(110,90,80)` to dark red `rgba(150,40,40)`, alpha up to 170. Road ramp is clear to orange `rgba(240,140,40)` to red `rgba(200,30,30)`, alpha up to 180.
  - **Writing:** the importer computes the LV95 bbox of the graph's nodes, padded by 1 km, and writes `town.bin` and `roads.bin` with `ViewGrid::write` next to `out`. Use the same `.tmp` then rename steps as the graph.
  - **Docs:** add a "Towns and loud roads overlays" section to `docs/layers.md`.
- [ ] **Step 4:** `cargo test` should PASS. Then run `just import demo --force` and check that `data/town.bin` and `data/roads.bin` exist and the log line prints their sizes.
- [ ] **Step 5:** `jj commit -m "feat(import): town and loud-road heat grids (ADR 0019)"`

---

### Task 6: Heat tiles and the Towns / Loud roads overlays

**Files:**
- Modify: `src/view.rs:58-90` (`tile_rgba` and `tile_png` take `ramp: fn(u8) -> [u8; 4]`)
- Modify: `src/server.rs:35-46,416-440,544-546` (`ServerConfig`, tile handler, router), `src/bin/server.rs:34-40`, and every `ServerConfig { … }` literal in `tests/`
- Modify: `web/src/map/basemaps.ts` (`OVERLAYS`, `TOWN_SOURCE`, `ROADS_SOURCE`), `web/src/map/controller.ts:83,113`, `web/src/components/LayersCard.tsx` (`SWATCH`)
- Test: `tests/api.rs`, `src/view.rs` (existing `tile_pixels_follow_the_grid_and_ramp`)

**Interfaces:**
- Consumes: Task 5's grids and ramps.
- Produces:
  - `ServerConfig.town` and `ServerConfig.roads`: `Option<Arc<ViewGrid>>`.
  - `GET /api/tiles/{layer}/{z}/{x}/{y}` for `layer` ∈ `view`, `town`, `roads`, using `view::ramp`, `heat::town_ramp` and `heat::road_ramp`. An unknown layer → 404.
  - Overlay ids `"town"` ("Towns") and `"roads"` ("Loud roads"), both `defaultOn: false`.

- [ ] **Step 1: Write failing tests** in `tests/api.rs`.
  - With a small `town` grid that has data in one tile, `/api/tiles/town/z/x/y` over it → 200 `image/png`, and a far-away tile → 204.
  - With `roads: None`, `/api/tiles/roads/…` → 404 while `/api/tiles/town/…` still answers.
  - `/api/tiles/nope/1/0/0` → 404.
  - The existing view-tile tests still pass.
- [ ] **Step 2:** `cargo test --test api tiles` should FAIL.
- [ ] **Step 3: Implement.** Generalize `view_tile` into `tile(State<Arc<Tiles>>, Path<(String, u8, u32, u32)>)`, where `struct Tiles { view, town, roads }` picks the grid and its ramp. `src/bin/server.rs` opens `town.bin` and `roads.bin` as optional, logging a warning when missing, like `view.bin`. On the client:
  - add `TOWN_SOURCE` and `ROADS_SOURCE`, shaped like `VIEW_SOURCE`, with OSM attribution;
  - add raster layers `overlay-town` and `overlay-roads` at `raster-opacity: 0.75`, under the route layers next to `overlay-view`;
  - add `SWATCH` gradients in the ramp colours.
  - In `docs/design.md`, document the tile route.
- [ ] **Step 4:** `cargo test` and the typecheck should PASS. Then check by hand in `just dev` after the Task 5 import: both overlays toggle on, and towns and main roads glow.
- [ ] **Step 5:** `jj commit -m "feat: Towns and Loud roads overlays (ADR 0019)"`

---

### Task 7: Slope overlay with an adjustable maximum

**Files:**
- Create: `web/src/map/slope.ts`, `web/src/map/slope.test.ts`
- Modify: `web/src/map/basemaps.ts` (`OVERLAYS`), `web/src/map/controller.ts` (protocol registration, source and layer, `setSlopeMax`), `web/src/state.ts`, `web/src/components/LayersCard.tsx`, `web/src/components/MapView.tsx`

**Interfaces:**
- Produces:
  - `terrariumToElev(rgba: Uint8ClampedArray): Float32Array`, using `h = R·256 + G + B/256 − 32768`
  - `slopeColor(deg: number, maxDeg: number): [number, number, number, number]`
  - `slopeRgba(elev: Float32Array, size: number, mPerPx: number, maxDeg: number): Uint8ClampedArray`, a Horn 3×3 slope with neighbours clamped at the tile edge
  - `SLOPE_MIN_DEG = 10`, `SLOPE_MAX_DEG = 60`, `SLOPE_DEFAULT_DEG = 35`
  - state: `slopeMax` and `setSlopeMax`
  - controller: `setSlopeMax(deg: number)`
  - overlay id `"slope"` ("Slope")

- [ ] **Step 1: Write failing tests.**
  - `terrariumToElev` on the pixel `(128, 0, 0)` gives `0`.
  - A flat `slopeRgba` has every alpha 0.
  - A plane rising 1 m per metre (45°) with max 35 has every alpha > 0 and red > green.
  - A 10° plane (`tan 10°` per metre) with max 35 has green > red, alpha > 0.
  - `slopeColor(0.1 * 35, 35)[3] === 0` (under 15 %), and `slopeColor(60, 35)` equals `slopeColor(35, 35)` (clamped).
- [ ] **Step 2:** `node --test web/src/map/slope.test.ts` should FAIL.
- [ ] **Step 3: Implement.**
  - **Colour:** with `t = min(1, deg / maxDeg)`, alpha is 0 below 0.15. Then green `#4caf50` (α 90) → yellow `#f2c94c` at 0.6 (α 140) → red `#d7301f` at 1 (α 190). Tunable.
  - **Protocol:** in the controller, `maplibregl.addProtocol("slope", …)`. Fetch `TERRAIN`'s tilejson once and take `tiles[0]`. Fetch the matching terrain tile and decode it with `createImageBitmap` and an `OffscreenCanvas`. Use `mPerPx = 40075016.686 · cos(tileCentreLat) / (size · 2^z)`. Return a PNG through `convertToBlob`. When any fetch fails, return a 1×1 transparent PNG.
  - **Source and layer:** a raster source `slope` with tiles `slope://{z}/{x}/{y}?max=${deg}`, `tileSize: 512` and `maxzoom: 14` (MapLibre overzooms above that). Layer `overlay-slope` sits above relief shading.
  - **Max changes:** `setSlopeMax` calls `setTiles` with the new `max`.
  - **LayersCard:** under the Slope switch, while it's on, a `ScrubField`: label "Slope at full red", format `${v}°`, `linear`, step 1, min and max from the constants, `onCommit={setSlopeMax}`. Model it on `TravelOrigins`.
  - **Docs:** a Slope section in `docs/layers.md`.
- [ ] **Step 4:** Tests and the typecheck should PASS. Then check by hand: steep Alpine faces are red and valleys clear, dragging the max recolours the visible tiles, and panning outside Mapterhorn's coverage logs no uncaught errors.
- [ ] **Step 5:** `jj commit -m "feat(web): Slope overlay with adjustable maximum (ADR 0020)"`
