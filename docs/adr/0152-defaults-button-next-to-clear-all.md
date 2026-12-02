# 0152: Defaults button next to Clear all

Date: 2026-11-24. Migrated from docs/decisions.md (D116).
Refined by ADR 0008.

## Decision

The settings header has "Defaults" next to "Clear all": Defaults puts every setting back to a first visit's values (× values, hills, technical, T3, climb "Hilly" at strictness 0.8, loop-shape penalties) and keeps the map areas (builder's call: areas are map content, not settings); Clear all stays as ADR 0144. The "n changed" badges and header count from ADR 0151 go.

## Why

Owner, 2026-11-24: "there should be a reset-to-default and clear button. Also remove the 'X changed' badge".
