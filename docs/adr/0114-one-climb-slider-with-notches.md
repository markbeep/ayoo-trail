# 0114: One climb slider with notches

Date: 2026-11-19. Migrated from docs/decisions.md (D78).

## Decision

Climb is one slider, no preset buttons: Gentle, Hilly and Mountain are labelled notches that follow the distance, Max is the end, and a thumb dropped within 3 % of a notch snaps to that preset. Same control in the query card and the Elevation Adjust panel. With Max the Elevation row stays (no fill, no number, not scored) so its controls don't vanish. Replaces the ADR 0092 quick-pick buttons.

## Why

Owner: "the elevation should be a bar that has notches with 'Gentle, Hilly, Mountain, Max', instead of having any buttons"; the panel disappeared on Max.
