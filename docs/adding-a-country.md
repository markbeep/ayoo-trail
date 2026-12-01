# Adding a country

Recipe for a new region `<cc>` (ISO 3166-1 alpha-2, lowercase). Hungary (ADR 0025) is the
worked example: `jj log -r 'description(glob:"*Hungary region*")'` shows the full diff.

Data sources, the grid projection and transit feeds are owner decisions (AGENTS.md): put
each open one in `docs/brief.md` Open Questions and ask before choosing. The defaults below
are what ADR 0022 and 0025 settled for non-Swiss countries.

## Steps

1. **Pick the projection.** Grids (`view.bin`, `town.bin`, `roads.bin`) are drawn in one
   transverse-Mercator zone per country. Use the UTM zone whose central meridian is closest
   to the country's middle; the Krüger series in `src/crs.rs` holds 1 cm within 7° of it.
   UTM 32N (9° E) and 34N (21° E) exist. A new zone is one `Crs` variant (next free `u8`;
   the byte is stored in `view.bin`) plus a test against pyproj values for 3–4 points
   across the country (`uv run --with pyproj`, EPSG:258xx). Done when `cargo test crs::`
   passes with the new zone's test.
2. **Add the region.** In `src/import/mod.rs` `region()`: code, bbox covering the whole
   country (check the extreme points), the `Crs`, `swiss: false`, the Natural Earth
   `ISO_A2_EH` labels, and the Geofabrik file name. Add a test like
   `hu_region_is_utm34_and_not_swiss` (crs, labels, extract, extreme towns inside the
   bbox). Then add `"<cc>"` to every `value_parser` list in `src/bin/{import,view,transit}.rs`
   and to `let regions = [...]` in `src/bin/import.rs`. Done when `grep -rn '"hu"' src/bin`
   shows the new code beside it at all four places.
3. **Add the download.** One line in the `case` of `just data` (`justfile`): the Geofabrik
   extract and the GLO-30 tile ranges `lats="S N" lons="W E"` (integer degrees of the
   tiles' south-west corners covering the bbox). Done when `just --summary` parses.
4. **Record the decision.** A new ADR (`docs/adr/NNNN-<country>-region.md`) for the sources
   and projection, with inferences under "Builder's calls"; any open data question (transit
   feed, licence) as a new row in `docs/brief.md` Open Questions. Update the region lists
   in `docs/design.md` §12 and the `REGION=` comment in `docker-compose.yml`.
5. **Check and commit.** `just check`, then `jj commit`.
6. **Build the data**, in this order (log each to `data/<cc>-build-logs/`):
   - `just data <cc>`: OSM extract and GLO-30 tiles into `data/raw/` (Hungary: 8.5 min).
   - `just view <cc>`: `data/<cc>/view.bin` (Hungary: 57 s). It must exist **before** the
     import, which bakes the scores into the cells (ADR 0026); an import without it logs
     "no view scores" and writes cells without views.
   - `just import <cc>`: cells plus `data/<cc>/{meta.json,town.bin,roads.bin}`
     (Hungary: 70 s; Germany: 15 min and 18 GiB RAM). Done when the summary shows DEM
     missing samples near 0 % and `grids=` ≥ 1 on the `view` log line.
   - `just transit <cc>` only once a GTFS feed is chosen; it reads `data/raw/gtfs-<cc>`.
7. **Verify locally.** Start a release server on the data (`DATA_DIR=data
   BIND=127.0.0.1:8099 ./target/release/trail-calc-server`) and check: `/api/health` lists
   `<cc>` with `view: true`; `POST /api/generate` for a 15 km loop in 3–4 places (city,
   hills, border) answers 200 with routes; `/api/tiles/{view,town,roads}/10/x/y` answer 200
   inside the country; `scripts/ch-baseline.sh compare data` stays all `ok`. Stop the
   server by its PID: `pkill -f trail-calc-server` also matches other sessions' servers.
8. **Record numbers** (durations, cells, nodes, edges, sizes) in `docs/milestones.md` and
   commit.

## Reference

- **Border cells.** A cell holding edges of two covered countries is rewritten by whichever
  import runs last, which reads the neighbour's extract too and keeps each side's rules
  (Swiss DEM and trail data for CH edges). Neighbours that are not imported are dropped at
  the border. After re-importing a country, the shared border cells changed as well.
- **Re-import after format changes.** Cells carry the graph format version; a server built
  after a format change refuses older cells (`unsupported graph file version`). Re-import
  every country with `--force`, in dependency order: `ch`, then `de` (it rewrites CH/DE
  border cells), then the rest.
- **Deploy.** The server reads `data/cells/` and each `data/<cc>/` (meta.json required;
  view/town/roads/transit optional) and nothing in `data/raw/`. Copy the new cell files and
  `data/<cc>/`, then `chmod -R a+rX` the data directory: the image runs as distroless
  `nonroot`, and an unreadable cell folder shows only as a 500 "routing failed" with no
  log line. Countries are read at startup, so restart the pod. A new `Crs` also needs a new
  image, since older servers can't read the new projection byte.
- **Client.** The client takes countries, bboxes and the place-search filter from
  `/api/health`; a new country needs no client change.
