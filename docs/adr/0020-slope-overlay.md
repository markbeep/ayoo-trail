# 0020: Terrain slope overlay with an adjustable maximum

Date: 2026-11-30. Source: owner. Reverses the steepness half of ADR 0003.

## Decision

- A **Slope** map overlay: clear on flat ground, then green to red, fully red at a maximum
  angle the user sets. Default 35°, range 10–60°, set with a scrub field under the switch,
  like the travel-time budget.
- It adds to relief shading by showing which slopes are actually steep.

## Builder's calls (inferences, to confirm)

- Computed in the browser from the Mapterhorn terrain tiles the map already loads, through
  a MapLibre custom protocol, so it works outside CH and needs no server work.
- Below 15 % of the maximum it stays clear.
