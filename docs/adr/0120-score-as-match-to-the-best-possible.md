# 0120: Score as match to the best possible

Date: 2026-11-19. Migrated from docs/decisions.md (D84).

## Decision

The headline score is how close the loop gets to the best the user's weights allow: `100 · preference^(1/6)`, or `100 · (preference · climb match)^(1/7)` with a climb target, where `preference` is the ADR 0119 ranking measure. Loops sort by it (ADR 0115), so Loop A is the best match. The bars stay the route's own values at unit weight (ADR 0109), so "Why it scores N" is no longer their exact average. Supersedes the ADR 0111 formula.

## Why

Owner chose "Score = match": the ADR 0111 score was too flat to order loops (7 % vs 44 % forest moved the forest bar 91 → 94).
