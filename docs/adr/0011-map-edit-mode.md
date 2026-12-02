# 0011: Vias are edited only in map edit mode

Date: 2026-11-29. Source: owner. Refines ADR 0090 and 0137.

## Decision

- An "Edit route" button in the route card (where the edit hint is now) turns on edit mode
  for the selected loop. The same rule applies on desktop and touch screens.
- Outside edit mode, via handles are hidden and the route can't be changed from the map.
- In edit mode, tapping or clicking the selected line adds a via there, dragging a via
  moves it, and tapping a via removes it. One finger on the empty map still pans, and
  touch handles get a larger hit area. On desktop, dragging the line to pull out a via
  still works too.
- On phones the sheet drops to peek while editing. A "Done" button ends edit mode; the
  builder places it on the map, so it stays reachable with the sheet down.
- Only vias are gated. Avoid/prefer areas and travel origins stay draggable as before
  (owner).
- Edit mode ends when the loops are cleared ("Change") or no loop is selected.

## Why

Editing on a phone wasn't possible, and making it always-on would turn panning into
accidental edits.
