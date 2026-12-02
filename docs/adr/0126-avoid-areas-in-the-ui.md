# 0126: Avoid areas in the UI

Date: 2026-11-20. Migrated from docs/decisions.md (D90).

## Decision

Avoid areas in the UI: long-press (touch) or right-click opens the map menu with "Avoid area here", which drops a 300 m circle. Drag its center to move it, drag the handle on its edge to resize it (50 m–5 km), long-press or right-click it to remove it. Zones are sent as `penalize` only (no hard Block in the UI); at most 32, like the server limit. They are kept in localStorage and changing one regenerates live (ADR 0091).

## Why

Owner, 2026-11-20: "markers you can place and then adjust the radius of the zone around it"; chose penalize only and long-press/right-click.
