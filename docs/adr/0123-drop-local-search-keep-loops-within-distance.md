# 0123: Drop local search, keep loops within distance

Date: 2026-11-19. Migrated from docs/decisions.md (D87).

## Decision

Local search (ADR 0122) is removed: no measurable gain. Only loops within ±10 % of the distance are returned; when none fits, the single closest one, flagged as today ("Closest match to your distance"), so the list can be shorter than six. When climb and preferences conflict, the climb strictness decides as before (no change). The Away from towns detail is split: "X km in towns, Y km next to them" (inside a settlement, and the 50 m band). Zürich, 15 km, Away from towns Above all: 4 loops of 14.0–16.4 km (was 6 with 19.5 and 26 km), Loop A 0.1 km in towns, 6.7 km next to them.

## Why

Owner chose "Remove it", "Drop them", "Strictness decides", "Split the detail".
