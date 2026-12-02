# 0087: Weights as exponents

Date: 2026-11-19. Migrated from docs/decisions.md (D51).
Refined by ADR 0142.

## Decision

Weights are exponents: each term is `f^w` with `w ∈ [0, 4]` instead of `1 + (f − 1)·w` in 0–3. 0 switches a term off, 1 equals the old tables (so ADR 0068/0080 scores and default routes are unchanged), 4 lets one term dominate (official 0.7⁴ ≈ 0.24, asphalt 2⁴ = 16). No weight floor is needed, since `f^w` is always positive. The UI slider position `t ∈ [0, 1]` maps to `w = 4t²` so the default sits mid-track.

## Why

Owner: "Ignore → dominant"; the power form is the technical default (positive, multiplicative like the cost).
