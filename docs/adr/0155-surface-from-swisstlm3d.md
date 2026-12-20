# 0155: Surface from swissTLM3D in Switzerland

Date: 2026-12-20. Source: owner, 2026-12-20: "get extra surface data from
swisstopo to see how that behaves".

## Decision

In Switzerland the importer also takes surface from swissTLM3D: the hard/natural
attribute `BELAGSART` of `TLM_STRASSE`. It fills unknown surfaces and overwrites
OSM values that contradict it (owner, same day: "use swisstopo to fill in unknows
or overwrite wrong OSM data"). Hard becomes Paved, natural becomes a new value
Unpaved; an OSM value of the same kind is kept. It is a trial: the owner wants to
see how it behaves. Pathless stretches, stairs and rock/scree land cover are not
part of it (Q34).

## Why

OSM surface tags are too sparse on paths (ADR 0067 leaves them unknown). The
attribute comes from `TLM_STRASSE.dbf`, the attribute file of the shapefile the
importer already matches for `IN_TLM`, because it has `BELAGSART` for every
swisstopo way (2,096,632); the Wanderwege GeoPackage covers only the hiking
network (409,276), and a road beside a hiking path would be matched to the path
(`docs/research/trail-surface-sources.md`).
