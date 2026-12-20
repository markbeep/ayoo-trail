# swisstopo surface and photo links — design

Date: 2026-12-20. Decisions: ADR 0154–0156. Research:
`docs/research/trail-surface-sources.md`.

## Intent

The owner checks by hand what a trail is made of, because OSM surface tags are
sparse on paths. Two changes shorten that:

1. In Switzerland the graph takes paved/unpaved from swisstopo, so fewer ways are
   "Unknown" and wrong OSM values get corrected. The owner wants to see how it
   behaves before going further.
2. From any point on the map, one click opens Google Street View or the Komoot
   planner there, for the photo check.

## Goals, non-goals

- Goal: every Swiss edge matched to a swisstopo way carries swisstopo's
  hard/natural reading where OSM has nothing or contradicts it.
- Goal: the links work anywhere on the map, on or off a route.
- Not now: pathless stretches, stairs, rock/scree land cover, Germany, Hungary,
  third-party photos, photo classification, the owner's own photos.
- Must not happen: a correct OSM surface replaced because another swisstopo way
  runs beside it.

## Approaches

**Surface source.**

- *Wanderwege GeoPackage* (already read): no new download, but only the hiking
  network (409,276 of 2,096,632 swisstopo ways). A road beside a hiking path would
  be matched to the path and overwritten with its surface.
- *`TLM_STRASSE.dbf`* (chosen, my call): the attribute file of the shapefile the
  importer already matches for `IN_TLM`. Every swisstopo way has `BELAGSART`, so
  each edge is compared with its own nearest way. Costs an 83 MB download that
  unpacks to 2.1 GB (fixed-width records). Measured 2026-12-20 on the 2026-02
  release: 2,096,632 records, one per shapefile record; `BELAGSART` is `Hart`
  on 1,433,191, `Natur` on 640,283 and `k_W` on 23,158, no other value.

**Value for "natural".** swisstopo only says `Hart` or `Natur`.

- *Guess gravel or dirt*: no new value, but presents a guess as data.
- *New value `Unpaved`* (chosen, shown to the owner): honest; one more entry in
  the surface list, legend and cost table.

**Links.** Right-click menu entries (chosen by the owner) against pins along the
route, which would look like photo locations and are not.

## Design

### Surface

- `Surface::Unpaved = 8`. Cost factor 1.0, the same as gravel (my call: natural
  ground of unknown kind; "Unknown" stays 1.4). Legend name "Unpaved".
- The importer reads `BELAGSART` per shapefile record from
  `raw/tlm/TLM_STRASSE.dbf` (same record order as the `.shp`). Without the file
  it logs a warning and leaves surfaces as today.
- In the existing swisstopo match pass, each sample's nearest way within 20 m
  also votes `Hart` or `Natur` (`k_W` does not vote). Only edges that get
  `IN_TLM` are considered.
- Rule, with OSM values in two classes, hard (asphalt, paved) and natural
  (compacted, gravel, dirt, grass, rock):

  | OSM surface | swisstopo `Hart` | swisstopo `Natur` |
  |---|---|---|
  | Unknown | Paved | Unpaved |
  | Inferred from highway type | Paved if OSM class is natural | Unpaved if OSM class is hard |
  | Tagged | Paved if OSM class is natural | Unpaved if OSM class is hard |

  Same class keeps the OSM value, which is finer. A changed edge loses the
  "surface inferred" flag.
- Unknown and inferred values change when more than half of the edge's samples
  vote for the other reading (my call, changed in the plan review: a plain
  majority of the votes let a 5 m stub at a junction, one end nearest a road and
  one nearest a path, be decided by a tie-break). A tagged value changes only if
  at least 80 % of the edge's samples vote against it (my call, guards the "must
  not happen" above).
- The import log counts edges filled, inferred values changed and tagged values
  overwritten, each way. That is the first look at "how it behaves".
- No change to the file layout: `surface` is already one byte. An older server
  reads 8 as "Unknown". Switzerland needs a re-import; Germany and Hungary don't.

### Links

- Two entries at the end of the map menu (right-click, long-press on phones):
  "Street View here" and "Komoot here", opening a new tab.
- Street View: `https://www.google.com/maps/place/LAT,LON/@LAT,LON,17z/data=!5m1!1e5`.
  Opens Google Maps pinned at the point with its imagery layer on, so the blue
  Street View lines and 360° photo dots around the point are visible and one
  click on them opens a real panorama. Checked in a headless browser on
  2026-12-20 (Uetliberg). The layer parameter is undocumented. Changed the same
  day from the documented `map_action=pano&viewpoint=` link, which opened a
  black panorama wherever Google has no photo (owner's feedback).
- Komoot: `https://www.komoot.com/plan/@LAT,LON,15z`. **Not verified**: Komoot's
  planner loads in the browser only, so the format could not be checked from
  here. If it opens without the position, the owner says so and the entry is
  fixed or dropped.

## Left to the builder

Names, where the helper functions live, test fixtures, the legend colour for
"Unpaved" (a token beside `--surface-1…8`).
