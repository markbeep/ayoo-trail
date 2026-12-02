# 0115: Loops sorted by score

Date: 2026-11-19. Migrated from docs/decisions.md (D79).

## Decision

Loops are listed best score first: `/api/generate` sorts its loops by score (ADR 0111) and names them `loop-0`, `loop-1`… in that order, so Loop A is always the highest score. A live refresh still keeps the selected slot.

## Why

Owner: "sort the loops in desc order by their score".
