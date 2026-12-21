# 0157: Street View link stays the same on phones

Date: 2026-12-20. Source: owner, 2026-12-20, on Q37: "(a) is probably the best
for now, on mobile".

## Decision

The map menu's "Street View here" entry opens the same link on phones as on
desktop (ADR 0156). In a phone's browser Google Maps shows the pin without its
imagery layer; the entry is neither hidden there nor switched to the
`map_action=pano` link. It is the choice for now, not a final one.

## Why

Google's mobile site answers "This link is not supported in the mobile version
of Google Maps" and drops the layer (headless Chromium as Pixel 7 and iPhone
14, 2026-12-20, `docs/research/trail-surface-sources.md`). The pin is still at
the right place. The `map_action=pano` link opens a black panorama where Google
has no photo, which the owner rejected on desktop. The Google Maps app, where
the link opens on most phones, was not tested.
