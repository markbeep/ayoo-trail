# 0133: Prefer areas and soft or hard areas

Date: 2026-11-20. Migrated from docs/decisions.md (D97).

## Decision

Prefer areas and a soft/hard toggle. Areas are avoid or prefer, soft or hard: soft avoid `penalize` (×5), hard avoid `block`, soft prefer `prefer` (cost ×0.5, A* bound scaled the same, a starting point to tune), hard prefer `must` (must pass inside the circle: snapped to the nearest reachable trail in it and added as a fixed via in every seed, ordered with the free vias by bearing; at most 5). The map menu adds "Prefer area here" and "Make hard"/"Make soft" on an area; soft edges dashed, hard solid; avoid red end, prefer green end of the cost ramp. Errors: must-pass unreachable; must-pass too far (the shortest loop through them is over the distance tolerance, message gives the km); no loop (no seed works, or with hard avoids the closest loop is >50 % off the distance; the 50 % rule is the builder's call, without hard avoids ADR 0123 stays). No "must-pass hurts the score" hint for now. Share links carry a kind/hard flag per zone (`A`, `p`, `P`; none = soft avoid, so old links still parse).

## Why

Owner, 2026-11-20: a preferred point "like POIs (peaks, toilets) I want to run past"; "avoid/preferred points … from soft suggestions to hard must (not) pass … a toggle"; chose the menu toggle, an error with the minimum distance, and no score hint.
