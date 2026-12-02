# 0137: Edits make a copy

Date: 2026-11-22. Migrated from docs/decisions.md (D101).
Refined by ADR 0011.
Refined by ADR 0030.

## Decision

Edits make a copy. Dragging Loop A leaves A as generated and adds **A\*** next to it. A setting change re-picks the vias of generated loops; a copy keeps its waypoints and is only re-routed between them. Copies have Delete instead of Reset, and Undo stays within the copy. Refines ADR 0090/0091 (edited loops used to be edited in place and reset).

## Why

Owner, 2026-11-22: "re-pick vias … for all settings", then "When you edit a route, it creates a copy … which wont have its vias recomputed … instead of resetting it, it just has a delete button".
