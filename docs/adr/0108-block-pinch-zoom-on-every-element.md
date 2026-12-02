# 0108: Block pinch-zoom on every element

Date: 2026-11-19. Migrated from docs/decisions.md (D72).

## Decision

Page pinch-zoom is blocked with `touch-action: pan-x pan-y` on every element, not only `html`, because a scroll container (the sheet's scroll area, the route tiles) restarts the touch-action chain and iOS still zoomed inside it. Fixes ADR 0102.

## Why

Owner: the sheet still slid up when pinching on it on iOS.
