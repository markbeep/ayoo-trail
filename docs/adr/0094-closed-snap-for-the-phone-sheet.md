# 0094: Closed snap for the phone sheet

Date: 2026-11-19. Migrated from docs/decisions.md (D58).

## Decision

The phone sheet gets a fourth snap, **closed**: only the pull tab, above `env(safe-area-inset-bottom)`. The app fills `100dvh` so the sheet sits above Safari's bottom toolbar as it collapses and expands. Tap opens closed → peek; flicks move one snap; Up/Down arrows on the tab step through the snaps. Refines ADR 0064.

## Why

Owner: "dragged all the way down, to only see the pull tab… respects… Safari on iOS".
