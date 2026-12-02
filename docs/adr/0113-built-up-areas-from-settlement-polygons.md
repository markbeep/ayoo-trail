# 0113: Built-up areas from settlement polygons

Date: 2026-11-19. Migrated from docs/decisions.md (D77).

## Decision

Built-up areas are mapped settlement polygons only (landuse residential, commercial, industrial, retail) of at least 1 ha; OSM place nodes no longer become circles (hamlet/village 300 m, town 1 km, city 2 km), and the "near" class shrinks from 200 m to 50 m. Before, 38 % of all CH path length was "inside a settlement" and 20 % "near" one, so Away from towns had little to choose from (Wattwil loops were 10–12 km of 15 built-up at any weight). Needs a graph re-import.

## Why

Owner chose "Polygons only".
