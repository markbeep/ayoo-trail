# 0146: Must-pass areas as vias

Date: 2026-11-22. Migrated from docs/decisions.md (D110).

## Decision

Must-pass areas: up to 10; ordered by route cost (exact over the leg-cost matrix) instead of bearing; when the loop through the must-pass areas alone fits the distance it is the route, free vias are added only to fill a longer distance; a summit out-and-back to a must-pass point is neither trimmed nor charged the repeat penalty. The too-far error offers "Use X km". Test case: a loop from Alt St. Johann over the 7 Churfirsten. Limit 10 and the button are the builder's calls.

## Why

Owner: loop "that starts at Alt St.Johann"; "when there are must-pass markers, just use them as vias if possible".
