# 0097: Score bars colored on hover

Date: 2026-11-19. Migrated from docs/decisions.md (D61).

## Decision

Hovering the selected route (map or elevation profile) colours each score bar by that term at the hovered point, on the cost ramp, so a red stretch shows which terms make it bad. The route JSON gains `terms`: per stretch, its start vertex `i` and each term's factor divided by the best factor the weights allow (1 = ideal); colour steps at 1.05/1.2/1.5/2.2. Bar lengths stay loop-wide. ~240 KB for six 15 km loops.

## Why

Owner: "color the different filters/metrics when hovering over the route so I can more clearly see what is bad".
