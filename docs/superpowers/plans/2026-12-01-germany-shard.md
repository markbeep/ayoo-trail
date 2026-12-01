# Germany Shard Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Serve Germany next to Switzerland as a second country shard: its own graph, view score, heat grids, and transit, with Photon search and the trail overlay outside CH.

**Architecture:** Every metric grid (heat, view, land-cover sampling) stops assuming LV95. It carries a `Crs` (`Lv95` for CH, `Utm32` = EPSG:25832 for DE). The importer gets a `de` region that reads Copernicus GLO-30 tiles and takes "mapped"/"official" from OSM hiking relations instead of swissTLM3D. The server loads one `Shard` per `$DATA_DIR/<name>/` and sends each request to the shard that snaps its start closest. Cross-border requests fail like an off-network point.

**Tech Stack:** Rust (axum, tiff, rstar, osmpbf), Vite + Solid + MapLibre client, jj.

**Spec:** `docs/adr/0021-country-shards.md`, `docs/adr/0022-germany-data-sources.md`

## Global Constraints

- Version control is jj: `jj commit -m "..."` per task, never git.
- No cross-border routes: a stop outside the start's shard is a 422, as for an off-network point today.
- DE "mapped" (`flags::IN_TLM`): the way is in an OSM `type=route` + `route=hiking` relation, OR its highway is not one of Path, Footway, Bridleway, Steps.
- DE official category, only for ways in a hiking relation: `sac` 0|1 → 1, 2|3 → 2, ≥4 → 3. Other DE ways → 0.
- Hiking relations are read only for non-Swiss regions. CH keeps swissTLM3D + Wanderwege.
- Elevation outside CH: Copernicus GLO-30, `DEM_GLO30 = 3` in the graph's dem_source.
- Toggle copy: "Mapped ways" / "All OSM". Keep the stored `TlmMode` values `"swisstopo" | "osm"` and the `v=0` URL param so old share links and localStorage still work.
- Search: Photon `https://photon.komoot.io/api/` from the browser, replacing swisstopo SearchServer.
- No support for a `graph.bin` directly in `$DATA_DIR`: shards live only in `$DATA_DIR/<name>/`. The owner updates the deploy files.
- Swiss output stays the same: a CH import gives a byte-identical `graph.bin`, and the Task 0 baseline requests give identical responses. If a change can't keep that without real extra complexity, stop and report the difference instead of accepting it silently.

## Review Focus

1. **A start in the CH/DE border band (e.g. Basel, Konstanz)**: both extracts contain ways there, and the user expects the shard with the nearer way. Pinned by `pick_prefers_nearest_snap` (Task 6).
2. **A loop whose stops straddle the border**: expected a clear 422, not a panic or a route over a missing graph. Pinned by `cross_shard_stop_is_422` (Task 6).
3. **GLO-30 tiles above 50°N are 2400 px wide, not 3600 px** (half of Germany): expected correct heights there. Pinned by `glo30_reads_narrow_northern_tile` (Task 3).
4. **Swiss routes drifting through the refactor** (LV95 → `Crs`, the `ElevationSource` change, shard picking): expected identical CH graphs and loops. Pinned by the Task 0 baseline, compared in Tasks 2, 5, 6 and 8.
5. **A heat or view tile that straddles the border**: expected both countries' cells in one PNG, not whichever shard came first. Pinned by `tile_merges_shards` (Task 6).

---

### Task 0: Swiss baseline

**Files:**
- Create: `scripts/ch-baseline.sh` (records and compares), `data/baseline/` (git-ignored output, not committed)

**Interfaces:**
- Produces: `scripts/ch-baseline.sh record|compare`. `record` writes the server's responses for fixed requests to `data/baseline/*.json`, plus a copy of a freshly built demo `graph.bin`. `compare` reruns them and diffs; it exits 0 only if everything is identical. It takes the graph dir as `$1` after the verb (default `data`, later `data/ch`).

- [ ] **Step 1: Write the script.** It starts `trail-calc-server` on a spare port with `DATA_DIR` pointing at the graph dir, waits for `/api/health`, and sends these requests:
  - `POST /api/generate`: 15 km loops at Wattwil (47.2995, 9.0868), Bichelsee (47.4549, 8.9188), Geneva (46.2044, 6.1432) and Zürich HB (47.3779, 8.5403). Each is sent with the default profile and again with `tlm_only: false`.
  - One A→B request from Wattwil to Ebnat-Kappel (47.2620, 9.1240).
  - `GET /api/tiles/view/10/536/359` and `/api/tiles/town/10/536/359`, saved as bytes.

  It also builds the demo graph with `trail-calc-import --region demo --out data/baseline/demo-graph.bin --force`.
- [ ] **Step 2:** Run `scripts/ch-baseline.sh record data` on the current code (before Task 1), then `scripts/ch-baseline.sh compare data`. Expected: exit 0, so generation is deterministic. If it isn't, make `compare` ignore only the fields that legitimately vary (e.g. timings) and note which ones in the script.
- [ ] **Step 3:** `jj commit -m "test: Swiss baseline for the Germany work"` (script and the `.gitignore` line only).

### Task 1: `Crs` with LV95 and UTM 32N

**Files:**
- Create: `src/crs.rs` (export from `src/lib.rs`)
- Test: in-module `#[cfg(test)]`

**Interfaces:**
- Produces: `#[repr(u8)] #[derive(Clone, Copy, Debug, PartialEq, Eq)] pub enum Crs { Lv95 = 0, Utm32 = 1 }`, `impl Crs { pub fn fwd(self, lat: f64, lon: f64) -> (f64, f64); pub fn inv(self, e: f64, n: f64) -> (f64, f64); pub fn from_u8(v: u8) -> Option<Crs> }`. `Lv95` delegates to `import::ch1903::{wgs84_to_lv95, lv95_to_wgs84}`.

- [ ] **Step 1: Write failing tests.** Reference values are from pyproj (EPSG:4326 → 25832, ETRS89 taken as WGS84):

```rust
#[test] fn utm32_matches_pyproj() {
    for (lon, lat, e, n) in [
        (9.0, 48.0, 500000.000, 5316300.224),
        (13.405, 52.52, 798812.803, 5827999.900),
        (8.0, 47.9, 425260.830, 5305669.694),
        (7.85, 47.87, 414000.445, 5302491.537),
    ] {
        let (ge, gn) = Crs::Utm32.fwd(lat, lon);
        assert!((ge - e).abs() < 0.01 && (gn - n).abs() < 0.01, "{lat},{lon}: {ge},{gn}");
        let (la, lo) = Crs::Utm32.inv(e, n);
        assert!((la - lat).abs() < 1e-8 && (lo - lon).abs() < 1e-8);
    }
}
#[test] fn lv95_is_ch1903() { assert_eq!(Crs::Lv95.fwd(47.3, 9.09), wgs84_to_lv95(47.3, 9.09)); }
#[test] fn from_u8_round_trips() { assert_eq!(Crs::from_u8(1), Some(Crs::Utm32)); assert_eq!(Crs::from_u8(9), None); }
```

- [ ] **Step 2:** `cargo test crs::` → FAIL (module missing).
- [ ] **Step 3: Implement.** UTM zone 32: central meridian 9°, k0 0.9996, false easting 500000, GRS80 ellipsoid (a 6378137, f 1/298.257222101). Use Krüger's series to order n⁴ (forward α, inverse β coefficients). That is millimetre-accurate across 5–16°E.
- [ ] **Step 4:** `cargo test crs::` → PASS.
- [ ] **Step 5:** `jj commit -m "feat: Crs with LV95 and UTM 32N (ADR 0021)"`

### Task 2: Grids carry their CRS

**Files:**
- Modify: `src/view.rs` (`ViewGrid`, `MAGIC`, `open`/`write`, `at_wgs84`, `tile_rgba`, `sample_dem`), `src/heat.rs` (`town_grid`, `road_grid`, empty grid helper), `src/import/mod.rs` (`sample_lv95` → `sample_xy`), `src/import/landcover.rs`, `src/import/dem.rs` (`ElevationSource`), `src/import/alti3d.rs`, `src/bin/view.rs`, `src/bin/import.rs`, `src/region.rs` test helper.

**Interfaces:**
- Consumes: `Crs` (Task 1).
- Produces:
  - `ViewGrid { pub crs: Crs, pub e0, pub n0, … }`, written as `AYVIEW02` with one `crs` byte after the magic (pad to keep the existing alignment). `open` still reads `AYVIEW01` as `Crs::Lv95`.
  - `heat::town_grid(towns, bbox: [f64; 4], crs: Crs) -> ViewGrid` and `heat::road_grid(roads, bbox, crs)`.
  - `ElevationSource::sample(&self, lat: f64, lon: f64) -> Option<f32>` becomes the required method. Alti3D and ASC keep `sample_lv95` as inherent methods and implement `sample` through `wgs84_to_lv95`.
  - `view::sample_dem(src: &dyn ElevationSource, crs: Crs, e0, n0, w, h) -> Vec<f32>` samples `src.sample(crs.inv(e, n))`.
  - `import::sample_xy(geom, spacing, crs: Crs) -> Vec<[f64; 2]>`, and `landcover::apply_landcover(w, extras, crs: Crs)` (also `collect_anchors` if it projects).

- [ ] **Step 1: Write failing tests** in `src/view.rs`:
  - `reads_v1_grid_as_lv95`: write the bytes of an `AYVIEW01` grid by hand, `open` it, and assert `crs == Crs::Lv95` and that `at` gives the stored value.
  - `utm_grid_round_trips`: write a `Crs::Utm32` grid, reopen it, and assert `crs` plus `at_wgs84(48.0, 9.0)` hits the cell holding e=500000, n=5316300.
  - In `src/heat.rs`: `town_grid_in_utm32` is a square town polygon near 48°N 9°E with a `Crs::Utm32` bbox; the cell at its center is > 0.
- [ ] **Step 2:** `cargo test view:: heat::` → FAIL.
- [ ] **Step 3: Implement** the interfaces above. Callers in `src/bin/import.rs` and `src/bin/view.rs` pass `Crs::Lv95` for now (Task 5 makes it per region). Rename `sample_lv95` → `sample_xy` and update its callers.
- [ ] **Step 4:** `just check` → all tests pass. `scripts/ch-baseline.sh compare data` → exit 0 against the existing (v1) grid files, which still load as LV95.
- [ ] **Step 5:** `jj commit -m "refactor: grids and land cover carry their Crs (ADR 0021)"`

### Task 3: Copernicus GLO-30 elevation source

**Files:**
- Create: `src/import/glo30.rs` (add `pub mod glo30;` to `src/import/mod.rs`)
- Modify: `Cargo.toml` (`tiff` features `["lzw", "deflate"]`), `src/import/dem.rs` (`pub const DEM_GLO30: u8 = 3;`), `src/graph.rs:473` doc comment.
- Test: `tests/import_dem.rs`

**Interfaces:**
- Produces: `pub struct Glo30Tiles`, `Glo30Tiles::open(dir: &Path) -> Result<Glo30Tiles, ImportError>`, `impl ElevationSource for Glo30Tiles` (via `sample(lat, lon)`), `tile_count()`, `decode_count()` like `Alti3dTiles`.

- [ ] **Step 1: Write failing tests** in `tests/import_dem.rs`. Build small synthetic Float32 tiles with `TiffEncoder` as the existing alti3d test at line 295 does. Write `ModelPixelScaleTag` and `ModelTiepointTag` the way Copernicus does: the tiepoint is the top-left corner of the top-left pixel at (lon0, lat0+1).
  - `glo30_samples_bilinear`: a 4×4 ramp tile named `Copernicus_DSM_COG_10_N47_00_E008_00_DEM.tif`. A point between pixel centers gives the bilinear value, and a point in the N48 tile that isn't present gives `None`.
  - `glo30_reads_narrow_northern_tile`: tile `N52…E013…` has width ≠ height (e.g. 4 wide × 6 high, mirroring 2400×3600). A sample at a known pixel center gives that pixel's value.
- [ ] **Step 2:** `cargo test --test import_dem glo30` → FAIL.
- [ ] **Step 3: Implement.**
  - Index files by the `N{lat:02}_00_E{lon:03}_00` part of the name (the S/W hemispheres are not needed).
  - Read the geotransform from the two tags, never from the width, so rows wider than 1.5″ work.
  - Decode lazily with an LRU like `alti3d.rs`. Real tiles are DEFLATE with floating-point predictor 3; the `tiff` crate handles predictor 3 when decoding.
  - Bilinear via `dem::bilinear`. Treat the 0 / NaN void value as `None`.
- [ ] **Step 4:** `cargo test --test import_dem` → PASS. Then manual check: download one real tile (`curl -fLO https://copernicus-dem-30m.s3.amazonaws.com/Copernicus_DSM_COG_10_N47_00_E008_00_DEM/Copernicus_DSM_COG_10_N47_00_E008_00_DEM.tif` into a scratch dir). Feldberg (47.874, 8.004) should read ≈ 1490 m.
- [ ] **Step 5:** `jj commit -m "feat(import): Copernicus GLO-30 elevation source (ADR 0022)"`

### Task 4: Hiking relations set "mapped" and "official" (non-Swiss regions)

**Files:**
- Modify: `src/import/osm.rs` (`import_osm`, `run`, pass 1 and the way → `EdgeAttrs` step), all `import_osm` callers (`src/bin/import.rs`, `tests/import_osm.rs`, `tests/import_attrs.rs`, any others found with grep)
- Create: `tests/fixtures/hiking.osm`
- Test: `tests/import_osm.rs`

**Interfaces:**
- Produces: `import_osm(path, bbox, osm_date, hiking_relations: bool)`. When true, the edges of walkable ways get `flags::IN_TLM` and `official_category` per Global Constraints. When false, nothing changes from today.

- [ ] **Step 1: Write the fixture and failing test.** `hiking.osm` has five ways:
  - a `highway=path` in a `type=route route=hiking` relation with `sac_scale=mountain_hiking`
  - a `highway=path` in no relation
  - a `highway=track` in no relation
  - a `highway=footway` in the relation with no sac_scale
  - a `highway=path` in the relation with `sac_scale=alpine_hiking`

`hiking_relations_mark_ways` asserts, per way: (IN_TLM, category) = (yes, 2), (no, 0), (yes, 0), (yes, 1), (yes, 3). `hiking_relations_off_changes_nothing` imports the same file with `false` and asserts no edge has IN_TLM and every category is 0.
- [ ] **Step 2:** `cargo test --test import_osm hiking` → FAIL.
- [ ] **Step 3: Implement.** In pass 1, also collect member way ids of hiking route relations into a sorted `Vec<i64>` (binary search) when `hiking_relations` is on. Set both fields where pass 2 builds `EdgeAttrs`.
- [ ] **Step 4:** `cargo test` → all PASS.
- [ ] **Step 5:** `jj commit -m "feat(import): OSM hiking relations mark DE ways (ADR 0022)"`

### Task 5: `de` region and per-shard outputs in the CLIs

**Files:**
- Modify: `src/import/mod.rs` (`Region`, `region`), `src/bin/import.rs`, `src/bin/view.rs`, `src/bin/transit.rs`, `justfile`, `Dockerfile` comment, `docs/design.md` (setup section), `docs/layers.md` (GLO-30, hiking relations rows)

**Interfaces:**
- Consumes: `Crs`, `Glo30Tiles`, `import_osm(…, hiking_relations)`, `town_grid/road_grid(…, crs)`, `apply_landcover(…, crs)`.
- Produces: `Region { name, bbox, crs: Crs, swiss: bool }`. `region("de")` gives bbox lat 47.2–55.1, lon 5.8–15.1, `Crs::Utm32`, `swiss: false`. `demo` and `ch` give `Crs::Lv95`, `swiss: true`.
  - Defaults: out `$DATA_DIR/<region>/{graph,view,town,roads,transit}.bin`; OSM `raw/germany-latest.osm.pbf` for `de`; `--dem-source glo30` (new `DemSource::Glo30`, default dir `raw/glo30`) as the default for non-Swiss regions.
  - `trail-calc-transit` gains `--region` (default `ch`), used only for the default `--out`.

- [ ] **Step 1: Write the failing test** `de_region_is_utm_and_not_swiss` in `src/import/mod.rs`: checks `region("de")`'s crs, `swiss`, and that bbox contains Berlin (52.52, 13.405) and Feldberg (47.874, 8.004). Add `ch_region_is_lv95`.
- [ ] **Step 2:** `cargo test import::tests` → FAIL.
- [ ] **Step 3: Implement.**
  - `region()` takes the new fields. In `bin/import.rs`, when `!region.swiss`, skip the official/TLM inputs and their existence checks and call `import_osm(…, true)`.
  - Pass `region.crs` to land cover and heat. Replace the LV95 clip and bbox code (`wgs84_to_lv95` at `src/bin/import.rs:137,164`) with `region.crs.fwd`. Rename the summary line "on swisstopo's map" → "mapped ways".
  - `bin/view.rs`: open `Glo30Tiles` for non-Swiss regions and use `region.crs` for the km-snapped grid.
  - `justfile`: add `de` to `data` (Geofabrik `europe/germany-latest.osm.pbf`; GLO-30 tiles N47–N54 × E005–E015 from the public `copernicus-dem-30m` S3 bucket via `curl https://copernicus-dem-30m.s3.amazonaws.com/<name>/<name>.tif`; DELFI GTFS into `raw/gtfs-de`). Point `import`, `view` and `transit` at the region.
- [ ] **Step 4:** `just check` → PASS. `just import demo --force` writes `data/demo/graph.bin`, and `cmp data/demo/graph.bin data/baseline/demo-graph.bin` reports no difference (pass `--osm` with the same PBF so the mtime-based date matches).
- [ ] **Step 5:** `jj commit -m "feat: de region and per-shard data dirs (ADR 0021, 0022)"`

### Task 6: Server shards

**Files:**
- Create: `src/shard.rs`
- Modify: `src/server.rs` (`ServerConfig`, `Shared`, `health`, `route`, `generate_loops`, `grid_tile`/`Tiles`, `travel`, `ShareState`/`preview`/`og_image`), `src/bin/server.rs`, `tests/api.rs` (`router`, `page` helpers), `scripts/smoke.sh` (drop the `--out data/graph.bin` shortcut; use `data/demo/`), `docker-compose.yml`, `justfile` `dev`/`server`, `Dockerfile` comment, `README.md:70`, `docs/design.md:54,74` (paths → `data/<shard>/`)
- Test: `tests/api.rs`, `src/shard.rs`

**Interfaces:**
- Consumes: `ViewGrid` with `crs` (Task 2), `Graph::snap` → `Snap { dist_m, .. }`.
- Produces:
  - `pub struct Shard { pub name: String, pub graph: Arc<Graph>, pub view: Option<Arc<ViewGrid>>, pub town: Option<Arc<ViewGrid>>, pub roads: Option<Arc<ViewGrid>>, pub transit: Option<Arc<Transit>> }`
  - `pub fn load_shards(data: &Path) -> io::Result<Vec<Shard>>`: one shard per subdirectory holding `graph.bin`, sorted by name. A `graph.bin` directly in `data` is ignored. This takes over the per-shard prep now in `bin/server.rs` (`main_component`, `set_view`, `hot_edge`).
  - `pub fn pick(shards: &[Shard], p: LatLon) -> Option<&Shard>`: the shard with the smallest `snap(p).dist_m`.
  - `ServerConfig { static_dir, shards: Arc<[Shard]>, windy_key }`
  - `/api/health` adds `"shards": [{ "name", "bbox", "view" }]`; `bbox` becomes the union of the shard bboxes, `null` when there are none.

- [ ] **Step 1: Write failing tests.**
  - In `src/shard.rs`, `pick_prefers_nearest_snap`: two tiny graphs both near one point, the second with a closer edge, so `pick` returns the second. A point near neither gives `None`.
  - In `tests/api.rs`, build the existing `graph()` plus a second tiny graph about 1° away. Then:
    - `generate_in_second_shard` returns loops.
    - `cross_shard_stop_is_422`: a route whose waypoints sit in different shards gets 422 with the existing off-network message.
    - `health_lists_shards` checks the names and the union bbox.
    - `tile_merges_shards`: two small `ViewGrid`s on either side of one z=10 tile's middle give a PNG whose left and right pixels are both opaque.
  - Update `router()` and the `page` helper to build `ServerConfig` from one shard.
- [ ] **Step 2:** `cargo test --test api` → FAIL.
- [ ] **Step 3: Implement.**
  - Route and generate pick by the first waypoint/start, then run unchanged on that shard's graph.
  - Travel picks per origin; an origin whose shard has no transit gives an empty list. It answers 503 only when no shard has transit.
  - Tiles: render each shard's `tile_rgba` and take the first non-transparent pixel per position. 204 if every shard is empty, 404 if no shard has the layer.
  - Share preview picks by the loop's start.
- [ ] **Step 4:** `just check` → PASS. Move the CH files into `data/ch/`, then `scripts/ch-baseline.sh compare data` → exit 0 (one shard). Add `data/demo/` as a second shard and compare again → exit 0, so shard picking doesn't change Swiss answers.
- [ ] **Step 5:** `jj commit -m "feat(server): country shards, request goes to the start's shard (ADR 0021)"`

### Task 7: Client: coverage bounds, Photon search, copy, trail overlay

**Files:**
- Modify: `web/src/api.ts` (`Health`), `web/src/map/controller.ts:79,224-225`, `web/src/components/MapView.tsx:109`, `web/src/search.ts`, `web/src/components/StartSearch.tsx:1`, `web/src/components/Preferences.tsx:24`, `web/src/components/RouteCard.tsx:94`, `web/src/map/basemaps.ts:100-110`
- Test: `web/src/search.test.ts` (existing; replace its swisstopo cases)

**Interfaces:**
- Consumes: `/api/health` `shards` + union `bbox` (Task 6).
- Produces: `Health.shards: { name: string; bbox: Bbox; view: boolean }[]`. `toPlace(f: PhotonFeature): Place` keeps the existing `Place` shape. `searchPlaces(text, signal, bbox?)`.

- [ ] **Step 1: Write failing tests** in `web/src/search.test.ts`, replacing the SearchServer cases:
  - `toPlace` on a Photon feature `{ geometry: { coordinates: [8.004, 47.874] }, properties: { name: "Feldberg", osm_value: "peak", city: undefined, state: "Baden-Württemberg", country: "Deutschland" } }` gives `{ name: "Feldberg", kind: "Peak", area: "Baden-Württemberg", pos: { lat: 47.874, lon: 8.004 } }`.
  - A feature with `city: "Zürich"` gets area `"Zürich"`.
  - `searchPlaces("x", undefined, bbox)` calls a URL containing `bbox=minLon,minLat,maxLon,maxLat` and `limit=6` (stub `fetch`).
- [ ] **Step 2:** `node --test web/src/search.test.ts` → FAIL.
- [ ] **Step 3: Implement.**
  - Photon: `https://photon.komoot.io/api/?q=…&limit=6&bbox=…`, plus `lang` from `navigator.language` when it's one of de/en/fr/it. Area is `city ?? county ?? state`. Kind is `osm_value` in sentence case.
  - Map: keep the CH initial view, but set `maxBounds` to the health union bbox padded by 1° (keep the current CH clamp until health answers). Pass the union bbox to search.
  - Copy: `TLM_CHOICES` labels "Mapped ways" / "All OSM". Legend "Blue: mapped way" / "Red: other OSM way, may not exist". StartSearch comment says Photon.
  - Trail overlay: add a Waymarked Trails source `https://tile.waymarkedtrails.org/hiking/{z}/{x}/{y}.png` (256 px, attribution `© waymarkedtrails.org, © OpenStreetMap contributors`) under the swisstopo Wanderwege layer in the same overlay. Replace the `shortcut:` comment at `basemaps.ts:102`.
  - Add the Copernicus attribution to the view overlay source next to swisstopo.
- [ ] **Step 4:** `node --test web/src/search.test.ts` and `just check` → PASS. Then in `just dev`, searching "Feldberg" lists the Black Forest peak. Panning to Freiburg is allowed, and the trail overlay shows marked routes there.
- [ ] **Step 5:** `jj commit -m "feat(web): Germany coverage: Photon search, mapped-ways copy, Waymarked Trails (ADR 0022)"`

### Task 8: Build and smoke-test Germany

**Files:**
- Modify: `docs/milestones.md` or `docs/brief.md` (record measured sizes and timings), `AGENTS.md` Phase line if needed, `Dockerfile` comment (`/data/<shard>/`)

- [ ] **Step 1:** `just data de && just import de && just view de && just transit de`. Record the peak RSS (`/usr/bin/time -v`) and output sizes for each. If the importer's peak RAM is above the build machine's, stop and report the numbers; don't work around it.
- [ ] **Step 2:** `just dev` with `data/ch` and `data/de`. A 15 km loop generates at Freiburg, at Garmisch and at Berlin Grunewald. Basel SBB → Lörrach as A→B returns 422. `scripts/ch-baseline.sh compare data` → exit 0 with both shards loaded.
- [ ] **Step 3:** `just smoke` → PASS.
- [ ] **Step 4:** `jj commit -m "docs: Germany shard build numbers"`
