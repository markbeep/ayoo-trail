# 0031: Marked trails above loops

Date: 2026-12-01. Source: owner. Refines ADR 0029.

## Decision

- With Marked trails on, the trail layers draw above all loops (below markers and handles).
- The selected loop is a hollow tube only while Marked trails is on: two thin edges with a gap
  (`line-gap-width`), so the marked trail shows inside. The edges carry the Color-by colors.
  With Marked trails off, the solid line is unchanged. Candidates are unchanged.
- Tapping the selected loop (outside edit mode, Marked trails on) opens the marked-route
  popup. Tapping a candidate loop selects it. In edit mode a tap still adds a via.

## Rejected

- Blue border with a white core: blue would be confused with the blue marked trails.

## Builder's calls (inferences, to confirm)

- Edge width 2.5, gap = the old core width, white hairline 2 outside the edges.
- If `line-gradient` with `line-gap-width` does not render, the edges fall back to the plain selected color.
