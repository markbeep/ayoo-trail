# 0075: Triangle-seed loop generation

Date: 2026-11-19. Migrated from docs/decisions.md (D39).

## Decision

Loop generation = triangle seeds at 12 headings (via points at θ±30°, radius r₀ = D/(3·1.3)), pulled to an anchor within r/3, legs routed with a shared repetition penalty, radius rescaled by D*/D up to 3 times, ranked by distance error, climb term and score, deduplicated at 0.5 shared-edge overlap. Replaces plan task 9's anchor ranking and task 10's anchor-insertion repair and offset refinement. The `/api/generate` LRU cache is deferred: measured 17–50 ms per request (6 loops, 10–21 km, Wattwil, release build), all within ±10 %.

## Why

Owner accepted the proposal: peaks are often off-trail, radius scaling converges predictably.
