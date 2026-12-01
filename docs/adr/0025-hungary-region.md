# 0025: Hungary region

Date: 2026-12-01. Source: owner asked for Hungary download and import support; the rest are
builder's calls.

## Decision

- New region `hu` (`HU` in Natural Earth), bbox 45.6–48.7 N, 16.0–23.0 E, from Geofabrik's
  `hungary-latest.osm.pbf`.
- Hungary uses the non-Swiss rules of ADR 0022: Copernicus GLO-30 elevation, OSM hiking
  relations as marked trails, and the same "mapped ways" filter.

## Builder's calls (inferences, to confirm)

- **Grid:** ETRS89 / UTM 34N (EPSG:25834, central meridian 21° E) for view, town and road
  grids. Hungary lies 16–23° E, at most 5° from 21° E. UTM 32N (9° E) would be up to 14° off,
  about 1.3% scale error at the eastern border. The national EOV grid (EPSG:23700) would
  need its own oblique projection code.
- **No transit yet:** `/api/travel` has no Hungarian origins until a GTFS feed is chosen (Q32).
