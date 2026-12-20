# Trail surface: where to get the real ground surface

Researched 2026-12-20. Question: OSM `surface`, `tracktype`, `smoothness` and
`sac_scale` are too sparse on trails (paths stay `Unknown`, ADR 0067), so how
else can ayoo know or show what the ground is made of, ideally from photos taken
along the route?

Decided so far: Mapillary is out (ADR 0154, owner: too few pictures on trails).
Everything else is open; the choices for the owner are Q34 in
`docs/open-questions.md`.

**Tags.** **V** = read on the primary source, or seen in a live probe, on
2026-12-20. **U** = from memory, a search snippet, or a page that could not be
read. Recommendations and readings of licence text are inferences, not legal
advice.

**Probe points** (all off-road, radius as stated): Uetliberg CH (47.3496, 8.4915),
Säntis CH (47.2494, 9.3432), Feldberg DE (47.8742, 8.0044), Dobogókő HU
(47.7193, 18.8958). Uetliberg, Feldberg and Dobogókő are summits with a road,
plaza or car park close by, so their counts flatter every source. No probe
checked a plain forest trail.

## Summary

1. **No third-party source has photos along trails.** Mapillary is ruled out by
   the owner (ADR 0154). Measured over 11 hiking areas (444 km of paths), the two
   other open sources each have a photo within 25 m on about 3–5 % of trail
   length, against 9–22 % of road length (table below).
2. **Google Street View, Apple Look Around and Bing Streetside cannot be used**
   inside ayoo, by terms or because no API exists. A plain link to Google Street
   View is allowed.
3. **The one service built for this is Komoot's Trail View**: user photos
   filtered to those that show the path. It has no API and its terms forbid
   automation, so it stays a manual browser tab.
4. **The surface layer has to come from data, not photos.** In Switzerland the
   Wanderwege GeoPackage the importer already downloads has a paved/unpaved column
   (`belagsart`) that `src/import/official.rs` does not read. Nothing non-photo
   separates gravel from dirt from roots.
5. **Inline photos of the owner's trails need the owner's own camera.** Coverage
   in the open sources follows single contributors.

## 1. Street-level imagery

| Service | Trail coverage CH / DE / HU | API: near a point / bbox / line | Image licence | Automated use and derived data | Cost and limits | State |
|---|---|---|---|---|---|---|
| **Mapillary** | Not measured (token needed). U: largest crowdsourced source in all three, mostly roads | Yes (radius ≤ 50 m) / yes (bbox < 0.01 sq deg) / by sequence only. Returns image files, compass angle, date, pano flag, `on_foot`, `quality_score` (V) | CC BY-SA (V) | Allowed through the API; contributing to OSM is explicitly permitted; logo and link required; no turn-by-turn use (V) | Free. 10,000 searches/min, 60,000 entity requests/min, 50,000 tiles/day (V) | **Ruled out by the owner** (ADR 0154) |
| **Panoramax** | Within 100 m: Uetliberg 417 (2025–26), Säntis 0, Feldberg 0, Dobogókő 7 (V) | Yes / yes (max 1000 per call) / by sequence only. Keyless. Returns JPEG URLs, azimuth, date, field of view (V) | CC BY-SA 4.0 on the OSM-FR instance; varies per picture (V) | Explicitly allowed, including AI models, if the result is published under LO 2.0, CC BY 4.0 or ODbL (V) | Free. No numeric limit; needs a User-Agent with a contact URL; no grid crawling (V) | Cleanest terms. Patchy: follows single contributors |
| **KartaView** | Within 100 m: Uetliberg 25 (2017), Säntis 0, Feldberg 0, Dobogókő 43 (2019–21) (V) | Yes (≤ 500 m, one photo per sequence) / yes (150 per page) / by sequence. Keyless. Returns image files, heading, date (V) | CC BY-SA 4.0 (V) | Public API; terms don't mention ML or derived data (V) | Free. 100 requests/hour anonymous, 1,000 with a login (V) | Alive but stale; almost nothing new since 2021 |
| **Google Street View** | Not measured (key needed). U: roads, a few Trekker trails, scattered user photospheres | Point with radius only; no bbox or line (V) | Proprietary | **No.** Terms forbid storing, caching, content derived from the imagery, ML use, and showing Street View beside a non-Google map (V) | Metadata free; static image 10,000 free/month, then $7 per 1,000 (V) | Only as an outbound link |
| **Apple Look Around** | Countries listed; on-foot capture only in Swiss cities (V) | None. A MapKit JS viewer, no image or metadata access (V) | Proprietary | No pixels to use | U: Apple Developer Program | Not usable |
| **Bing Streetside** | U: none in CH/HU | Point metadata, enterprise keys only (V) | Proprietary | No | Free keys retired; enterprise ends 2028-06-30; Azure Maps lists Streetside as "N/A" (V) | Dead end |
| OpenTrailView | Nothing within 500 m of Uetliberg, nearest ~88 km (V) | Yes, keyless | Not checked | Not checked | Free | No local coverage |
| Mapilio | Unknown | API advertised, docs returned 404 (V) | CC BY-SA (V) | Not checked | — | Not usable today |

### Measured: trails against roads (2026-12-20)

Share of OSM way length with a photo within 25 m, in a 3 × 3 km box per area.
"Trail" is `highway=path|footway|bridleway|steps`, "road" is residential up to
primary. Photos from one keyless bbox query per source.

| Area | Trail km | Panoramax trail % | KartaView trail % | Road km | Panoramax road % | KartaView road % |
|---|---|---|---|---|---|---|
| CH Uetliberg–Albis | 87.4 | 12.4 | 8.4 | 39.0 | 29.4 | 21.8 |
| CH Alpstein, Schwägalp–Säntis | 27.1 | 1.1 | 0 | 3.0 | 72.1 | 0 |
| CH Creux du Van | 20.6 | 0 | 4.1 | 12.8 | 0 | 0.8 |
| CH Grindelwald First | 26.3 | 0 | 0 | 9.3 | 0 | 0 |
| DE Feldberg | 27.6 | 0.9 | 3.1 | 18.5 | 1.5 | 34.5 |
| DE Saxon Switzerland, Schrammsteine | 75.0 | 0.2 | 6.0 | 13.1 | 0 | 45.0 |
| DE Brocken | 5.0 | 0 | 6.2 | 3.9 | 0 | 91.8 |
| HU Pilis, Dobogókő–Rám gorge | 37.2 | 2.5 | 7.1 | 5.3 | 0 | 7.2 |
| HU Mátra, Kékes | 38.9 | 0 | 0 | 5.9 | 0 | 0 |
| HU Bükk, Szilvásvárad | 12.9 | 0 | 0 | 9.3 | 0 | 0 |
| HU Buda hills, Normafa | 85.6 | 1.9 | 7.9 | 53.3 | 2.5 | 23.5 |
| **All 11** | **443.6** | **3.2** | **5.2** | **173.4** | **8.8** | **21.6** |

- Tracks (`highway=track`, 361 km) are worse: Panoramax 0.4 %, KartaView 1.6 %.
- These numbers overstate trail coverage: a path beside a photographed road
  counts, and the Uetliberg and Normafa boxes include suburban footways.
- KartaView's photos are old (mostly 2016–2021) and its Normafa result hit the
  3,000-photo page cap. The areas are popular ones picked by hand, so ordinary
  forest is likely lower (inference). A twelfth area (Herzogstand) failed on an
  Overpass error and is not in the table.
- Three of 11 areas have no photo at all in either source.

### Mapillary (ruled out, ADR 0154)

- Endpoints (V, <https://www.mapillary.com/developer/api-documentation>):
  `GET https://graph.mapillary.com/images?bbox=l,b,r,t&fields=…` (limit default
  2000, max 5000) and `GET /images?lat=&lng=&radius=&limit=` (radius max 50 m,
  limit max 50). Coverage vector tiles at
  `https://tiles.mapillary.com/maps/vtp/mly1_public/2/{z}/{x}/{y}`, image layer
  at zoom 14.
- Fields include `compass_angle`, `computed_geometry`, `captured_at`, `is_pano`,
  `on_foot` ("true if the image was captured on foot"), `quality_score` and
  thumbnails at 256, 1024 and 2048 px.
- Auth: a free client token; requests without one are rejected (V, probe).
- Terms (V, <https://www.mapillary.com/terms>, effective 2024-02-15): §3(b) CC
  BY-SA; §13 permits use "to develop, edit and contribute content to
  OpenStreetMap"; §11 requires the logo and a link back when serving images
  yourself; §5 forbids unapproved "data mining, robots or similar" and use for
  "real-time navigation or route guidance, such as … turn-by-turn". A route
  planner is not turn-by-turn guidance (inference); the owner should read §5.
- Its segmentation detections have `nature--terrain`, `nature--sand`,
  `construction--flat--road` and similar: where the ground is, not what it is
  made of (V).
- **Changed in 2026** (V, docs changelog): bbox limit formalised (Jan), radius
  search added (Apr), `quality_score` (May), `on_foot` (Jun), limit defaults
  changed (Dec). Expect more changes. U: thumbnail URLs are signed and expire, so
  cache image IDs, not URLs.

### Panoramax

- Endpoints (V, <https://api.panoramax.xyz/openapi.json>):
  `GET https://api.panoramax.xyz/api/search?bbox=minLon,minLat,maxLon,maxLat&limit=N`.
  The `place_position` search only returns images looking toward the point and
  under-counts (54 against 417 at Uetliberg), so use bbox. Vector tiles with a
  MapLibre `style.json` exist at `/api/map/{z}/{x}/{y}.mvt`.
- Terms (V, OSM-FR instance, updated 2026-02-02,
  <https://panoramax.openstreetmap.fr/api/pages/end-user-license-agreement/fr>):
  photos are CC BY-SA 4.0 and "utilisables pour la création d'autres données
  dérivées (y compris des modèles d'IA) sous Licence Ouverte 2.0, CC-BY 4.0 ou
  ODbL 1.0". <https://api.panoramax.xyz/llms.txt> adds that closed derived
  databases are not permitted and attribution is mandatory.
- Bulk alternative: a weekly GeoParquet dump of all metadata (26.8 GB,
  <https://api.panoramax.xyz/data/geoparquet/panoramax.parquet>) (V).
- Risk: there is no Swiss or Hungarian instance. CH and HU photos sit on the
  French OSM instance, which describes itself as "preferably in France but
  allowed for Worldwide test" (V).
- Looked at four of the returned thumbnails (500 px): where the photo is on the
  way, the surface is readable (a gravel plaza, a compacted gravel path). One was
  a house wall beside a road.

### KartaView

- Endpoints (V, probe): `https://api.kartaview.org/2.0/photo/?lat=&lng=&radius=`
  and `…/photo/?nwLat=&nwLng=&seLat=&seLng=&itemsPerPage=150&page=`. The old host
  `api.openstreetcam.org` fails with a certificate error. Use the `imageThUrl` /
  `imageLthUrl` links on `cdn.kartaview.org`.
- Terms (V, last modified 2025-06-17, shown inside the web app): CC BY-SA 4.0,
  credit "Grab and the KartaView contributors".

### Google Street View

- Terms (V, <https://cloud.google.com/maps-platform/terms>, last modified
  2026-08-26) §3.2.3: no "pre-fetch, index, store, reshare, or rehost"; no
  caching; no content "based on Google Maps Content", with the example "construct
  an index of tree locations within a city from Street View imagery"; no use "to
  improve machine learning and artificial intelligence models"; no Street View
  "and non-Google Maps on the same screen".
- **Changed**: the $200 monthly credit was replaced by per-product free amounts
  on 2025-03-01 (V). Separate EEA terms since 2025-07-08 allow mixing with other
  maps for German or Hungarian billing addresses, but keep the other bans (V).
- What remains allowed: a plain link. `https://www.google.com/maps/@?api=1&map_action=pano&viewpoint=LAT,LON&heading=DEG`
  opens the nearest panorama, needs no key and costs nothing (V,
  <https://developers.google.com/maps/documentation/urls/get-started>). Where
  Google has no photo it opens a black panorama (owner, 2026-12-20).
- A link that shows where photos are (V, headless browser, 2026-12-20):
  `https://www.google.com/maps/place/LAT,LON/@LAT,LON,17z/data=!5m1!1e5` opens
  Google Maps pinned at the point with the imagery layer on: Street View lines,
  photo paths and 360° photo dots. Keyless. The `!5m1!1e5` parameter is not
  documented.
  On a phone's browser it loses the layer (V, headless Chromium as Pixel 7 and
  iPhone 14, 2026-12-20): Google's mobile site shows the pin and "This link is
  not supported in the mobile version of Google Maps". The `map_action=pano`
  link opened a panorama there. The Google Maps app was not tested.
- Knowing inside ayoo whether a panorama exists (V, read 2026-12-20): the Street
  View Static API metadata request
  (<https://developers.google.com/maps/documentation/streetview/metadata>)
  answers for a point with `OK` or `ZERO_RESULTS`, the panorama's own position,
  date and `pano_id`; "available at no charge. No quota is consumed". It needs
  an API key, so a Google Cloud project with billing set up. The image request
  documents `radius` (default 50 m) and `source=outdoor`; the metadata page does
  not say they apply to it (U). The Maps URL accepts `pano=ID`, which would open
  that exact panorama. Terms §3.2.3(e) forbid using the service "with or near a
  non-Google Map in a Customer Application", so under the standard terms this
  is not allowed in ayoo (my reading, not legal advice). The EEA terms allow
  mixing, but Switzerland is not in the EEA (inference: they follow the billing
  address).

## 2. Other photo sources

| Source | Public API | Programmatic access | Photo licence | Cost and limits | Use for surface |
|---|---|---|---|---|---|
| **Wikimedia Commons** | Yes, keyless geosearch (V) | Allowed with an identifying User-Agent; query from the server and cache, not once per page view (V) | Per file: CC BY, CC BY-SA, CC0 (V) | Free. 200 requests/min identified, 10/min not; limits "new in 2026 and subject to … change" (V) | Dense, but few photos of the tread |
| **OSM photo tags** on ways | Already in the OSM import | Yes | Depends on the target | Free | Exact way-to-photo link; sparse |
| **Flickr** | Yes, `flickr.photos.search` by radius or bbox (V) | API only; scraping banned (V). API keys for Pro subscribers only (U, snippet; changed 2025) | Per photo, mostly all rights reserved | 3,600 queries/hour; cache 24 h at most (V) | Not probed (no key) |
| **iNaturalist** | Yes, keyless (V) | "Not data scraping"; ≤ 60 requests/min, ≤ 10,000/day (V) | Mostly CC BY-NC; 25–35 % all rights reserved (V) | Free | Densest off-road, also in HU; but close-ups of plants and fungi |
| **Camptocamp** | Yes, keyless bbox (V) | Tolerated; terms not read | CC BY-NC-ND seen (V) | Free | Alpine CH only; 0 at Dobogókő |
| Geograph Deutschland | Key by email (V) | Currently closed to anonymous clients because of AI bots (V) | CC BY-SA | Free | < 1 photo per km², DE only |
| **Komoot** (Trail View) | No. OAuth API returns the user's own tours only (V) | Partner credentials (U); robots.txt blocks its web API (V) | All rights reserved | Free to look at in a browser | Best content; manual viewing only |
| **Outdooractive** | Yes (V) | "You must purchase an API license" (V) | Per image | Price not public | Curated, scenic |
| **Trailforks** | On approval | "not guaranteed or usually granted to … individuals for personal projects" (U, snippet) | Unclear | Free if approved | MTB trails; not obtainable |
| **Strava** | Yes, OAuth | **No.** Policy of 2026-06-01 forbids showing other users' data and any AI use (V) | — | Free; 200 requests/15 min | None permitted |
| **AllTrails** | None found (U) | **No.** Terms of 2025-12-17 forbid automated queries and scraping (V) | All rights reserved | — | None permitted |
| **Wikiloc** | None found (U) | **No.** Robots and systematic extraction forbidden (V, archived copy) | All rights reserved | — | None permitted |
| Google Places photos | Yes, paid | No caching, derived data, ML, or non-Google map (V) | Google / contributors | 1,000 free/month, then $7 per 1,000 (V) | POI photos, not trails |
| hikr.org, Bergfex | None | No (V: hikr blocks automated clients and reserves rights; Bergfex terms §7) | All rights reserved | — | Stays with Q27 |

- **Komoot Trail View** (V, press release of 2022-08-02,
  <https://newsroom.komoot.com/216843-komoot-launches-trail-view-a-unique-proprietary-technology-that-brings-maps-to-life/>):
  "Trail View scans all uploaded images and shows only those with paths and
  trails"; about 1 million of 15 million photos qualified; "available for all
  komoot users via the komoot web platform". U (support article returned 403,
  seen as a search snippet): still a map layer of green dots in the web planner,
  login needed, not in the mobile planner. No coverage figure for CH, DE or HU
  was found. Ride with GPS launched a similar free "Community Photos" layer in
  February 2026 with over 300,000 photos, skewed to North American cycling
  (<https://ridewithgps.com/news/11205-introducing-the-community-photo-layer>,
  seen through a secondary article).
- **Commons** endpoint (V):
  `https://commons.wikimedia.org/w/api.php?action=query&generator=geosearch&ggsnamespace=6&ggscoord=LAT|LON&ggsradius=R&prop=imageinfo|coordinates&iiprop=url|extmetadata&iiurlwidth=320`
  returns coordinates, a thumbnail URL, licence, author and date in one call.
  Files within 500 m: Uetliberg 428, Säntis 193, Feldberg 71, Dobogókő 80. Titles
  that mention a path: 9, 1, 4 and 0. Most are views, towers and huts, many
  imported from Panoramio (2007–2016).
- **OSM photo tags** (V, taginfo, worldwide counts on ways): `wikimedia_commons`
  186,074; `image` 176,843; `mapillary` 159,633; `panoramax` 21,507. Density on
  CH/DE/HU trail ways was not measured.
- **Strava** (V, <https://www.strava.com/legal/api_policy>): §2.3 "You may not
  display or disclose Strava Data related to other users, even if such data is
  publicly viewable"; §5.3 bans any use for an "AI Application". This policy
  replaced the November 2024 text on 2026-06-01.

## 3. Non-photo methods

| Method | What it resolves | Coverage CH / DE / HU | Licence | Effort | Under forest canopy |
|---|---|---|---|---|---|
| **swissTLM3D `belagsart`, `objektart`, `kunstbaute`** | Paved/unpaved, path width class, pathless, stairs, bridge, ford | Full / – / – | swisstopo OGD | Very low: same table `official.rs` reads | Good (surveyed) |
| **swissTLM3D `TLM_BODENBEDECKUNG`** | Rock, boulders, scree, wetland, glacier under an edge | Full / – / – | swisstopo OGD | Low: polygon overlay | Good for areas ≥ 625 m² |
| ATKIS Basis-DLM `befestigung` | Surfaced/unsurfaced on paths and farm tracks | – / per state, fill varies / – | dl-de/by, dl-de/zero or CC BY (U per state) | Medium | Good where filled |
| Lechner road database `RST` | Paved/unpaved | – / – / full | Paid, 80 Ft per km (V) | Medium plus purchase | Unknown |
| OSM `natural=scree`, `bare_rock`, `wetland` polygons | Rock, scree, wet ground under an edge | All three, mapped unevenly | ODbL | Low: like the forest layer | Good |
| Rule-based prior | Likely rock or technical ground | All three | Data already held | Low | A guess only |
| Aerial orthophotos (SWISSIMAGE 10 cm, state DOP20) | Paved, gravel, dirt, pathless, in the open | CH yes / DE per state / HU not open | Free in CH | High: ML pipeline | **None** |
| LiDAR roughness (swissSURFACE3D) | Smooth against blocky | CH yes / DE per state / HU no | Free in CH | High | Works, coarse |
| Land cover 10 m (WorldCover, Dynamic World) | Surroundings only | All three | CC BY 4.0 | Low | Context only |
| HeiGIT road-surface dataset | Paved/unpaved per OSM way | Adds 0.37 % of missing in CH, 1.1 % in HU (V) | ODbL | Low | — |
| Overture `road_surface` | Same as OSM tags (inference) | — | ODbL | — | — |
| Strava Metro, heatmap, Trailforks ratings | Nothing obtainable | — | Terms forbid or approval needed | — | — |

- **swissTLM3D** (V, object catalogue 2.4, Feb 2026). `BELAGSART` is binary:
  100 Hart ("z.B. Asphalt oder Beton"), 200 Natur ("z.B. Kies oder Gras").
  `OBJEKTART` includes `1m Weg`, `2m Weg` and `Markierte Spur` ("Kein sichtbarer
  Weg"). `KUNSTBAUTE` includes Treppe, Bruecke, Steg, Furt.
- **Measured on the file the importer fetches** (V, downloaded 2026-12-20,
  `swisstlm3d-wanderwege_2056_5728.gpkg.zip` of 2026-07-28, 409,276 segments):
  table `tlm_strassen_strasse` has `belagsart`, `objektart`, `kunstbaute`,
  `wanderwege`. Segment counts:

  | `objektart` | Hart | Natur | k_W |
  |---|---|---|---|
  | 1m Weg | 16,583 | 77,611 | 0 |
  | 2m Weg | 42,871 | 95,609 | 0 |
  | Markierte Spur | 0 | 0 | 6,601 |

  Also 3,755 `Treppe`, 18,111 `Bruecke`, 890 `Furt`. These are counts, not
  lengths, and cover the hiking network only.
- **Measured on `swissTLM3D_TLM_STRASSE.dbf`** (V, read 2026-12-20 from
  `swisstlm3d_2026-02_2056_5728.shp.zip`; 83 MB packed, 2.1 GB unpacked; the
  justfile fetches only the `.shp` today). 2,096,632 records, the same count as
  the `.shp`. `BELAGSART` is text, 10 characters: `Hart` 1,433,191, `Natur`
  640,283, `k_W` 23,158, nothing else. `OBJEKTART`, `KUNSTBAUTE` and
  `WANDERWEGE` are there too. Largest groups:

  | `OBJEKTART` | Hart | Natur | k_W |
  |---|---|---|---|
  | 1m Weg | 155,042 | 181,975 | 0 |
  | 2m Weg | 287,586 | 422,910 | 0 |
  | 3m Strasse | 375,393 | 27,027 | 0 |
  | 4m Strasse | 424,864 | 705 | 0 |
  | Markierte Spur | 0 | 0 | 6,748 |
  | Verbindung | 0 | 0 | 16,236 |
- **Germany.** ATKIS `AX_WegPfadSteig` and `AX_Fahrwegachse` have an optional
  `befestigung` attribute (V, Baden-Württemberg catalogue 7.1.2). Saxony's
  catalogue lists none (V). Open-data status per state beyond Baden-Württemberg
  is U. Measure the fill rate in one state before building on it.
- **Hungary.** No open official dataset with surface was found.
- **Aerial imagery.** At 10–20 cm a path is 3–20 pixels wide: enough in the open,
  useless under closed canopy, which is where ayoo's users run (assessment, not a
  cited result). `belagsart` is already swisstopo's human reading of the same
  imagery.
- **ML on ground photos.**
  - StreetSurfaceVis (V, <https://pmc.ncbi.nlm.nih.gov/articles/PMC11739464/>):
    9,122 Mapillary images, mostly Germany, CC BY-SA; classes asphalt, concrete,
    paving stones, sett, **unpaved** (not subdivided). Type accuracy 0.91;
    GPT-4o alone reached 39–65 % precision on rare classes.
  - SurfaceAI (V, <https://ar5iv.labs.arxiv.org/html/2409.18922>) aggregates such
    predictions per OSM segment: accuracy 0.91 in Berlin, 0.76 in a rural
    municipality, and about 20 % of segments had no image.
  - GOOSE (V, <https://goose-dataset.de/>): German off-road dataset, CC BY-SA 4.0,
    vehicle viewpoint; U: has soil, gravel and rock classes.
  - No labelled dataset of footpath surfaces and no published accuracy for
    vision-language models on trail classes was found.

## 4. Recommended approach

A recommendation, not a decision. Steps marked **auto** need no person; steps
marked **manual** do.

**Step 1 — surface from data (auto, at import).** Read `belagsart`, `objektart`
and `kunstbaute` in the existing Wanderwege pass; overlay `TLM_BODENBEDECKUNG`
for rock and scree; in DE and HU use OSM `natural=scree|bare_rock|wetland`
polygons the way forest is done. This fills paved/unpaved for most Swiss hiking
paths with no photo at all. Keep such values flagged as their own source, as
ADR 0067 flags inferred ones.

**Step 2 — links for the manual check (auto to build, manual to use).** From a
point on the route, open Google Street View at that point (keyless link, section
1) and the Komoot planner at that place with Trail View switched on. This keeps
the photo check a separate tab, as today, but one click away. Whether Komoot
accepts a link to a map position was not checked.

**Step 3 — the owner's own photos (manual capture, auto after that).** Run with
a phone or action camera taking a geotagged photo every few seconds. Then either
ayoo reads the folder and matches each photo to the nearest edge by its GPS
position, or the photos go to Panoramax and ayoo reads them back from its API.
The first needs no third party; the second shares them and gives a viewer for
free. One 15 km run covers more trail than both open sources hold in most of the
areas measured.

**Step 4 — third-party photo strip: not recommended now.** Querying Panoramax,
KartaView and Commons along a route works technically (bbox per ~500 m chunk,
keep photos within ~20 m that look along the path, proxy and cache as the Windy
webcams do, ADR 0138). At 3–5 % of trail length it would show an empty strip on
most routes. Worth a second look only if step 3 goes through Panoramax, because
then the same code shows the owner's photos.

**Step 5 — classify automatically (optional, later, on own photos).**

1. Label about 200 photos by hand first (manual). No published accuracy covers
   trail classes, so this is the only way to tell whether a classifier is right.
2. Run a vision-language model on each photo with a fixed class list: asphalt,
   paved, compacted, gravel, dirt, grass, rock, roots, sand, boardwalk, scree,
   snow, not visible (auto). A StreetSurfaceVis-style model is no help because it
   lumps everything unpaved together.
3. Take the majority per edge and store it with source, photo and capture date,
   separate from OSM and swisstopo values (auto).
4. Review by hand any edge with one photo or disagreeing photos, and every value
   sent back to OSM (manual).

## Uncertain or recently changed

- Mapillary's trail coverage was never measured here (no token); it is out on
  the owner's word (ADR 0154).
- Google Street View trail coverage (Trekker, user photospheres) is unmeasured:
  it needs a key, and its terms forbid use beside a non-Google map.
- Komoot Trail View's current state and its coverage in CH, DE and HU are
  unverified beyond the 2022 press release.
- The coverage table is 11 hand-picked areas, not a sample of the owner's routes.
- Panoramax publishes no numeric rate limit, its data-export docs page returned
  404, and hosting of non-French photos is described as a test.
- KartaView: host moved to `api.kartaview.org`; docs are only inside the web app;
  100 requests/hour without a login.
- Google: pricing restructured 2025-03-01, EEA terms since 2025-07-08, terms last
  modified 2026-08-26. Clause numbers were read through a summarising fetch tool;
  re-read before relying on exact wording.
- Bing Maps is retired for free accounts; U: the date was 2025-06-30.
- Wikimedia API rate limits are new in 2026. Strava's API policy is new as of
  2026-06-01.
- Flickr "API keys for Pro only" and the Trailforks API conditions were seen only
  as search snippets (their pages returned 403). Wikiloc's terms were read from an
  archived copy.
- Not checked: Mapillary, Google, Flickr and Windy counts at the probe points (no
  keys); Apple's MapKit terms; Outdooractive's price; German open-data status per
  state.
