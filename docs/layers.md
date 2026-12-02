# Layers — data sources, licenses, algorithms

Research note, 2026-11-16. One section per layer. Status column: **v1** is the
first usable version, **later** is the layer milestone.

License conclusions checked on this date:

- **swisstopo OGD**: free use, distribution, enrichment, and **commercial**
  use; source reference mandatory (`©swisstopo`). No per-dataset fee.
- **swissTLM3D Wanderwege**: published under the same OGD terms; GPKG download,
  updated yearly, plus WMS/WMTS.
- **SLF (WSL)**: **CC BY 4.0**, free; attribution with a link; live data via
  `measurement-api.slf.ch`, registration recommended.
- **OpenStreetMap**: ODbL; attribution `© OpenStreetMap contributors`.
- **opentransportdata.swiss**: free GTFS, registration required.
- **Copernicus DEM GLO-30** (Germany, ADR 0022): free, including commercial
  use; attribution "© DLR e.V. 2010–2014 and © Airbus Defence and Space GmbH
  2014–2018 provided under COPERNICUS by the European Union and ESA".

## Terrain, slope, elevation

- **Source**: swisstopo DHM25 (25 m) for the horizon work; optionally
  swissALTI3D (0.5–2 m) for local detail. OGD, free. Outside CH (`de`),
  Copernicus GLO-30 1° tiles from the public `copernicus-dem-30m` S3 bucket
  (ADR 0022); `trail-calc-import --dem-source glo30`, the default for `de`.
- **Derivation**: sample the DEM along full way geometry at import; store
  per-edge length, gain, loss, and slope histogram. Per-direction slope is the
  same histogram traversed backwards, so no second field is needed.
- **Cost**: one pass over the network at import.
- **Status**: v1, first thing the importer does.

## Surface

- **Source**: OSM tags on ways (`highway`, `surface`, `smoothness`, `tracktype`).
- **Derivation**: map to a small enum at import: paved, compacted, gravel,
  dirt, grass, rock, unknown. Unknown is penalized, not assumed good.
- **Status**: v1.

## Technicality

- **Source**: OSM `sac_scale` (T1–T6) and `trail_visibility`; cross-check
  against the Wanderwege category if the dataset carries one.
- **Derivation**: store the numeric sac level (0 = missing) plus a confidence
  flag. Missing tags are a penalty, not a default.
- **Status**: v1.

## Official trails

- **Source**: `swissTLM3D Wanderwege` GPKG
  (`data.geo.admin.ch/ch.swisstopo.swisstlm3d-wanderwege/...gpkg.zip`).
- **Derivation**: match way geometry to official route geometry within a small
  tolerance; store official route id and category. Compute the per-route share
  of distance on official trails for display.
- **Cost**: one spatial join at import; `rstar` or a prepared geometry index.
- **Germany** (ADR 0022): no Wanderwege. Ways in an OSM `route=hiking`
  relation are official (category from `sac_scale`) and count as mapped, read
  from the same PBF in the import pass.
- **Status**: v1.

## Ways on swisstopo's map (ADR 0007)

- **Source**: `TLM_STRASSE.shp` from the swissTLM3D SHP release
  (`data.geo.admin.ch/ch.swisstopo.swisstlm3d/swisstlm3d_2026-02/...shp.zip`), OGD.
  Only that zip entry is fetched by HTTP Range (`trail-calc-zip-entry`): 434 MB of
  the 3.6 GB zip, 1.1 GB unpacked. Every road and path in CH and FL.
- **Derivation**: same match as official trails (≥ 50 % of 10 m samples within
  20 m); sets the edge flag `IN_TLM`. 92.6 % of the CH graph's length matches
  (the rest includes everything abroad).
- **Cost**: part of the 3.4 min CH import (not timed on its own). The raw file is not needed after the import.
- **Modes** (ADR 0009): "swisstopo only" routes on `IN_TLM` ways; "OSM, show gaps"
  (default) routes on all ways and draws the loop blue where `IN_TLM`, red elsewhere
  (outside CH/FL everything is red); "OSM only" routes the same, drawn plain.
- **Status**: built.

## Forest and land cover

- **Source**: swissTLM3D land cover, or OSM `landuse`/`natural` polygons as a
  fallback.
- **Derivation**: TrailRouter's green-index idea — 30 m buffer around each way,
  fraction covered by forest. Store a per-edge fraction; display as a raster
  layer from the same polygons.
- **Cost**: spatial join at import; moderate.
- **Status**: v1 for the cost term, later for the overlay.

## Urban (away from towns)

- **Source**: OSM `place`/`landuse=residential` or swissTLM3D settlement
  polygons; OSM roads for the noise proxy.
- **Derivation**: distance-to-settlement raster at import; per-edge penalty
  from the raster. The user's stance is strong: cities are a last resort.
- **Status**: v1.

## Towns and loud roads overlays (ADR 0019)

- **Source**: the same OSM data as the `urban` and `traffic` terms. Towns are the
  settlement polygons of at least 1 ha (ADR 0113). Roads are tertiary, secondary,
  primary, trunk and motorway ways (and their `_link`s). Trunk and motorway roads
  aren't walkable, so they are kept only as noise lines (`OsmExtras.loud_roads`)
  and never become graph edges.
- **Derivation** (`src/heat.rs`, at import): 100 m LV95 grids over the graph's
  bbox padded by 1 km. Towns: 1 inside a polygon. Roads: the weight stamped along
  each line (tertiary 0.3, secondary 0.6, primary 0.8, trunk and motorway 1.0).
  Then three box-blur passes, radius 2 cells for towns (reach ~600 m) and 1 for
  roads (~300 m), scaled so deep inside a big town, or a motorway's centreline,
  reads 255. Written as `town.bin` and `roads.bin` in the `view.bin` format.
- **Use**: map tiles served as `/api/tiles/{town,roads}/{z}/{x}/{y}`. They don't
  change routing. Town tiles no longer have a client overlay (ADR 0033).
- **Cost**: seconds for the demo region; one rasterization pass over CH.
- **Status**: built. Weights, reach and colours are starting points to tune.

## Slope overlay (ADR 0020)

- **Source**: Mapterhorn terrarium tiles (512 px), the same tiles as relief shading.
- **Derivation** (`web/src/map/slope.ts`, in the browser): a MapLibre `slope://`
  protocol fetches the terrain tile, decodes it, and takes the slope from central
  differences (one-sided at the tile edges). Clear below 15 % of the max, then
  green, yellow at 60 %, red at the max. The max is set under the switch (default
  35°, 10–60°) and stored on this device; changing it re-renders the tiles.
- **Caveat**: tiles stop at z14 and MapLibre stretches them above that. Where
  Mapterhorn has no tile, the overlay is clear.
- **Status**: built. Colours and the 15 % cut-off are starting points to tune.

## Travel time (start reachability)

- **Source**: the Swiss GTFS feed from opentransportdata.swiss (SBB and regional
  operators, some cross-border stops). The permalink downloads without a key.
- **Precompute** (`just transit`, ADR 0002): the feed's busiest Saturday,
  connections leaving 06:00–14:00, platforms collapsed onto their stations,
  frequency trips expanded (at most one departure every 5 min), and footpaths
  between stations ≤ 400 m. Stored in `data/transit.bin`.
- **Query** (`POST /api/travel`): per travel origin, a connection scan for each
  10 min of departures 06:00–10:00. Each scan tracks the latest time you could
  leave home, so a trip off the 10 min grid costs no extra wait. Walking is
  4.5 km/h in a straight line, at most 15 min to the first stop and 20 min from
  the last. The server returns each origin's reached stations with their times;
  the client stamps the walking discs on 200 m web-mercator cells, counts
  origins per cell (shared reach strong, partial reach faint) and answers hover
  times from the same list (ADR 0005).
- **Caveat**: straight-line walking ignores terrain and rivers. Not used for
  routing.
- **Status**: built.

## Viewshed and horizon profiles

- **Source**: swissALTI3D (already imported for elevation), resampled.
- **Key idea**: precompute a **horizon per grid cell**: in each of 32 azimuths,
  march a ray (earth curvature and refraction included, capped at 60 km) and
  keep the distance to the skyline, the point of maximum elevation angle.
- **Derivation**: 100 m LV95 grid over the region. Viewshed score = mean of the
  log-scaled skyline distances, stored as one `u8` per cell in `data/view.bin`
  ("how far you see", ADR 0136). Ridges and peaks stand out, valleys are dark.
- **Use (ADR 0136)**: a map overlay (`/api/tiles/view/{z}/{x}/{y}.png`, red =
  excellent), and a cost term `view` (default weight 0) sampled per edge at
  server start, so no graph re-import. With the weight up, vias also lean to
  high-view nodes.
- **Caveat**: no DEM outside CH, so rays leaving the country read as open.
  This is a shortcut until regions grow.
- **Cost**: the heaviest offline job in the project; estimate hours on a
  multicore laptop at 100 m, minutes at 200 m. Mark as estimate.
- **Status**: in progress (overlay and score).


## Webcams and photos

- **Webcams (ADR 0138)**: Windy Webcams API v3, free tier, key in
  `WINDY_API_KEY`. The server proxies `GET /api/webcams?bbox=` (the key stays
  private) and caches for 5 minutes, because free image URLs expire after about
  10 minutes. On the map: pins at zoom ≥ 10. A pin opens a popup with the preview
  image (not stretched) and a link to the Windy page, with the "Webcams
  provided by windy.com" credit.
- **SchweizMobil routes (ADR 0139)**: geo.admin.ch WMTS `ch.astra.wanderland`
  (hiking only). A click runs geo.admin identify (`chmobil_route_number`,
  `chmobil_title`) and lists the routes, each linking to its schweizmobil.ch page.
- **Hikr**: no API; deferred (Q27).
- **Status**: in progress.

## Elevation-profile matching

- **Source**: none; uses the target GPX and the graph.
- **Derivation**: compare candidate ascent/descent sequences with the target
  using a coarse histogram or dynamic time warping; score similarity as a cost
  term or as a filter.
- **Status**: later.

## Precompute summary

| Job | Output | Frequency | Rough cost |
|---|---|---|---|
| OSM import + attributes | `graph.bin` | monthly | minutes–hours |
| Official trail join | graph attribute | yearly | minutes |
| swisstopo way join (ADR 0007) | graph flag | yearly, with the swissTLM3D release | under the 3.4 min CH import |
| DE hiking relations (ADR 0022) | graph flags + official category | with the OSM import | part of the OSM pass |
| GLO-30 sampling (ADR 0022) | graph elevations, `view.bin` | once, DEM changes | not yet timed for DE |
| Land cover raster | PMTiles + graph attribute | yearly | minutes |
| Travel time | `transit.bin` (22 MB) | yearly, after the December timetable change | ~10 s for CH (1.4 GB `stop_times.txt`) |
| Horizon / view score | `view.bin` (8.7 MB) | once, DEM changes | 80 s for CH, 16 threads |
