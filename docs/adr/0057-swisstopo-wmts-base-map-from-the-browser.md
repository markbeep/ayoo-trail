# 0057: swisstopo WMTS base map from the browser

Date: 2026-11-16. Migrated from docs/decisions.md (D21).
Refined by ADR 0076.

## Decision

Base map is swisstopo WMTS fetched directly by the browser; the server does not proxy tiles. Our own overlay tiles are PMTiles served by `trail-server` when layers land.

## Why

Verified CORS `*` and CDN caching on `wmts.geo.admin.ch`; OGD terms allow it with attribution.
