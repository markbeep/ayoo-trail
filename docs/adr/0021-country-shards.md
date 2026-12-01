# 0021: Coverage grows by country shards

Date: 2026-12-01. Source: owner. Lifts the design.md non-goal "Coverage outside Switzerland". Serving model superseded by ADR 0023.

## Decision

- Coverage is split by country. Each country is its own **shard**: its own graph, view,
  town and road grids, and transit timetable, built by its own import.
- One server opens every shard (graphs stay mmapped), and each request goes to the shard
  that holds its start.
- Loops and A→B routes that cross a border are not supported. A stop outside the start's
  shard fails as an off-network point does today.
- Germany is the second shard and is built from the whole country directly (`germany-latest.osm.pbf`),
  with no demo region first.
- Everything works in Germany: routing, 360° view, the Towns and Loud roads overlays,
  Travel time (German GTFS), and the hiking-trail overlay (ADR 0022).

## Builder's calls (inferences, to confirm)

- Shard files live in `$DATA_DIR/<shard>/` (`data/ch/graph.bin`, `data/de/graph.bin`, …).
  A `graph.bin` directly in `$DATA_DIR` is no longer loaded; the deploy files move to the
  new layout (owner, 2026-12-01).
- Swiss routes stay the same through the change, unless keeping them would make it much
  more complex (owner, 2026-12-01).
- A request goes to the shard whose graph snaps the start closest (within the snap limit).
  Border areas covered by two extracts therefore go to whichever has the nearer way.
- Ties go to `ch` by name, so German starts within about 0.5 km of the border can be served
  from the CH extract's fringe, which has no hiking-relation marking: they get fewer loops.
- Grids are stored in each country's own metric grid: LV95 for CH, ETRS89 / UTM 32N
  (EPSG:25832) for DE.
