# 0030: Edits keep untouched legs

Date: 2026-12-01. Source: owner. Refines ADR 0137/0011.

## Decision

- Edits re-route only the legs they touch: insert → the two new legs, move → the two legs at
  the via, remove → the merged leg. Every other leg keeps its geometry through `/api/route`'s
  `keep`. Settings changes re-route everything.

## Builder's calls (inferences, to confirm)

- `keep` is one entry per leg: the leg's `[lon, lat]` polyline as the server last returned it,
  or `null` to route it. Omitted or empty routes every leg. At most 50 000 points in all.
- The server reproduces a kept leg by A* restricted to its corridor: the edges whose every
  segment (consecutive vertex pair, either order) is a consecutive pair on that polyline at the
  1e-6 rounding of the response, plus the start and end snap edges. An edge joining two of the
  leg's vertices that the leg did not traverse is not in it. When the corridor does not connect
  the snaps (the graph changed, or the polyline is off the graph), that leg is routed normally.
- Every via's snap point is a vertex of the returned geometry, even where the route runs
  straight through it mid-edge (steps are not merged across a leg boundary), so the client
  can split the polyline into legs exactly.
