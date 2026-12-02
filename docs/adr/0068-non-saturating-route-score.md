# 0068: Non-saturating route score

Date: 2026-11-18. Migrated from docs/decisions.md (D32).

## Decision

Score = `100 · min(0.63 / mean_factor_default, 1)`, where `mean_factor_default` is route cost per metre under default weights without exclusion or repetition penalties. Non-saturating for real routes and stable when sliders move. Fixes the per-km units bug in design §8.

## Why

Owner chose the non-saturating score.
