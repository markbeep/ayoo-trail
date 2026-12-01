# 0030: Edits keep untouched legs

Date: 2026-12-01. Source: owner. Refines D101/ADR 0011.

## Decision

- Edits re-route only the legs they touch: insert → the two new legs, move → the two legs at
  the via, remove → the merged leg. Every other leg keeps its geometry through `/api/route`'s
  `keep`. Settings changes re-route everything.

## Builder's calls (inferences, to confirm)

- `keep` is one entry per leg: the leg's `[lon, lat]` polyline as the server last returned it,
  or `null` to route it. Omitted or empty routes every leg. At most 50 000 points in all.
- The server reproduces a kept leg by A* restricted to its corridor: the edges whose every
  vertex is on that polyline at the 1e-6 rounding of the response, plus the start and end snap
  edges. When the corridor does not connect the snaps (the graph changed, or the polyline is
  off the graph), that leg is routed normally.
- An edge whose vertices all lie on the polyline but that the leg did not traverse (a chord
  between two of its vertices) is in the corridor too, so it can shortcut the kept leg.
