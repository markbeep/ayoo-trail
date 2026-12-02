# 0091: Settings regenerate live

Date: 2026-11-19. Migrated from docs/decisions.md (D55).
Refined by ADR 0137.

## Decision

Settings regenerate live: a slider or climb preset change re-runs `/api/generate` 250 ms after release while routes are shown, keeps the selected loop slot, and doesn't move the sheet. "Find loops again" stays for a changed start. Generation measured ~150 ms (Bichelsee, 15 km, release).

## Why

Owner chose "Regenerate live".
