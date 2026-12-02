# 0132: Max climb finds the hilliest loops

Date: 2026-11-20. Migrated from docs/decisions.md (D96).

## Decision

Max climb finds the hilliest loops. It had fixed climb pressure at its ceiling and stopped at the first loop of the right length, but climb isn't monotonic in pressure (Bichelsee's 811 m loop came from 0.75), so a 900 m target found hillier loops than "max". Now "max" walks the pressure bracket like an unreachable target (from half its strictness upward) and keeps the attempt with the most climb, ranked by total climb over the asked distance instead of climb per km of the loop (a shorter loop no longer wins on rate). 15 km, best loop of six, old → new max: Bichelsee 758 → 811 m, Wattwil 1035 → 1035, Zürich HB 670 → 698, Geneva 418 → 435, each now equal to the best any climb target finds; also faster (fewer attempts at pressure 1). Test: `tests/bichelsee.rs` `max_climb_climbs_at_least_as_much_as_a_target`. Loops under Max stay ordered by score (ADR 0120), so the hilliest can be any letter (owner's choice).

## Why

Owner, 2026-11-20: "Max should find the routes with the most elevation"; kept score order.
