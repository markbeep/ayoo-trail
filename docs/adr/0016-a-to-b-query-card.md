# 0016: A→B in the query card

Date: 2026-11-30. Source: owner. Refines ADR 0014.

## Decision

- The switch is a full-width segment row, "Round trip | A → B", at the top of the query
  card above the start, in the same ink segment style as Distance and Climb.
- In A→B mode the start and the stops form a timetable station list: a vertical rail with
  a dot per point. The start is row A at the top, stops between are numbered 1, 2 …, the
  last stop is row B (finish) at the bottom. Each stop row has its search field, a map
  pick, up/down reorder and remove. An "Add stop" row sits below with the count (n of 8).
- Distance chips in A→B mode read "Direct 8.4 │ 10.5 │ 12.5 │ Other". While the direct
  distance loads the first chip reads "Direct …"; on an error or above 80 km the row shows
  the message instead of chips.
- In A→B mode results and actions are "routes": "Find routes", "Route 1", "Find routes
  again". Round trip keeps "loops".

## Why

The owner picked these from mocks; the station list follows the Kursbuch direction
(`.impeccable/surfaces/web-src-app-tsx.md`).
