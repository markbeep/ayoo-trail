# 0149: Home-screen install icon

Date: 2026-11-22. Migrated from docs/decisions.md (D113).

## Decision

Home-screen install: an apple-touch-icon (180 px), a web manifest (192/512 px, standalone, ink theme) and the Apple web-app meta tags, so the site saves to the iOS/Android home screen with its own icon and opens without browser chrome. No service worker and no offline mode, so ADR 0059 stands. The icon is the Kursbuch mark: a red trail line from a paper-white start square on ink, drawn as SVG and rasterised with `magick -density 300 icon.svg -resize NxN` (the origin is embedded in each PNG).

## Why

Owner, 2026-11-22: "add an ios icon so the website be saved as a PWA with a fitting icon".
