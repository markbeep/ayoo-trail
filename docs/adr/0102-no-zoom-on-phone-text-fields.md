# 0102: No zoom on phone text fields

Date: 2026-11-19. Migrated from docs/decisions.md (D66).
Fixed by ADR 0108.

## Decision

Phones: text fields render at 16px on touch screens so iOS doesn't zoom into them, and page pinch/double-tap zoom is off (`touch-action: pan-x pan-y` on the page; the map still pinch-zooms). Zooming the page left iOS's layout offset behind and slid the sheet up over a growing blank area. Trade-off: no browser zoom on the page itself; iOS system Zoom still works.

## Why

Owner reported both bugs.
