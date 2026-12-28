# Layers — data sources, licenses, how each is built

One section per layer that ayoo builds or shows. Per-country choices for
Germany and Hungary are in ADR 0022 and ADR 0025; how to add a country is in
`docs/adding-a-country.md`.

Licenses (checked 2026-11-16, GLO-30 2026-12-01):

- **swisstopo OGD**: free use, distribution, enrichment, and **commercial**
  use; source reference mandatory (`©swisstopo`). No per-dataset fee.
- **swissTLM3D Wanderwege**: same OGD terms; GPKG download, updated yearly.
- **OpenStreetMap**: ODbL; attribution `© OpenStreetMap contributors`.
- **opentransportdata.swiss**: free GTFS. **gtfs.de** "Germany Full": CC BY 4.0.
- **Copernicus DEM GLO-30**: free, including commercial use; attribution
  "© DLR e.V. 2010–2014 and © Airbus Defence and Space GmbH 2014–2018 provided
  under COPERNICUS by the European Union and ESA".

Open licensing questions are Q10 in `docs/open-questions.md`.

## Terrain, slope, elevation

- **Source**: swissALTI3D 2 m tiles in CH (DHM25 25 m as a faster option,
  ADR 0069); Copernicus GLO-30 1° tiles elsewhere (ADR 0022).
- **Derivation**: the DEM is sampled every ~10 m along each way at import; each
  edge stores length, gain, loss and a nine-band grade histogram (ADR 0066,
  format in `src/graph.rs`). The reverse direction reads the histogram backwards.

## Surface

- **Source**: OSM `highway`, `surface`, `smoothness`, `tracktype`; in CH also
  `BELAGSART` (hard `Hart` / natural `Natur`) from `TLM_STRASSE.dbf` (ADR 0155).
- **Derivation**: an enum at import (asphalt, paved, compacted, gravel, dirt,
  grass, rock, unknown, unpaved). Roads and tracks without a tag get one inferred
  from the highway type, flagged as inferred; paths stay unknown (ADR 0067).
- **swisstopo** (ADR 0155): an unknown OSM surface becomes Paved or Unpaved; an
  inferred or tagged one is replaced only when swisstopo puts it in the other
  class (hard: asphalt, paved; natural: compacted, gravel, dirt, grass, rock),
  otherwise the finer OSM value stays. An unknown or inferred value changes when
  more than half of the edge's samples agree, a tagged one only at 80 % or more.

## Technicality

- **Source**: OSM `sac_scale` (T1–T6) and `trail_visibility`.
- **Derivation**: the numeric SAC level per edge (0 = missing). A missing grade
  is penalized on `path`/`bridleway` only (ADR 0067). The hardest grade allowed
  is a hard limit, default T3 (ADR 0117).

## Official trails

- **Source (CH)**: `swissTLM3D Wanderwege` GPKG.
- **Derivation**: way geometry matched to the official network within a small
  tolerance; each edge stores the official category (yellow/red/blue). Routes
  show their share on official trails.
- **Elsewhere** (ADR 0022): ways in an OSM `route=hiking` relation count as
  official (category from `sac_scale`), read in the same OSM pass.

## Mapped ways (ADR 0007, 0022)

- **Source**: `TLM_STRASSE.shp` from the swissTLM3D SHP release, OGD. Only that
  zip entry is fetched by HTTP Range (`trail-calc-zip-entry`): 434 MB of the
  3.6 GB zip. Every road and path in CH and FL. Its `TLM_STRASSE.dbf` (83 MB
  more, 2.1 GB unpacked) gives the surface; without it surfaces stay OSM-only.
- **Derivation**: same match as official trails (≥ 50 % of 10 m samples within
  20 m); sets the edge flag `IN_TLM`. 92.6 % of the CH graph's length matches.
- **Outside CH** (ADR 0022): a way in an OSM hiking relation, or any road or
  track, gets `IN_TLM`; only plain paths and footways outside relations don't.
- **Modes** (ADR 0009, 0018): "Mapped ways" routes on `IN_TLM` ways only; "All OSM"
  (default) routes on all ways. Independently, "Color by: Mapped ways" (the default
  coloring) draws the route blue where `IN_TLM`, red elsewhere.

## Forest

- **Source**: OSM `landuse=forest` and `natural=wood` polygons (ADR 0073).
- **Derivation**: each edge stores the share of its sample points (every ~25 m)
  inside forest (`src/import/landcover.rs`).
- **Overlay**: drawn by the client from the OpenMapTiles `landcover` layer of the
  base map (ADR 0078), not from our data.

## Away from towns

- **Source**: OSM settlement polygons (`landuse` residential, commercial,
  industrial, retail) of at least 1 ha; place nodes don't count (ADR 0113).
- **Derivation**: each edge is inside a settlement, within 50 m of one, or clear.

## Quiet roads

- **Source**: OSM highway class, stored per edge.
- **Derivation**: a factor per class, trails and minor ways 1.0 up to primary
  2.0 (ADR 0129); it multiplies with Surface.

## Loud roads overlay (ADR 0019)

- **Source**: OSM tertiary, secondary, primary, trunk and motorway ways (and their
  `_link`s). Trunk and motorway aren't walkable, so they are kept only as noise
  lines and never become graph edges.
- **Derivation** (`src/heat.rs`, at import): 100 m grids per country. The weight
  is stamped along each line (tertiary 0.3, secondary 0.6, primary 0.8, trunk and
  motorway 1.0), then box-blurred (~300 m reach), scaled so a motorway's
  centreline reads 255. Written as `roads.bin`, served as `/api/tiles/roads/…`.
  Display only, no effect on routing. The import also writes `town.bin` the same
  way; the client no longer shows it (ADR 0033).

## Slope overlay (ADR 0020)

- **Source**: Mapterhorn terrarium tiles (512 px), the same tiles as relief shading.
- **Derivation** (`web/src/map/slope.ts`, in the browser): a MapLibre `slope://`
  protocol fetches the terrain tile, decodes it, and takes the slope from central
  differences. Clear below 15 % of the max, then green, yellow at 60 %, red at the
  max. The max is set under the switch (default 35°, 10–60°), stored per device.
- **Caveat**: tiles stop at z14 and MapLibre stretches them above that. Where
  Mapterhorn has no tile, the overlay is clear.

## Sun shade overlay (ADR 0159)

- **Source**: the same Mapterhorn terrarium tiles as Slope, fetched and decoded by
  `web/src/map/terrain.ts` (with the same coarser-tile fallback). No server data.
- **Derivation** (`web/src/map/shade.ts`, in a Web Worker, `shade.worker.ts`): a
  `shade://{z}/{x}/{y}?date=…` protocol, drawn at zoom 8–10 and stretched above.
  Per tile, the tile and its 8 neighbours form one 3 × 512 = 1536 px grid. The
  sun's position at the tile centre is taken every 10 min of the UTC day while it
  is above the horizon; for each step one sweep along the light lines marks the
  lit pixels, and the first and last lit step is kept per pixel. Clock times are
  `Europe/Zurich`. The worker computes one tile at a time and keeps 36 decoded
  terrain tiles and 16 results, so on a typical screen a date change does not
  refetch the terrain (a 2560×1440 view at zoom 10 needs about 48 terrain tiles,
  more than the cache holds). A new date drops the tiles still queued for the old
  one. Display only, no effect on routing.
- **Colours**: clear when the spot's last lit step is one of the tile's last two;
  grey when it gets no direct sun; otherwise a ramp from dark blue (sun lost
  early) to light orange (late). The ramp's ends are the first and last step of
  the day at 47°N 8.5°E, the same for every tile, and times outside them take
  the end colour. The scale under the switch prints that last step, the midpoint
  and that first step.
- **Controls**: a date field under the switch, default today in Zurich, not
  stored, years 1900–2100. With the overlay on at zoom 8 or more, a map click
  shows "Sun HH:MM–HH:MM" (first and last lit step) or "No direct sun", read from
  the tile drawn at that zoom (the map zoom rounded, 8–10).
- **Cost** (as measured during the build, AMD Ryzen 5 5600G): the sweep alone
  takes about 1.1 s in Node 26.13.1 for a 1536² grid on 21 June (94 steps,
  512² out). In headless Chromium on 28 December, a zoom-10 tile takes
  0.7–0.95 s (sweep 575–650 ms); a 1400×900 view fills in about 7–8 s after a
  pan, first tiles after about 1 s; the first tile after load takes 2.5–5 s
  (worker start, 9 terrain tiles). With Satellite and Relief at 2560×1440 the
  last satellite tile after a pan comes 1.5–2.0 s later with Sun shade on
  (0.05 s off): while the map moves, waiting shade tiles count against
  MapLibre's cap of 8 requests per frame. The popup takes 14–50 ms when the tile
  is computed, 0.2–0.3 s otherwise once terrain is loaded, 2.3–2.9 s right after
  the overlay is switched on.
- **Caveats**:
  - Terrain further than one tile width away is not seen (about 27 km at zoom
    10). A 2.5 km range 27 km off matters only with the sun below about 5°, the
    last 40 min of a winter day.
  - Where Mapterhorn has no tile, or the worker fails, the overlay is clear,
    the same as sun until sunset. A missing neighbour tile (404) counts as 0 m,
    so near the edge of coverage terrain beyond it casts no shade. Any other
    terrain error (5xx, 429, network) leaves the whole tile clear and is not
    cached by the worker, but MapLibre keeps that clear tile until it drops it
    from its own cache or the date changes.
  - Earth curvature and refraction are ignored (about 50 m at 27 km).
  - 52 m pixels at zoom 10: a narrow gorge or a single rock face is not resolved.
  - A spot where the sun hides and comes back shows only its last sun.
  - At zoom 8 one sun position serves a tile about 107 km wide, a time error of
    up to 3 min.
  - Trees, buildings and clouds cast no shade here.
  - The sweep interpolates between light lines: on smooth test hills up to about
    0.4 % of pixels were shaded that an exact ray-march leaves lit.
  - Only ground lit in the last two steps is clear, so hilly lowland shows a
    light wash: on a Napf-foothills test tile on 28 December, about 62 % of the
    pixels lost the sun 20–60 min before the tile's last step. In June most
    mountain ground shows the wash too.
  - The popup's "Sun HH:MM–HH:MM" is the first and the last lit step: the
    window can contain shaded gaps.
  - On Satellite over dark forest the darkest ramp colour and the grey "no sun"
    are hard to tell apart.
  - The popup reads the tile MapLibre draws at that zoom; while that tile is
    still loading, the map can show a coarser or finer one for a moment. Its
    times are 10 min steps, not exact minutes.
  - The scale's times are for 47°N 8.5°E; far east or west of it, sunset falls
    earlier or later than the scale's last time.

## 360° view (ADR 0136)

- **Source**: the country's DEM (swissALTI3D or GLO-30), resampled to 100 m.
- **Derivation** (`src/view.rs`): per 100 m cell, rays in 32 azimuths (earth
  curvature and refraction included, from 300 m out to 60 km) find the distance
  to the skyline; the score is the mean of their log-scaled distances, one `u8`
  per cell in `view.bin`. The import builds it and bakes the scores into the
  cells: each edge holds the mean over its vertices (ADR 0026, 0027).
- **Use**: an overlay (`/api/tiles/view/…`) and the cost term `view`, default
  weight 0. With the weight up, vias also lean to high-view nodes.
- **Cost**: 80 s for CH on 16 threads, about 4 min for DE.

## Travel time (ADR 0002)

- **Source**: GTFS: opentransportdata.swiss for CH, gtfs.de for DE; none yet for
  HU (Q32).
- **Precompute** (`just transit`): the feed's busiest Saturday, connections
  leaving 06:00–14:00, platforms collapsed onto their stations, frequency trips
  expanded (at most one departure every 5 min), and footpaths between stations
  ≤ 400 m. Stored in `data/<country>/transit.bin`.
- **Query** (`POST /api/travel`): per travel origin, a connection scan for each
  10 min of departures 06:00–10:00, tracking the latest time you could leave
  home. Walking is 4.5 km/h in a straight line, at most 15 min to the first stop
  and 20 min from the last. The client stamps the walking discs on 200 m cells,
  counts origins per cell (shared reach strong, partial reach faint) and answers
  hover times from the same list (ADR 0005).
- **Caveat**: straight-line walking ignores terrain and rivers. Not used for
  routing.

## Webcams (ADR 0138)

- **Source**: Windy Webcams API v3, free tier, key in `WINDY_API_KEY`.
- **Use**: the server proxies `GET /api/webcams?bbox=` (the key stays private)
  and caches 5 minutes, because free image URLs expire after about 10 minutes.
  Pins from zoom 10; a pin opens the preview image and a link to the Windy page,
  with the "Webcams provided by windy.com" credit.

## Marked routes popup (ADR 0029)

- **Source**: the Waymarked Trails API.
- **Use**: with "Marked trails" on, a map click lists the marked routes there,
  each linking to its official page when OSM has one, else to Waymarked Trails.

## Build summary

| Job | Output | When | Cost |
|---|---|---|---|
| Country import (OSM, DEM, official trails, land cover, view) | `data/cells/`, `data/<cc>/{meta.json,view.bin,roads.bin,town.bin}` | each OSM or DEM update | CH ~9 min, DE ~16 min, HU ~1 min |
| swisstopo way join (ADR 0007) | edge flag `IN_TLM` | with the swissTLM3D release | part of the CH import |
| Travel time | `data/<cc>/transit.bin` | after each December timetable change | seconds |
