# Fast cell assembly

Spec: handoff item 2 (80 km Tübingen profile): `assemble_cells` is 54% of release
latency. Fix: direct SoA assembly from mmapped cells, and query per-cell snap grids
instead of rebuilding the snap index. No `--release` in `just dev` (owner, 2026-12-01).

Baseline (`cargo run --release --example assemble_prof`, warm): 637 ms
(copy into GraphWriter 120 ms, snap index 273 ms, column flatten ~200 ms, from_bytes 50 ms).

## Task 1: direct SoA concat + per-cell snap parts

- Test first: `assemble` output equals the old GraphWriter path (nodes, elev, edges,
  attrs, geometry, anchors, adjacency) and snaps equal at sampled points.
- `graph.rs`: `Graph::concat` writes the packed buffer from cell columns; the assembled
  graph keeps the cells as snap parts (geometry offset per cell) and `snap_filtered`
  takes candidates from them, distances in the assembled projection as before.
- Verify: `just check`; `assemble_prof` before/after.
