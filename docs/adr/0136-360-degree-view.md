# 0136: 360 degree view

Date: 2026-11-22. Migrated from docs/decisions.md (D100).

## Decision

360° view (viewshed): a precomputed score per 100 m cell, "how far you see" (mean log-scaled skyline distance over 32 azimuths, from swissALTI3D), shown as a map overlay and used as a cost term `view` with **default weight 0**. With the weight up, routes favour high-view edges, and vias, re-picked on every setting change, are pulled to high-view nodes (the pull ADR 0128 deferred). It has its own score bar; the total score stays measured at default weights (ADR 0080), where the view is off, so it doesn't change; the bar only shows when the server has `view.bin`. Built in 80 s for CH (`just view ch`). Rays skip the first 300 m: at 100 m resolution a neighbouring cell at your own height would hide every view across a valley. Factor 1.0 at score ≤ 60 down to 0.7 at ≥ 200 (CH p10 55, median 93, peaks 225–240); "wide view" = score ≥ 160. Measured, 21 km, best loop, view weight 0 → 4: Herisau bar 0.73 → 0.79 (wide view 0 → 2.4 km), Rigi foot 0.82 → 0.84; Wattwil 15 km barely moves. The pull is modest and a tuning item (Q17).

## Why

Owner, 2026-11-22: chose overlay + cost term + re-picked pulled vias, "how far you see", default off.
