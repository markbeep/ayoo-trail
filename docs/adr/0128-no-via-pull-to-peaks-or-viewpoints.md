# 0128: No via pull to peaks or viewpoints

Date: 2026-11-20. Migrated from docs/decisions.md (D92).

## Decision

Via points are no longer pulled to peaks or viewpoints: each goes to the cheapest node near its seed point under the user's weights (ADR 0119), nothing else. Anchors stay in `graph.bin`; they come back as a pull only with a viewshed term the user turns up. Supersedes the anchor part of ADR 0118.

## Why

Owner, 2026-11-20 (Q26): "vias shouldnt be pulled to peaks or viewpoints" until the viewshed metric exists and is emphasized.
