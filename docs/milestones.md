# ayoo — v1 implementation status

The 16-task v1 plan (2026-11-17, revised by D29–D42) is executed. The full plan
text, with its per-task tests, is in the jj history before 2026-11-20; the code
and `docs/decisions.md` are the record of what was built.

- [x] **M1 — Engine core** (tasks 1–5): graph file, snapping, cost model, A*.
- [x] **M2 — Import** (tasks 6–8): Swiss OSM, swissALTI3D DEM, Wanderwege into `graph.bin`.
- [x] **M3 — Generator** (tasks 9–10): seeds, via placement, radius and climb tuning, dedup (D39, D83–D87, D92, D94).
- [x] **M4 — API** (tasks 11–12): `health`, `route`, `generate`. No response cache (D39).
- [x] **M5 — Frontend** (tasks 13–14): map, query, loop cards, GPX, drag editing (D54), avoid areas (D90), share links (D91).
- [x] **M6 — Ship** (tasks 15–16): Docker image and compose stack (D64, D88), `just smoke`, README.

Next work is tracked in `docs/brief.md` (backlog and open questions).

## Germany shard (2026-12-01)

Built on 24 cores, 61 GB RAM. Peak RSS is `ru_maxrss` of the process (no `/usr/bin/time` on this machine); the release binaries were run directly.

| Step | Duration | Peak RSS | Output |
|------|----------|----------|--------|
| `just data de` (4.6 GB OSM, 94 GLO-30 tiles, gtfs.de) | 3 min 41 s | n/a | 4.6 GB pbf, 2.8 GB `glo30`, 2.6 GB `gtfs-de` |
| `trail-calc-import --region de` | 512 s | 16.9 GB | `graph.bin` 3.2 GB (21.5 M nodes, 27.6 M edges), `roads.bin` and `town.bin` 56 MB each |
| `trail-calc-view --region de` | 244 s | 2.7 GB | `view.bin` 63 MB (54.4 M cells) |
| `trail-calc-transit --region de` | 6.9 s | 0.58 GB | `transit.bin` 98 MB (252 k stations, 4.5 M connections) |

- 5 of the 99 GLO-30 tiles are sea-only (N54 E005–E006, N55 E005–E007) and were skipped (HTTP 404).
- Server with ch, de and demo loads in about 5 s. 15 km `tlm_only` loops at Freiburg, Garmisch and Berlin Grunewald return 200 with 6 routes each. Basel SBB to Lörrach as A→B returns 422 ("no trail near the finish").
- `scripts/ch-baseline.sh compare data` reports "baseline identical" with all three shards loaded. `just smoke` passes.

## Cell map (2026-12-01)

Built on the same 24-core, 61 GB machine (peak RSS from Python `resource.getrusage(resource.RUSAGE_CHILDREN).ru_maxrss`), using the release binaries after fetching `data/raw/ne_10m_admin_0_countries.geojson` and keeping existing `data/{ch,de}/{view,transit}.bin`:

| Step | Duration | Peak RSS | Output |
|------|----------|----------|--------|
| `trail-calc-import --region ch --force` | 197.0 s | 5.46 GiB | 214 cells, 2.78 M nodes, 3.48 M edges (273,013 km), 13,119 anchors; `town.bin` / `roads.bin` 7.4 MiB each |
| `trail-calc-import --region de --force` | 894.8 s | 18.13 GiB | 1,729 cells (2 inputs incl. CH border), 21.75 M nodes, 27.84 M edges (2,500,471 km), 72,291 anchors; `town.bin` / `roads.bin` 53.1 MiB each |
| `just import hu` (ADR 0025, 2026-12-01) | 70.2 s | not measured | 418 cells, 1.51 M nodes, 1.97 M edges (314,736 km), 7,461 anchors, DEM missing 0.00 %; `town.bin` / `roads.bin` 15.4 MiB each; `just view hu` 56.7 s; `just data hu` 8.5 min (316 MB PBF, 28 GLO-30 tiles) |

- `data/cells/`: 1,929 cell files, 3,713,670,832 bytes total (3.46 GiB; avg 1,880.1 KiB, max 23.44 MiB).
- Server (`DATA_DIR=data`, `RAYON_NUM_THREADS=2`, `/proc/<pid>/status`):
  - Startup: 0.103 s; `RssAnon` 1.05 MiB (1,072 kB, target < 200 MB), `RssFile` 6.27 MiB, `VmRSS` 7.32 MiB.
  - Concurrent 80 km loops (Freiburg `47.995, 7.850` and Zürich HB `47.378, 8.540`): wall 2.78 s (Freiburg 1.49 s, 6 routes, 76,746 m; Zürich HB 2.76 s, 6 routes, 83,399 m); peak `RssAnon` 1,084.72 MiB (1.06 GiB, target < 4 GB), `RssFile` 381.92 MiB, `VmHWM` 1,443.63 MiB.
  - Single loop latencies: 15 km Freiburg 0.19 s (6 routes, 15,773 m), 15 km Zürich HB 0.32 s (6 routes, 15,132 m); 80 km Freiburg 1.18 s, 80 km Zürich HB 2.24 s.
  - Assembly, 80 km Tübingen (`48.5216, 9.0576`, 64 cells, 1.46 M nodes, `cargo run [--release] --example assemble_prof`, warm cache): release 637 ms → 42 ms, debug 0.39 s (7.87 s in the earlier server profile) after direct column concatenation and per-cell snap indexes (2026-12-01).
  - 80 km Tübingen `/api/generate`, release server, warm cache, after view scores moved into the cells (ADR 0026, 2026-12-01): `profile:{}` 0.61–0.65 s (was 1.53 s), default Hilly (`4800 m`, 0.8) 1.72 s (was 2.54 s); first call cold 1.25 s.
  - Re-import for graph format v4 (2026-12-01, release, all three view grids present): `ch` 539.6 s (now also reads the DE extract for border cells), `de` 937.2 s, `hu` 68.3 s; 2,347 cells. `scripts/ch-baseline.sh compare data` 15/15 ok, one route +0.5 % (inferred, not checked: CH border cells now carry the DE extract's ways).
  - Cross-border A→B Basel SBB (`47.547, 7.589`) to Lörrach (`47.615, 7.661`), 15 km: HTTP 200 in 0.10 s, 2 routes (first 15,505 m).
  - Travel time `POST /api/travel` from Lörrach (`47.615, 7.661`, 60 min): HTTP 200 in 0.07 s, 446 German stations (polygon-based `transit_for`).
- `scripts/ch-baseline.sh compare data`: passes (13/13 generate responses HTTP 200 with ≥ 1 route within +0.0 % to +6.5 % of recorded first-route distance; z=10 `view` 221,728 B and `town` 68,403 B PNGs). `just smoke` and `cargo test --release --test bichelsee --test churfirsten -- --ignored` pass.
