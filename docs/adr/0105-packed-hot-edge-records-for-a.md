# 0105: Packed hot edge records for A*

Date: 2026-11-19. Migrated from docs/decisions.md (D69).

## Decision

A* reads one packed record per edge (`HotEdge`: endpoints, length, grade bands, surface, sac, forest, urban, official, flags; 28 B, ~100 MB for the CH graph, built when the server starts) instead of ~10 separate columns of the memory-mapped graph, and its heuristic is a planar distance at the goal's latitude (×0.99 so it stays below the haversine) instead of a haversine per node. `pull` skips anchors outside the latitude band before the haversine (13.8k anchors were scanned for every via). Searches, loops and costs are unchanged. 20 km on one thread, release: Wattwil 297 → 178 ms, Bichelsee 236 → 133 ms, Zürich 2.26 → 1.30 s, Geneva 0.99 → 0.59 s (with a 1,200 m climb goal ~1.7× too). A request still runs 200–500 A* searches over a region of 12k (Wattwil) to 124k (Zürich) nodes, so it settles that region ~100 times; that, not per-edge cost, is what remains.

## Why

Owner: generation must take low milliseconds for ~20 km on weaker hardware.
