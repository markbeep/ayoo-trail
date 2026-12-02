# 0139: SchweizMobil hiking routes overlay

Date: 2026-11-22. Migrated from docs/decisions.md (D103).

## Decision

SchweizMobil routes: hiking only (`ch.astra.wanderland` WMTS). A click lists the route(s) under it, each linking to schweizmobil.ch. Route logos sit on the segments, as on SchweizMobil's own map: their `logos_wander_segment.geojson` (data.schweizmobil.ch/route_logos, CORS open, LV03 points with an SVG logo and the map resolutions each shows at), loaded once when the overlay is first switched on; each logo shows from the zoom its coarsest resolution allows.

## Why

Owner chose hiking only; logos on the segments: owner, 2026-11-22 ("add the route logo on the segments so you can see the type of route without having to click on it").
