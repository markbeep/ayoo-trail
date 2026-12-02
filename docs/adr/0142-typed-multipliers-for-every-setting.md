# 0142: Typed multipliers for every setting

Date: 2026-11-22. Migrated from docs/decisions.md (D106).
Superseded in part by ADR 0012.

## Decision

Every setting is a typed multiplier on the thing it acts on (asphalt, marked trail, full forest, town, busy road, wide view; hills on the steepest band, technical on T4+): below ×1 prefers, above avoids, ×1 is off, range ×0.001–×1000. The API keeps ADR 0087 exponents (`multiplier = key^w`), now signed in [−100, 100] for surface/official/forest/urban/traffic/view and [0, 100] for slope/tech; hills and technical keep their shape controls and their × is strength only (builder's call: a negative exponent there would prefer untagged trails). The × field scrubs like Photoshop: drag left/right on a log scale, click to type. Refines ADR 0087/0092.

## Why

Owner chose "one × per setting"; "make the multiplier input field work like on photoshop".
