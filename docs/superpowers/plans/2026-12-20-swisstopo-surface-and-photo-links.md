# swisstopo Surface and Photo Links Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Swiss edges take paved/unpaved from swissTLM3D `BELAGSART`, and the map's right-click menu opens Google Street View or the Komoot planner at the clicked point.

**Architecture:** The importer already matches every edge to `TLM_STRASSE.shp` for the `IN_TLM` flag. Each shapefile line now carries its `BELAGSART` in the unused `OfficialLine::category`, the matcher also reports the winning category's vote share, and a pure rule decides the edge's surface. The client gets a ninth surface name and two menu entries built from two URL helpers.

**Tech Stack:** Rust (`trail_calc`, `rstar`, `memmap2`, `tracing`), SolidJS + TypeScript, `node --test`.

**Spec:** `docs/superpowers/specs/2026-12-20-swisstopo-surface-and-photo-links-design.md`

## Global Constraints

- Version control is jj: after each task `jj describe -m "<one line>"` then `jj new`. No git state commands.
- Each task: failing test, implement, pass, commit. Do not widen a task.
- `Surface::Unpaved = 8`, cost factor `1.0`, legend name `Unpaved`.
- Matching tolerance stays `OFFICIAL_TOLERANCE_M` (20 m). The share is the winning reading's votes over the edge's samples. An unknown or inferred surface changes only at a share above `0.5`, a tagged one only at `0.8` or more.
- `/shared/ayoo-trail` is read-only: symlink inputs from it, write nothing to it.
- No change to the graph or cell file layout, no `VERSION` bump.
- Street View URL: `https://www.google.com/maps/@?api=1&map_action=pano&viewpoint=LAT,LON`. Komoot URL: `https://www.komoot.com/plan/@LAT,LON,15z`. Five decimals.
- Before finishing: `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test`, `cd web && npm run typecheck`, and the two `node --test` files touched.

## Review Focus

1. A road and a hiking path 10 m apart with different `BELAGSART`: each edge takes the surface of its own way, and a tagged asphalt road is not turned Unpaved (Task 3 test `parallel_ways_keep_their_own_surface`).
2. `TLM_STRASSE.dbf` missing beside the `.shp` (every existing data directory): the import still runs and sets `IN_TLM` as before (Task 2 test `shp_without_belag_keeps_category_1`; Task 4 adds the warning).
3. `.dbf` and `.shp` from different releases, so record counts differ: the import fails with a message instead of assigning surfaces to the wrong ways (Task 2 test `belag_count_mismatch_is_an_error`).
4. A `BELAGSART` of `k_W`, blank or an unseen word: the way still counts for `IN_TLM` and changes no surface (Task 2 test `reads_belagsart_codes`, Task 3 rule test).
5. A cell file written by this importer read by code that indexes surface tables: byte 8 must not index out of bounds (Task 1 tests on `FactorTable` and `route_stats`).

---

### Task 1: `Surface::Unpaved` in the graph, cost and stats

**Files:**
- Modify: `src/graph.rs` (`Surface`, `Surface::from_u8`), `src/cost.rs` (`SURFACE_FACTORS`, `FactorTable.surface`, the `.min(7)` lookup), `src/route.rs` (`RouteStats.surface_m`, its initialiser, the `.min(7)` index)
- Test: `tests/graph.rs`, the `tests` module of `src/cost.rs`, `tests/route.rs`, `tests/cost.rs`

**Interfaces:**
- Produces: `Surface::Unpaved` (`= 8`); `Surface::from_u8(8) == Surface::Unpaved`; `RouteStats.surface_m: [f64; 9]`.

- [ ] **Step 1: Write the failing tests**

```rust
// tests/graph.rs
#[test]
fn surface_bytes_round_trip() {
    assert_eq!(Surface::from_u8(8), Surface::Unpaved);
    assert_eq!(Surface::from_u8(7), Surface::Unknown);
    assert_eq!(Surface::from_u8(9), Surface::Unknown);
}
```

```rust
// src/cost.rs, mod tests (the field is private to the module)
#[test]
fn unpaved_costs_like_gravel() {
    let t = FactorTable::new(&Weights::default());
    assert_eq!(t.surface[Surface::Unpaved as usize], t.surface[Surface::Gravel as usize]);
    assert!(t.surface[Surface::Unknown as usize] > t.surface[Surface::Unpaved as usize]);
}
```

In `tests/route.rs`, `stats_count_unpaved_metres`, built like `stats_sum_to_distance` with the file's `attrs`, `edge`, `snap` and `at` helpers: one 500 m edge `attrs(Surface::Unpaved, 500.0)`, routed from `at(100.0, 0.0)` to `at(400.0, 0.0)`; `surface_m[8]` is within 1 m of 300 and `surface_m[7] == 0.0`.

In `tests/cost.rs`, add `Surface::Unpaved` to the `surfaces` list of `min_cost_per_m_is_a_lower_bound`.

- [ ] **Step 2: Run** `cargo test -- surface_bytes_round_trip unpaved_costs_like_gravel stats_count_unpaved_metres` — expected: does not compile (`Unpaved` missing).

- [ ] **Step 3: Implement.** Add the variant and the `8 =>` arm. `SURFACE_FACTORS: [f32; 9]` with `1.0` appended. Widen the two arrays to 9 and both `.min(7)` to `.min(8)`. Update the doc comments that say "above 7" and the module table if it lists values.

- [ ] **Step 4: Run** `cargo test` — expected: all pass.

- [ ] **Step 5: Commit** `jj describe -m "graph: Unpaved surface value" && jj new`

### Task 2: Read `BELAGSART` and carry it on shapefile lines

**Files:**
- Modify: `src/import/official.rs` (new `read_tlm_belag`, new constants, `read_tlm_shp` gains a parameter), `src/import/mod.rs:611` (call site passes `&[]` for now)
- Test: `tests/import_attrs.rs` (update the three `read_tlm_shp` calls to pass `&[]`)

**Interfaces:**
- Produces:
  - `pub const TLM_HARD: u8 = 2; pub const TLM_NATURAL: u8 = 3;` (category 1 stays "on swisstopo's map, no surface").
  - `pub fn read_tlm_belag(path: &Path) -> Result<Vec<u8>, ImportError>`: one category per dBASE record, `TLM_HARD` for `Hart`, `TLM_NATURAL` for `Natur`, `1` otherwise.
  - `pub fn read_tlm_shp(path: &Path, clip_lv95: Option<[f64; 4]>, belag: &[u8]) -> Result<Vec<OfficialLine>, ImportError>`: every line of shapefile record `i` (0-based, counting null and clipped records) gets `category = belag[i]`, or `1` when `belag` is empty. With a non-empty `belag` whose length differs from the number of records in the file, it returns `ImportError::Format` naming both counts.

- [ ] **Step 1: Write the failing tests** in `tests/import_attrs.rs`

A helper `dbf(fields: &[(&str, u8)], rows: &[&[&str]]) -> Vec<u8>` writing a dBASE III file: byte 0 `0x03`, record count `u32` LE at 4, header length `u16` LE at 8 (`32 + 32 * fields + 1`), record length `u16` LE at 10 (`1 + Σ lengths`), one 32-byte descriptor per field (name NUL-padded in bytes 0..11, `b'C'` at 11, length at 16), terminator `0x0D`, then per row a space followed by each value space-padded.

```rust
#[test]
fn reads_belagsart_codes() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("s.dbf");
    let rows: &[&[&str]] = &[&["1m Weg", "Natur"], &["3m Strasse", "Hart"], &["Markierte Spur", "k_W"], &["1m Weg", ""]];
    std::fs::write(&path, dbf(&[("OBJEKTART", 50), ("BELAGSART", 10)], rows)).unwrap();
    assert_eq!(read_tlm_belag(&path).unwrap(), vec![TLM_NATURAL, TLM_HARD, 1, 1]);
}

#[test]
fn dbf_without_belagsart_is_an_error() { /* fields: only OBJEKTART → Err */ }

#[test]
fn truncated_dbf_is_an_error() { /* cut the last 5 bytes → Err */ }

#[test]
fn shp_lines_take_their_records_belag() {
    // `near`, `far` and `clip` as in reads_lines_from_a_shapefile, written in the order [far, near].
    // read_tlm_shp(&path, Some(clip), &[TLM_HARD, TLM_NATURAL]) → one line, `near`, category
    // TLM_NATURAL: the clipped record 0 still counts.
}

#[test]
fn shp_without_belag_keeps_category_1() { /* read_tlm_shp(&path, None, &[]) → all category 1 */ }

#[test]
fn belag_count_mismatch_is_an_error() { /* two records, belag of length 3 → Err */ }
```

- [ ] **Step 2: Run** `cargo test --test import_attrs` — expected: does not compile.

The real file, read on 2026-12-20 (release 2026-02): dBASE version `0x03`, 27 fields, header 897 bytes, records of 1018 bytes, 2,096,632 records, a trailing `0x1A`; `BELAGSART` is type `C`, 10 wide, and holds exactly `Hart`, `Natur` or `k_W`.

- [ ] **Step 3: Implement.** `read_tlm_belag` maps the file with `memmap2` like `read_tlm_shp`, walks the descriptors to find `BELAGSART` (field offset = 1 + lengths before it), checks `header + records * record_len <= len`, and compares each trimmed value. In `read_tlm_shp` count records at the top of the loop, before either `continue`.

- [ ] **Step 4: Run** `cargo test --test import_attrs` — expected: pass.

- [ ] **Step 5: Commit** `jj describe -m "import: read BELAGSART per swissTLM3D way" && jj new`

### Task 3: Surface rule in the swisstopo match pass

**Files:**
- Modify: `src/import/official.rs` (`match_edges`, `apply_official_where`, `apply_tlm_where`, new `tlm_surface`)
- Test: a new `#[cfg(test)] mod tests` in `src/import/official.rs` for the rule (the file has none yet), `tests/import_attrs.rs` for the pass

**Interfaces:**
- Consumes: `TLM_HARD`, `TLM_NATURAL`, `Surface::Unpaved`.
- Produces:
  - `fn match_edges(..) -> Vec<(u8, f32)>`: winning category and the share of the edge's samples that voted for it (`(0, 0.0)` for no match). Matching itself is unchanged.
  - `pub const TLM_FILL_SHARE: f32 = 0.5;` (unknown or inferred: `share > TLM_FILL_SHARE`) and `pub const TLM_OVERWRITE_SHARE: f32 = 0.8;` (tagged: `share >= TLM_OVERWRITE_SHARE`).
  - `pub fn tlm_surface(osm: Surface, tagged: bool, category: u8, share: f32) -> Option<Surface>`: the new surface, or `None` to keep `osm`. `tagged` is false for `Unknown` and for edges with `flags::SURFACE_INFERRED`.
  - `apply_tlm_where` keeps its signature and return value. For each edge it marks, it applies `tlm_surface`, clears `flags::SURFACE_INFERRED` on a change, and logs one `info!` line `"tlm surface"` with six counts: filled, inferred-changed and tagged-overwritten, each to paved and to unpaved.

- [ ] **Step 1: Write the failing tests**

```rust
// src/import/official.rs
#[test]
fn tlm_surface_rule() {
    use Surface as S;
    // Unknown is filled when more than half of the samples agree.
    assert_eq!(tlm_surface(S::Unknown, false, TLM_HARD, 0.6), Some(S::Paved));
    assert_eq!(tlm_surface(S::Unknown, false, TLM_NATURAL, 0.6), Some(S::Unpaved));
    // Half is not enough: a two-sample stub with one vote each way stays as it is.
    assert_eq!(tlm_surface(S::Unknown, false, TLM_HARD, 0.5), None);
    assert_eq!(tlm_surface(S::Asphalt, false, TLM_NATURAL, 0.5), None);
    // Inferred values change when the class differs.
    assert_eq!(tlm_surface(S::Asphalt, false, TLM_NATURAL, 0.6), Some(S::Unpaved));
    assert_eq!(tlm_surface(S::Gravel, false, TLM_HARD, 0.6), Some(S::Paved));
    // Same class keeps the finer OSM value.
    for s in [S::Compacted, S::Gravel, S::Dirt, S::Grass, S::Rock, S::Unpaved] {
        assert_eq!(tlm_surface(s, true, TLM_NATURAL, 1.0), None);
    }
    for s in [S::Asphalt, S::Paved] {
        assert_eq!(tlm_surface(s, true, TLM_HARD, 1.0), None);
    }
    // Tagged values need TLM_OVERWRITE_SHARE.
    assert_eq!(tlm_surface(S::Asphalt, true, TLM_NATURAL, 0.79), None);
    assert_eq!(tlm_surface(S::Asphalt, true, TLM_NATURAL, 0.8), Some(S::Unpaved));
    assert_eq!(tlm_surface(S::Dirt, true, TLM_HARD, 0.9), Some(S::Paved));
    // No surface on the swisstopo way, or no match.
    assert_eq!(tlm_surface(S::Unknown, false, 1, 1.0), None);
    assert_eq!(tlm_surface(S::Unknown, false, 0, 0.0), None);
}
```

In `tests/import_attrs.rs`:

- `tlm_fills_unknown_and_clears_inferred`: one edge, `surface: Unknown`, on a `TLM_NATURAL` line → `Unpaved`, `IN_TLM` set. A second graph: `surface: Gravel` with `SURFACE_INFERRED`, on a `TLM_HARD` line → `Paved`, flag cleared.
- `tlm_overwrites_a_tagged_surface_only_when_fully_covered`: a tagged `Asphalt` edge of ~770 m (46.0, 7.0 → 46.0, 7.01) with a `TLM_NATURAL` line along all of it → `Unpaved`; with the line along the first 60 % only → still `Asphalt`, `IN_TLM` set.
- `junction_stub_keeps_its_surface`: one `Unknown` edge of ~8 m (46.0, 7.0 → 46.0, 7.0001: two samples), a `TLM_HARD` line ending at its first node and a `TLM_NATURAL` line starting at its second, each running away from the edge → still `Unknown`, `IN_TLM` set.
- `parallel_ways_keep_their_own_surface`: two edges 10 m apart (latitudes 46.0 and 46.00009), the first tagged `Asphalt`, the second `Unknown`; a `TLM_HARD` line on the first and a `TLM_NATURAL` line on the second → `Asphalt` and `Unpaved`.

- [ ] **Step 2: Run** `cargo test tlm_` — expected: does not compile.

- [ ] **Step 3: Implement.** Hard class is `Asphalt | Paved`; every other value but `Unknown` is natural. In `match_edges` the share is `votes[winner] / samples.len()`. `apply_official_where` reads `.0`.

- [ ] **Step 4: Run** `cargo test` — expected: all pass, including the untouched `tlm_flag_marks_only_edges_on_a_tlm_line` and `official_and_tlm_where_respect_mask`.

- [ ] **Step 5: Commit** `jj describe -m "import: surface from swissTLM3D BELAGSART (ADR 0155)" && jj new`

### Task 4: Wire the attribute file into the import

**Files:**
- Modify: `src/import/mod.rs:609-614`, `justfile:174-179`, `docs/layers.md` (Surface section, lines 32-33; mapped ways, line 53), `src/graph.rs` module doc (surface-inferred sentence)
- Test: `tests/import_attrs.rs`

- [ ] **Step 1: Write the test** `real_tlm_dbf_smoke`, `#[ignore = "reads the real swissTLM3D TLM_STRASSE.dbf from data/raw"]`: `read_tlm_belag("data/raw/tlm/TLM_STRASSE.dbf")` has more than 2,000,000 entries, and more than 500,000 each of `TLM_HARD` and `TLM_NATURAL`.

- [ ] **Step 2: Implement.** In `mod.rs`: `let dbf = tlm.with_extension("dbf");` read it when the file exists, otherwise `warn!` once that surfaces stay OSM-only and pass `&[]`. In the justfile add a second `trail-calc-zip-entry` call for `'TLM_STRASSEN\swissTLM3D_TLM_STRASSE.dbf'` → `"$raw/tlm/TLM_STRASSE.dbf"`, guarded by its own `[ ! -f … ]`, and fix the comment (83 MB more, 2.1 GB unpacked).

- [ ] **Step 3: Docs.** `docs/layers.md` Surface: add the swisstopo source, the rule table from the spec in two sentences, and "Unpaved" in the list of values. Mapped ways section: mention the `.dbf`.

- [ ] **Step 4: Run** `cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test` — expected: clean.

- [ ] **Step 5: Commit** `jj describe -m "import: fetch and use TLM_STRASSE.dbf" && jj new`

### Task 5: "Unpaved" in the client

**Files:**
- Modify: `web/src/map/segments.ts` (`SURFACES`, both `Math.min(s, 7)`), `web/src/components/RouteCard.tsx:22,43`, `web/src/components/MapView.tsx:66`, `web/src/styles.css:68` (add `--surface-9: #a39a6c;`), `web/src/routes/types.ts:71` (comment)
- Test: `web/src/map/segments.test.ts`

- [ ] **Step 1: Write the failing test.** Add `"s8"` to the test palette and:

```ts
test("surface 8 is Unpaved, anything above is Unknown", () => {
  assert.deepEqual(segmentColors(route([0, 0, 0], { surface: [8, 9, 7] }), "surface", p), ["s8", "s7", "s7"]);
  assert.equal(segmentLabel(route([0, 0, 0], { surface: [8, 0, 0] }), "surface", 0), "Unpaved");
  assert.equal(segmentLabel(route([0, 0, 0], { surface: [9, 0, 0] }), "surface", 0), "Unknown");
});
```

- [ ] **Step 2: Run** `node --test web/src/map/segments.test.ts` — expected: FAIL.

- [ ] **Step 3: Implement.** `SURFACES` gains `"Unpaved"` at index 8. A byte above 8 maps to 7 (Unknown), not to 8: replace `Math.min(s, 7)` with one shared `surfaceIndex(s)` exported from `segments.ts` and use it in `RouteCard.tsx` too. Palettes map `[1..9]`.

- [ ] **Step 4: Run** `node --test web/src/map/segments.test.ts && (cd web && npm run typecheck)` — expected: pass.

- [ ] **Step 5: Commit** `jj describe -m "web: Unpaved surface in legend and colouring" && jj new`

### Task 6: Street View and Komoot entries in the map menu

**Files:**
- Modify: `web/src/map/info.ts` (two helpers), `web/src/components/MapMenu.tsx` (two entries after "Copy coordinates", flip threshold)
- Test: `web/src/map/info.test.ts`

**Interfaces:**
- Produces: `export const streetViewUrl = (p: LatLon) => string`, `export const komootUrl = (p: LatLon) => string`.

- [ ] **Step 1: Write the failing test**

```ts
test("photo links open at the point, five decimals", () => {
  const p = { lat: 47.349612, lon: 8.491549 };
  assert.equal(streetViewUrl(p), "https://www.google.com/maps/@?api=1&map_action=pano&viewpoint=47.34961,8.49155");
  assert.equal(komootUrl(p), "https://www.komoot.com/plan/@47.34961,8.49155,15z");
});
```

- [ ] **Step 2: Run** `node --test web/src/map/info.test.ts` — expected: FAIL.

- [ ] **Step 3: Implement.** In `MapMenu.tsx`, inside the same `Show` as "Copy coordinates" and after it, two `<button role="menuitem">` entries (the menu styles buttons): "Street View here" with `<small>Opens Google Maps</small>` and the `Camera` icon, "Komoot here" with `<small>Opens the Komoot planner</small>` and the `Images` icon. Each calls `window.open(url, "_blank", "noopener")` then `props.onClose()`. Raise the upward-flip threshold in `style()` from 290 to 390 (two entries with a second line, about 50 px each), then check in the browser that the full menu, right-clicked at the bottom edge with a route selected, stays inside the window.

- [ ] **Step 4: Run** `node --test web/src/map/info.test.ts && (cd web && npm run typecheck)` — expected: pass.

- [ ] **Step 5: Commit** `jj describe -m "web: Street View and Komoot links in the map menu (ADR 0156)" && jj new`

## Not in this plan

No Swiss re-import (owner, 2026-12-20: "No need to re-import switzerland"). The cells in `/shared/ayoo-trail` keep their OSM-only surfaces, so the swisstopo surfaces and the `tlm surface` counts first appear at the owner's next `just data ch && just import ch --force`. `TLM_STRASSE.dbf` is not in `/shared/ayoo-trail/raw/tlm`, so `real_tlm_dbf_smoke` stays ignored and unrun here.
