# 0118: Approach to preference-following loops

Date: 2026-11-19. Migrated from docs/decisions.md (D82).
Superseded in part by ADR 0128.

## Decision

Q26 approach: (1) turning points from the start's shortest-path tree under the user's weights, cheapest per meter in each heading sector, with anchors as a bonus; (4) rank loops within the distance tolerance by the user's weighted score; then measure, and add (3) local search on the best loops only if they still don't follow the sliders. Rejected: a cost map of grid cells (blind to connectivity), exact or ratio-cycle methods (too slow or can't pin start and length).

## Why

Owner chose "1 + 4, then 3".
