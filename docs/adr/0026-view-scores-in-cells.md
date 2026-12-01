# 0026: View scores baked into the cells

Date: 2026-12-01. Source: owner chose option C ("bake the view score into the cells at
import") over skipping non-overlapping grids or scoring lazily when the view weight is 0.

## Decision

- The graph format (v4) has two more byte columns: `node_view` per node and `view` per edge
  (`EdgeAttrs::view`). The importer fills them from each covered country's `view.bin`
  (`view::apply_view`); the server copies them like any other column and no longer samples
  grids per request (`Graph::set_view` is gone).
- `trail-calc-view` runs before `trail-calc-import`. Rebuilding `view.bin` needs a re-import.
  An import without `view.bin` logs a warning and writes zeros (no view term, no view bar).
- Cells written before v4 fail to load (`unsupported graph file version 3`); every country is
  re-imported once.

## Builder's calls (inferences, to confirm)

- Each edge reads its own country's grid first, then the others in order, where the server
  used to take the first grid with data in directory order. Border edges get the score from
  their own country's DEM (swissALTI3D in CH, GLO-30 elsewhere).
- A node takes the grid order of the first edge that touches it.
- `Graph::has_view` (the "km with a wide view" bar) is true when any edge has a non-zero score.
