# 0028: Drop the SchweizMobil overlay

Date: 2026-12-01. Source: owner ("SchweizMobil hiking trails are already shown when you toggle
on Marked trails. Remove the SchweizMobil hiking overlay").

## Decision

- The "SchweizMobil hiking" overlay (D103) is removed: its raster layer, the route logos and the
  click popup that linked to schweizmobil.ch. "Marked trails" (swisstopo Wanderwege plus
  Waymarked Trails) already draws those routes.
- Stored or shared overlay lists that still name `schweizmobil` are ignored.

## Open

- A click popup with a route's official page for every country (Waymarked Trails API: routes
  by area, then the OSM `url`/`website` tag per route) replaces the old SchweizMobil links only
  once the owner decides on it.
