# 0155: Surface from swissTLM3D in Switzerland

Date: 2026-12-20. Source: owner, 2026-12-20: "get extra surface data from
swisstopo to see how that behaves".

## Decision

In Switzerland the importer also takes surface from swissTLM3D, starting with the
paved/unpaved attribute `belagsart`. It is a trial: the owner wants to see how it
behaves. How the values map onto the surface values, and whether pathless
stretches, stairs and the rock/scree land cover follow, is open (Q34).

## Why

OSM surface tags are too sparse on paths (ADR 0067 leaves them unknown). The
Wanderwege GeoPackage the importer already reads carries `belagsart` for every
segment (`docs/research/trail-surface-sources.md`).
