# 0145: User-set penalties

Date: 2026-11-22. Migrated from docs/decisions.md (D109).

## Decision

User-set penalties: repeat penalty (×0.01–×1000, default 5; below 1 allowed, the A* bound scales with it), soft avoid areas (×1–×1000, default 5) and soft prefer areas (×0.001–×1, default 0.5), one value for all areas, start stem (0–5000 m, default 500) and loop overlap (0–100 %, default 50). Untagged ×1.3, climb discount and ranking weights stay fixed. Ranges are the builder's call.

## Why

Owner picked repeat, area strengths ("one for all"), stem and overlap; "Yes, ×0.01 to ×1000" for repeat.
