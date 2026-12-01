# 0023: One continuous map stored in H3 cells

Date: 2026-12-01. Source: owner. Supersedes the serving model of ADR 0021 (country
shards). Design: `docs/superpowers/specs/2026-12-01-cell-pieces-design.md`.

## Decision

- Coverage should grow to Europe or the world while memory stays low. The map is
  one continuous graph, so cross-border routes work.
- It is stored in H3 resolution-5 cells. A request loads only the cells around it.
- The unit is a whole cell. One import run builds it from every extract that
  covers it, and the country is only a label per way, which picks the trail rules
  and the DEM.
- Border cells toward countries that aren't covered (e.g. AT, FR) may be
  incomplete until those countries are added.
- Memory is a soft limit: mmapped files plus the OS file cache, with no hard
  eviction budget.
- A refresh covers one country at a time.
- Transit stays one timetable per country, so there is no cross-border travel
  time.
- ~~No island labels. The start snaps to the nearest way, and fails if no loop is
  found there.~~ Amended by ADR 0024: `snap_start` prefers the assembled graph's
  main component within `max_m`, with fallback to any component.
- The view, town and road overlays are hidden when zoomed out too far.
- The target box for CH + DE is 4 GB RAM and 2 CPUs.
- Swiss output no longer has to be byte-identical.

## Builder's calls (inferences, to confirm)

- Cells are H3 resolution 5, about 250 km².
- The overlays show from zoom 9 up.
- Country labels come from Natural Earth admin-0 at 1:10m.
- Per request, the engine assembles a small graph from the needed cells and runs
  the existing routing code on it.
- Connected groups are still labelled on that assembled graph for the start
  snap (ADR 0024), vias, must-pass points and waypoints.
