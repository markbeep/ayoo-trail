# Product

<!-- impeccable:product-schema 1 -->

## Platform

web

## Stack

Settled in `docs/design.md` §5–6 before init: Rust (axum) server that also
serves the static client; TypeScript + SolidJS + MapLibre GL client built with
Vite. No SSR, no PWA/offline (ADR 0059).

## Users

Trail runners in Europe who plan loop runs ahead of time, starting with Switzerland,
Germany and Hungary. The first user is
the owner, who today plans in a six-tool loop (relief map, SBB, TrailRouter,
gpx.studio, swisstopo, condition sites) and wants it collapsed into one screen.
The interface is designed for the public from the start: a trail runner who has
never seen the app must be able to use it without explanation.

Usage is split equally between planning on a laptop and checking or tweaking a
route on a phone before a run.

## Product Purpose

Generate scenic trail-running loops from a start point, a target distance and a
few preferences, quickly enough to replace manual planning. Success: open the
site, set start, distance and hilliness, get several genuinely different loops
that already respect trail existence, surface, technicality and steepness, drag
a point to adjust, export the GPX.

## Positioning

Routes are generated against verification data a runner otherwise checks by
hand: official Swiss hiking-network membership, swisstopo maps and imagery,
slope direction (steep up preferred over steep down). Each route states its
official-trail share honestly instead of hiding weak data.

## Operating Context

- Map-centric: swisstopo topographic map (default) and SWISSIMAGE satellite,
  fetched directly from `wmts.geo.admin.ch`. Satellite exists to confirm that a
  trail is real.
- Default base map is an own-styled OSM vector map (Europe-wide, colors follow
  the UI); swisstopo Topo and Satellite are alternates (ADR 0076).
- Everything else is a toggleable overlay on any base map: relief, marked
  trails, forest now; 360° view and webcams next (ADR 0136–0138; SchweizMobil
  routes were dropped, ADR 0028); popular trails, path steepness and sun/shade later (ADR 0077, 0078).
  Snow is dropped (ADR 0135).
- Output goes to GPX, then to a sports watch (e.g. Coros).

## Capabilities and Constraints

- v1 was Switzerland only; coverage now grows country by country toward Europe-wide
  (`docs/adding-a-country.md`). Loops and A→B routes; no accounts, billing or database.
- Quick path is minimal (start, distance, hilliness, one button); power controls
  (weight sliders, max SAC grade, exclusion markers) exist but stay collapsed.
- Current stage: real loops from `/api/generate` on the demo region
  (Wattwil–Ziegelbrücke, ADR 0070); drag editing and GPX come next. Manual
  click-to-draw is not in scope (ADR 0049).
- Attribution required: ©swisstopo on the map, © OpenStreetMap contributors.
- Undecided: tiering/paywalls for layers (later).

## Brand Commitments

Product name is "ayoo", always written lowercase (ADR 0101). The code and binaries use the stable internal name `trail-calc`. No logo, voice or visual assets
exist yet.

## Evidence on Hand

No screenshots, testimonials, users or benchmarks exist. Weak route data
(unofficial trails, missing tags) must be labeled as such.

## Product Principles

1. The map is the work surface; controls serve it and never crowd it.
2. Trust over flattery: show where data is weak (unofficial trails, missing tags).
3. Quick by default, deep on request; never open into a wall of sliders.
4. Layers are additive; new ones must not reshape the core screen.

## Accessibility & Inclusion

Used outdoors on phones before runs as well as at a desk: legible in bright
light, touch targets sized for a phone. No formal standard set beyond that.
