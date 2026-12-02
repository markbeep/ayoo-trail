# 0127: Share links

Date: 2026-11-20. Migrated from docs/decisions.md (D91).
Superseded by ADR 0131.

## Decision

Share links: a URL hash holds the query (start, distance, climb, strictness, weights, hardest grade, avoid areas), the selected loop and its dragged via points. Opening it regenerates (deterministic for one graph) and reapplies the edit. A rebuilt graph may give a different loop.

## Why

Owner, 2026-11-20 (Q11 "URL share").
