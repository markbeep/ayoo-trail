# 0103: Snaps respect graph connectivity

Date: 2026-11-19. Migrated from docs/decisions.md (D67).

## Decision

Snaps respect graph connectivity. The CH graph has ~12,000 islands (33k of 2.8M nodes: station stairs, platforms, courtyards) that the main network can't reach. A via on one made A* explore all ~2.8M reachable nodes before failing, which accounted for 90 %+ of the work at Wattwil and Geneva (4–6 s per request). At Zürich HB the start snapped onto a 2-node stairs island, so no loops at all. Components are labeled by union-find over all edges when the server starts (~0.15 s, no graph format change). The start prefers the main network within the snap radius, vias stay in the start's component, and `/api/route` rejects waypoints on different components up front. 15 km, release: Wattwil 4.2 s → 63 ms, Geneva 6.2 s → 0.37 s, Zürich 0 loops → 6 in 0.7 s, Bichelsee unchanged (53 ms).

## Why

Owner asked why Wattwil was slow and Bichelsee fast.
