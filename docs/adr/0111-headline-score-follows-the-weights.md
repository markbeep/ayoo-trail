# 0111: Headline score follows the weights

Date: 2026-11-19. Migrated from docs/decisions.md (D75).
Superseded by ADR 0120.

## Decision

The headline score follows the user's weights: `100 · Π(bar^w) ^ (1/Σw)` over the bars (ADR 0109 values), each weighted by its exponent, so Off terms don't count and a term at Above all counts 4×. Elevation counts with weight 1, and all Off gives 100. "Why it scores N" is now literally the weighted mean of the bars shown. `score_with_climb` is removed. Generator ranking still uses the default-weight score (ADR 0080). During a live refresh (ADR 0091) the score and bar rows fade from the moment a setting changes until the new loops arrive. Zürich, 15 km, Away from towns Normal → Above all: towns 65 → 67, score 77 → 73 (it leans on the weakest term the user cares about). Supersedes the ADR 0080/0099 headline score.

## Why

Owner chose "Show it's updating" and "Score uses your weights"; declined optimizing the dev build (debug ~1.6 s vs release ~0.28 s per Zürich request) and per-bar change deltas.
