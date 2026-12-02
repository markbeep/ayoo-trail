# 0104: Generation speed-ups per access limit

Date: 2026-11-19. Migrated from docs/decisions.md (D68).

## Decision

Generation speed-ups on top of ADR 0103. (1) Components are labeled per `max_sac` limit (0–6, lazily, ~0.15 s and 11 MB each, the default 3 at startup), so places cut off by harder trails count as islands too. Wattwil at max_sac 1: 117 → 40 ms. (2) The edge cost uses a per-search factor table instead of ~14 `powf` per edge, with identical values. (3) The climb-pressure bisection stops once its bracket is under 0.05 and the distance fits, instead of creeping toward an unreachable target for all 8 attempts. 15 km / 900 m at strictness 0.8, release: Zürich 742 → ~380 ms, Geneva 368 → ~180 ms, Wattwil 64 → 40 ms, Bichelsee 49 → 24 ms, and the Bichelsee loops are unchanged (best 920 m). A user-drawn blocking exclusion can still cut off a via; that case is left to the full search.

## Why

Owner: "fix using the best solution you can think of".
