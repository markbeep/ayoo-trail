# 0109: Score bars measure the route

Date: 2026-11-19. Migrated from docs/decisions.md (D73).

## Decision

Score bar values measure the route, not the weight: each term is scored with its exponent at 1 and no climb pressure (`Weights::unit`, keeping the uphill/downhill choice), so a bar only rises when the loop itself changes. The ink fill sits on the full-width lane and may run past the ADR 0107 weight track. Gradient values rise noticeably, since climb pressure no longer lowers its best factor. The headline score and the hover colors (ADR 0097) are unchanged. Refines ADR 0107.

## Why

Owner: at Above all the fill was shorter than at Normal; expected a comparable value that rises a bit with a stronger preference. Chose "keep track length" over thickness or no weight cue.
