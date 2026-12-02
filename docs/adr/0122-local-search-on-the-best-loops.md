# 0122: Local search on the best loops

Date: 2026-11-19. Migrated from docs/decisions.md (D86).

## Decision

Q26 step 3: local search. Before distinct loops are picked, the 6 best candidates each get up to 2 rounds of moving one via at a time a quarter of its seed radius in four directions (onto the cheapest node within half that step, as in ADR 0119), keeping a move when the loop ranks better; candidates run in parallel. Measured gain is small (15 km, Off/Normal/Above all, means within ~1 point or 0.2 km of ADR 0121) at ≤ 0.06 s extra (max 0.36 s, Zürich). What still limits the sliders is not via placement: in Zürich at Away from towns Above all the loops that avoid towns best have 22–182 m of climb against a 450 m goal, so the climb match ranks and scores them last; some loops miss the distance (19.5 and 26 km for 15) and fill the list; and the built-up detail sums the 50 m "near" band, which the slider moves far less than the inside-settlement class (best loop 2.9 → 1.0 → 0.0 km inside).

## Why

Owner: "go for step 3".
