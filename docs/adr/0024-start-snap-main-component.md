# 0024: Start snap prefers the main component on the assembled graph

Date: 2026-12-01. Source: owner. Amends ADR 0023's start-snap bullet.

## Decision

- `Graph::snap_start` prefers the largest connected component (`main_component(access)`) within `max_m`, falling back to any allowed edge when the main network is out of range.
- **Why:** Assembled per-request graphs already label connected components lazily (`edge_component`) for vias, must-pass points, and waypoints, so preferring the main component costs zero startup RAM and keeps starts beside disconnected station stairs or courtyard paths (such as Zürich HB) on the routable network.
