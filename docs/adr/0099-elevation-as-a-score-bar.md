# 0099: Elevation as a score bar

Date: 2026-11-19. Migrated from docs/decisions.md (D63).
Superseded by ADR 0111.

## Decision

Elevation becomes a score bar: with a climb target it leads the breakdown ("920 m of climb, aiming for 900 m", value `min(C,T)/max(C,T)`), its Adjust panel holds the climb controls, and it counts in the score as a seventh term of ADR 0080's geometric mean (`100·(ratio·match)^(1/7)`); with Max there is no target and the score stays six-term. `/api/route` takes `climb_target_m` so edits keep the bar. The slope bar is renamed **Gradient** (steepness, not amount). "How closely should loops match" defaults to 0.8, and its tolerance tightens with it (±15 % at Roughly to ±3 % at Exactly). Bichelsee 15 km / 900 m: best loop 920 m (was 818 m). Phones show the map attribution as MapLibre's compact ⓘ (open on load, folded on first move). Amends ADR 0080 and 0088.

## Why

Owner chose "count it" and the 0.8 default.
