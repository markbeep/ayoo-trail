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
