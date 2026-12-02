# 0073: Technical defaults from the plan review

Date: 2026-11-18. Migrated from docs/decisions.md (D37).
Superseded by ADR 0086.

## Decision

Technical defaults accepted with the plan: CSR adjacency section in `graph.bin`; snap over a segment R-tree with a profile-aware predicate; bridges/tunnels interpolate elevation; geometry Z densified where the DEM profile deviates > 3 m; forest from OSM multipolygons too (`landuse=forest`, `natural=wood` only); no GDAL (GeoTIFF via `tiff`, GPKG via `rusqlite`); server starts without a graph and `/api/route` answers 503.

## Why

Plan review 2026-11-18, approved by the owner.
