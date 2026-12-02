# 0080: Score as geometric mean of terms

Date: 2026-11-19. Migrated from docs/decisions.md (D44).
Amended by ADR 0099.
Superseded by ADR 0111.

## Decision

The total score is the geometric mean over the six cost terms: `100 · min(0.63 / mean_factor_default, 1)^(1/6)`. ADR 0068's ratio compounds six terms, so six good bars (~0.85 each) showed as ~40. This is a monotone rescale of ADR 0068, so rankings match the router, the score stays stable when sliders move, and it still doesn't saturate. Loop A near Wattwil: 28 → ~81.

## Why

Owner chose the geometric mean over a plain average of the bars.
