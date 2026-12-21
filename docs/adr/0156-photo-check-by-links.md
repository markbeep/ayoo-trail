# 0156: Photo check by links, no third-party photos

Date: 2026-12-20. Source: owner, 2026-12-20: "its probably not possible to show
images from other services"; "add links that lead to the google streetview or
komoot planner at a location"; "skip third party photos"; "ignore further
classification".

## Decision

ayoo shows no photos from third-party services (Panoramax, KartaView, Wikimedia
Commons) and does not classify surface from photos. For the visual check it
links out: Google Street View and the Komoot planner, opened at a location from
the map's right-click menu (owner: "A is good"). The map does not show where
photos exist: neither service gives that out.

## Why

Measured on 2026-12-20, Panoramax and KartaView have a photo on 3–5 % of trail
length; Mapillary is out (ADR 0154); the services with trail photos forbid
automated access (`docs/research/trail-surface-sources.md`).
