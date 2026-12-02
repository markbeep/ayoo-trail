# 0081: Uphill and downhill slope preference

Date: 2026-11-19. Migrated from docs/decisions.md (D45).
Refined by ADR 0089.

## Decision

Slope preference is per direction: `uphill` and `downhill`, each `gentle`, `any` or `steep`, selecting that half of the 9-band slope table. The slope weight still sets how strongly it counts. Defaults: any up, gentle down. It stays one cost term (one "Hills" bar whose Adjust panel has both rows), so ADR 0080's six-term score holds. Band values are starting points to tune (Q17).

## Why

Owner: "some people prefer steep uphills & steep downhills, some slow uphills and downhills".
