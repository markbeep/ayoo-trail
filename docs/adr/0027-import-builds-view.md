# 0027: The import builds the view scores

Date: 2026-12-01. Source: owner ("build it in the import and remove trail-calc-view").

## Decision

- `trail-calc-import` builds `$DATA_DIR/<region>/view.bin` when it is missing, then bakes it
  into the cells (ADR 0026). `trail-calc-view`, `just view` and the compose `view` service
  are gone. This replaces ADR 0026's "`trail-calc-view` runs before `trail-calc-import`".
- `view.bin` stays on disk: the server renders the 360° view overlay tiles from it.
- An existing `view.bin` is reused: it depends only on the DEM, not on OSM, and takes
  minutes per country. `--rebuild-view` recomputes it.

## Builder's calls (inferences, to confirm)

- The grid covers the bbox of the region's Natural Earth polygons (the clip box for
  `demo`), where the standalone tool used the hand-set region bbox; new grids are slightly
  smaller. Swiss regions use swissALTI3D alone, others GLO-30, as before.
