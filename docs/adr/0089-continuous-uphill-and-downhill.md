# 0089: Continuous uphill and downhill

Date: 2026-11-19. Migrated from docs/decisions.md (D53).

## Decision

`uphill`/`downhill` are continuous, −1 gentle … 0 any … +1 steep, blending the ADR 0081 band tables linearly. Still one "Hills" term. Refines ADR 0081.

## Why

Owner wants fine-grained control over every setting.
