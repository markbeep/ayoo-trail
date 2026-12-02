# 0112: Change resets the results

Date: 2026-11-19. Migrated from docs/decisions.md (D76).

## Decision

"Change" and the query chips reset the results: the loops, edits and any pending or in-flight refresh are dropped, and the planner returns to its empty state until "Find loops" is pressed again. Live refresh (ADR 0091) still applies while loops are shown.

## Why

Owner: "clicking 'change' should basically reset the results… I shouldn't be able to… edit something and then in the bg it tries to recompute my routes without even having pressed 'Find loops'".
