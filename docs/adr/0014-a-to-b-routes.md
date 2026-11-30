# 0014: A→B routes with ordered stops

Date: 2026-11-30. Source: owner.

## Decision

- Besides round trips (loops), the app makes **A→B routes**. A switch in the query card
  picks the mode; its design goes through impeccable.
- In A→B mode the user sets the start and an ordered list of **stops**; the last stop is
  the finish. The route visits them in list order. Stops between the start and the finish
  are the route's fixed vias; the user can add, reorder and remove them.
- The **direct distance** is the length of the route `/api/route` returns through the
  start and the stops under the current settings. It is the minimum distance.
- The distance presets in A→B mode are Direct (the minimum), ×1.25 and ×1.5. The custom
  input accepts nothing below the minimum.
- A distance above the direct distance makes the generator add detours.

## Why

The owner also runs point-to-point (e.g. to a train station) and wants the same
preference-driven routing for it.
