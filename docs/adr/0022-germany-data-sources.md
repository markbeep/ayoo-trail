# 0022: Data sources for Germany

Date: 2026-12-01. Source: owner.

## Decision

- **Elevation:** Copernicus DEM GLO-30 (30 m) outside CH. swissALTI3D stays the source
  inside CH.
- **"Mapped ways" filter:** Germany has no swissTLM3D. There, a way counts as mapped if
  it is in an OSM `route=hiking` relation, or is a road or `highway=track`. Only paths and
  footways outside hiking relations fail the filter.
- **Marked trails:** a way in a German hiking relation is official, with its category taken
  from `sac_scale`: none or T1 → 1, T2–T3 → 2, T4 and above → 3.
- **Route-mode toggle copy:** "Mapped ways" / "All OSM", the same in every country.
- **Start search:** Photon (komoot) replaces swisstopo's SearchServer everywhere.
- **Map:** swisstopo Topo, Satellite and the Wanderwege overlay stay CH-only. Waymarked
  Trails hiking tiles are the trail overlay outside CH (ADR 0078), once its tile terms are checked
  (Q10).

## Builder's calls (inferences, to confirm)

- "Paths and footways" means `highway` = path, footway, bridleway or steps.
- The trail overlay toggle shows both layers. Waymarked Trails draws under swisstopo, so
  in CH both show.
- The route legend reads "Blue: mapped way" / "Red: other OSM way, may not exist".
