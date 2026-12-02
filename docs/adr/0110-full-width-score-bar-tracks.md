# 0110: Full-width score bar tracks

Date: 2026-11-19. Migrated from docs/decisions.md (D74).

## Decision

Score bar tracks are full width again; the weight-length track of ADR 0107 is removed. A bar is the route's own value (ADR 0109) and nothing else; the weight shows only in its Adjust slider. Supersedes ADR 0107's visual.

## Why

Owner: "completely counterintuitive… the bar somehow shifts around and the score jumps around": the track moved with the slider while the live refresh (ADR 0091) swapped the loop.
