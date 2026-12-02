# 0076: Own-styled OSM vector base map

Date: 2026-11-19. Migrated from docs/decisions.md (D40).

## Decision

Default base map is an own-styled OSM vector map (OpenFreeMap tiles, OpenMapTiles schema, keyless, Europe-wide) whose colours follow the UI tokens. Relief is MapLibre `hillshade` over Mapterhorn DEM tiles (Europe). swisstopo Topo and Satellite stay as alternate base maps (CH only). Coverage growth beyond CH does not reshape the map design. Refines ADR 0057.

## Why

Owner: "I don't want to have to redesign everything once the layer changes".
