# Product

<!-- impeccable:product-schema 1 -->

## Platform

web

## Stack

Rust (axum) server that also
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

Generate scenic trail-running loops, or A→B routes through ordered stops, from a
start point, a target distance and a few preferences, quickly enough to replace manual planning. Success: open the
site, set start, distance and hilliness, get several genuinely different loops
that already respect trail existence, surface, technicality and steepness, drag
a point to adjust, export the GPX.

## Positioning

Routes are generated against verification data a runner otherwise checks by
hand: official Swiss hiking-network membership, swisstopo maps and imagery,
whether uphills and downhills should be steep or gentle. Each route states its
official-trail share honestly instead of hiding weak data.

## Operating Context

- Map-centric. Default base map is an own-styled OSM vector map (Europe-wide,
  colors follow the UI); swisstopo Topo and SWISSIMAGE Satellite (CH only, fetched
  directly from `wmts.geo.admin.ch`) are alternates (ADR 0076). Satellite exists
  to confirm that a trail is real.
- Everything else is a toggleable overlay on any base map: relief, marked trails,
  forest, 360° view, loud roads, slope, webcams and travel time (ADR 0077, 0136,
  0138, 0002, 0019, 0020).
- Output goes to GPX, then to a sports watch (e.g. Coros).

## Capabilities and Constraints

- Covers Switzerland, Germany and Hungary; countries are added one by one
  (`docs/adding-a-country.md`). Loops and A→B routes; no accounts, billing or database.
- Quick path is minimal (start, distance, hilliness, one button); power controls
  (weight sliders, max SAC grade, exclusion markers) exist but stay collapsed.
- Built: generation, drag editing, avoid/prefer areas, share links, GPX with
  checkpoints. Manual click-to-draw is not in scope (ADR 0049).
- Attribution required: ©swisstopo on the map, © OpenStreetMap contributors.

## Brand Commitments

Product name is "ayoo", always written lowercase (ADR 0101). The code and binaries use the stable internal name `trail-calc`. The home-screen icon is the
Kursbuch mark (ADR 0149); no logo or voice beyond that.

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
