# 0088: Climb as a goal with climb pressure

Date: 2026-11-19. Migrated from docs/decisions.md (D52).
Amended by ADR 0099.

## Decision

Climb is a goal, not a ranking afterthought: `climb: { target_m, strictness }`, where a null target means "as much as possible". The generator tunes a per-route climb pressure (steep edge parts up to 5× cheaper, both directions) by bisection in `[0, strictness]`, the same way it rescales the radius. It also tries 3-via seeds next to the triangle, and ranks with climb weight `0.25 + 4·strictness`. Each route returns its `climb_pressure` so edits re-route under the same costs. The Bichelsee run (owner GPX, 15 km / ~900 m) is reproduced: 15.2 km / 818 m at strictness 0.5 (was ≤ 649 m). The UI is a metre ruler with Gentle/Hilly/Mountain as quick picks, a Max end, and a strictness slider. Supersedes the climb half of ADR 0056 ("small term, never a filter" still holds: it's never a filter).

## Why

Owner: "Both modes"; owner's run cost 1.69/m under the old model, cheaper than every generated loop, so the search was the bottleneck.
