# 0101: Product name ayoo, code name trail-calc

Date: 2026-11-19. Migrated from docs/decisions.md (D65).

## Decision

The product is renamed **ayoo**, always lowercase: page title, brand, GPX creator and file names (`ayoo-loop-a-15km.gpx`), docs. Code and tooling use the stable internal name **trail-calc**: crate `trail-calc` (lib `trail_calc`), binaries `trail-calc-server` and `trail-calc-import`, Docker image `trail-calc`, web package `trail-calc-web`, localStorage key `trail-calc:v1` (saved starts reset once). Graph magic `TRGR` stays. Supersedes ADR 0084/0085.

## Why

Owner: "ayoo is something I might still change", trail-calc won't.
