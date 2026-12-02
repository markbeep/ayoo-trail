# 0107: Score bars show weighted contribution

Date: 2026-11-19. Migrated from docs/decisions.md (D71).
Refined by ADR 0109.
Superseded in part by ADR 0110.

## Decision

Score bars show weighted contribution: each bar's track is as long as its importance slider's position (Normal = half, Above all = full, Off = a stub; Elevation uses "Stick to it"), drawn over a full-width lane, and the fill stays `best ÷ actual` under the user's weights. A higher weight that the loop can't satisfy now reads as a longer track with a bigger gap instead of a bar that just shrinks. The bar math is unchanged.

## Why

Owner: "Away from towns" dropped as its weight rose around Zürich; chose "Weighted contribution" over fact-only bars.
