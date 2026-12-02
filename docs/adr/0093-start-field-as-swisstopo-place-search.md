# 0093: Start field as swisstopo place search

Date: 2026-11-19. Migrated from docs/decisions.md (D57).

## Decision

The start field is also a place search: type-ahead against swisstopo's SearchServer (`api3.geo.admin.ch`, `type=locations`, CH only, keyless, CORS, called from the browser like the WMTS in ADR 0057), up to 6 two-line results (name, then kind · municipality). The crosshair button keeps "tap the map". A searched start keeps its name (localStorage) and the map flies to it. Labels arrive as HTML and are parsed to plain text, never rendered.

## Why

Owner chose swisstopo search over Photon, and "field becomes search box".
