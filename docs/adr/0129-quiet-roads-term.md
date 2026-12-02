# 0129: Quiet roads term

Date: 2026-11-20. Migrated from docs/decisions.md (D93).

## Decision

Busy roads get their own term, **Quiet roads** (`weights.traffic`, 0–4 like the others, default 1), with its own score bar and slider. Factor by OSM highway class: trails, tracks, service and living streets 1.0, unclassified and residential 1.1, tertiary 1.3, secondary 1.6, primary 2.0 (proposed defaults). It multiplies with Surface, so an asphalt main road costs more than an asphalt farm lane. The class is carried in `HotEdge` (still 28 B), so the graph format doesn't change. The headline score (ADR 0120) takes the root over seven terms, eight with a climb target. Bar detail: km on main roads (tertiary and up) and on minor ones.

## Why

Owner, 2026-11-20 (Q24): "penalize more populated roads more"; chose its own bar and slider.
