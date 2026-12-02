# 0090: Drag editing and color by cost

Date: 2026-11-19. Migrated from docs/decisions.md (D54).
Refined by ADR 0096.
Refined by ADR 0137.
Refined by ADR 0011.
Superseded in part by ADR 0018.

## Decision

Drag editing on the selected loop: its via points are handles. Drag one to move it, drag the line (mouse) to insert a point on that leg, click or tap a handle to remove it (start, finish and one turn point stay). Each edit re-routes through `/api/route` with the loop's own climb pressure; Undo steps back and Reset returns to the loop as generated. Edited loops keep their points through live refreshes (ADR 0091) and re-route under the new settings. The start and finish have no handle: move the start in the query card. "Colour by cost" paints the selected line by cost per metre (`cost_per_m` per vertex in the route JSON; five buckets split at 0.8/1.1/1.6/2.4, 0.63 = a flat marked forest trail), and hovering shows the value.

## Why

Owner: drag to re-plan and to debug the cost model; chose "Colour line by cost".
