# Continuous map in H3 cells: design

Date: 2026-12-01. Status: for the owner's approval. Supersedes the serving half of
ADR 0021 (country shards). ADR 0022's data sources stay. Decisions: ADR 0023.

## 1. Intent

Coverage should grow from CH + DE to all of Europe, later maybe the world, while
the server's memory stays roughly proportional to the areas people are routing in,
not to the size of the coverage. Today every country is one `graph.bin` that the
server reads end to end at startup. With CH + DE that is 1.5 GB of heap plus
3.3 GB of file pages, and it grows linearly with every country added.

## 2. Goals

- One continuous map. Loops and A→B routes cross borders, and there is no shard
  picking.
- The map is stored in **cells**: H3 resolution-5 hexagons (~250 km²). At German
  density a cell holds ~2.5 MB, and ~25 MB in a city.
- A request loads only the cells around it. Startup reads a small index only.
- Everything whose size grows with coverage lives in mmapped files. The heap holds
  only the index and per-request working memory.
- A country can be refreshed on its own: its import rebuilds every cell that
  touches it, and nothing else.
- Target box for CH + DE: 4 GB RAM, 2 CPUs, with room to spare (owner).

## 3. Non-goals

- A hard memory budget with explicit eviction. The soft limit is accepted (§5).
- Cross-border travel time. Transit stays one timetable per country (owner).
- Live reload after a refresh. The server picks up new cells on restart
  (builder's call).
- Byte-identical Swiss output. Answers may change, for example through renumbered
  nodes and the new start snap (owner).
- Complete border cells toward countries that aren't covered. A border cell with
  AT or FR on one side holds only the covered side until that country is added
  (owner).
- Country shards as a mode. They go away.

## 4. Anti-goals

- Heap that grows with coverage. A request's memory must not depend on how many
  countries exist.
- A startup that walks the whole map.
- Duplicated or missing stretches where two countries meet.

## 5. Constraints

- **Memory (owner): soft limit.** In a Kubernetes pod, clean mmapped file pages
  count toward the limit but are dropped before anything is killed. Only heap
  (RssAnon) can get the pod OOM-killed. The rule is therefore: heap holds the
  index and per-request work, and everything else is mmapped.
- **Refresh (owner):** one country at a time. A refresh reads the raw extracts of
  that country's covered neighbours too, for the border cells. They stay on disk
  as today.
- **Import memory:** bounded by one country plus its border cells. Germany peaked
  at 16.9 GB on a 61 GB machine.
- **Ids:** the world has a few billion nodes, close to the u32 limit. Global ids go
  away. Each cell has local ids, and each request has its own (§7.4).
- **Request footprint:** a loop of length D stays within D/2 of its start
  (`REGION_RADIUS`, `src/generate.rs:33`).

  | Loop length | Cells | Data |
  |---|---|---|
  | 15 km | 4–7 | ~15 MB |
  | 50 km | ~12 | ~35 MB |
  | 80 km (the cap, `src/server.rs:302`), with a 1.5× margin | ~45 | ~110 MB |

  The server runs one request per CPU at a time (`permits()`). With 2 CPUs that is
  ≤ ~250 MB of request heap, which fits the 4 GB target easily.

## 6. Approaches

Storage and serving model:

1. **Country shards, each sorted spatially inside its file.** The smallest change,
   but cross-border routes keep failing, and that multiplies at Europe scale.
   Rejected by the owner.
2. **(country, cell) pieces, one per country import, stitched at the border.**
   Two separate imports would have to agree to the metre on where the border runs,
   or stretches get doubled or lost. Dropped once the owner proposed approach 3.
3. **Whole cells, each built by one import run from every extract that covers it.
   The country is only a label per way.** Chosen by the owner. The border only
   decides which rules and DEM apply to a way, so a coarse boundary file is enough.
4. **As 3, with a hard memory budget and LRU eviction.** Deferred. The soft limit
   is accepted.

How the routing engine reads cells (builder's call):

- **A. Assemble a small in-memory graph per request** from the cells it needs,
  with local u32 ids. Today's `Graph`-based code (snap, `Region`, `route`,
  `generate`) then runs on it unchanged. The cost is a copy of the needed cells per
  request, bounded by the radius (§5) and freed afterwards, plus the assembly time.
- **B. Teach the engine (cell, local id) ids directly.** No copy, but every
  accessor in graph, snap, region, route and generate changes.

Recommendation: A. It fits the memory target and leaves the cost model and the
generator untouched.

## 7. Cells

### 7.1 Building a cell

- One import run builds a whole cell from every available raw extract that
  covers it: one extract for an inland cell, two or more for a border cell.
  Duplicate OSM elements across extracts are merged by OSM id.
- Each **edge** gets a **country label**: the country whose boundary polygon
  contains the edge's midpoint (§7.3). The label picks:
  - the trail rules: swissTLM3D + Wanderwege for CH, and hiking relations
    elsewhere (ADR 0022);
  - the DEM: swissALTI3D in CH, and GLO-30 elsewhere.
- An edge whose label is a country that isn't covered is dropped. That is the
  incomplete side of a border cell (owner), and it fills in when that country is
  added.

### 7.2 Cutting at cell edges

- Every way is cut where it crosses a cell edge. The cut point becomes a node
  with a **stitch key** derived from the way itself: (way id, index of the
  crossed segment, the two cell ids). Neighbouring cells compute the same key
  without seeing each other's data, even when they were built in different runs.
- Junctions inside a cell are split as today. Because the whole cell comes from
  one run with complete data, its splits are consistent.
- Each cell lists its **boundary nodes**: the stitch keys of its cut points, plus
  the OSM node ids of junctions that lie exactly on a cell edge.
- **Accepted consequence:** if a way changed in OSM between the runs that built
  two neighbouring cells, its two halves may no longer share a key. That crossing
  is missing until the older cell is rebuilt. Within one country refresh, all
  cells come from one run, so this only happens at the edge of a refreshed
  country.

### 7.3 Country boundaries

The boundary only labels ways (§7.1). An error of tens of metres means a few
border ways get the neighbour's rules, which is acceptable. Default (builder's
call, owner to check): Natural Earth admin-0 at 1:10m. It is public domain and
one bundled file. The same file also decides which cells a country's refresh
rebuilds: those its polygon touches.

### 7.3a A refresh

- Refreshing country X rebuilds every cell that X's polygon touches. For a border
  cell, the run also reads the covered neighbours' extracts, as they are on disk.
- Adding a new country rebuilds its cells, including the border cells it shares
  with existing countries. Those then become complete on that side.

### 7.4 What a cell holds

A cell holds everything a request needs from its area, laid out struct-of-arrays
as in today's graph format (design.md §7):

- nodes (with elevation), edges and attributes (including the country label),
  geometry and geometry Z, local adjacency;
- the boundary node list (local node id → stitch key);
- a snap index for the cell (today's 250 m grid, local to the cell);
- packed routing records (today's `HotEdge`, built into the heap at startup);
  these are now built at import and mmapped;
- view scores per edge and per node (today's `set_view` at startup); these are now
  baked in at import;
- anchors (peaks, viewpoints) inside the cell;
- the 100 m view, town and road grids for the cell, in a local metric projection
  centred on the cell. That replaces one CRS per country, which can't span
  Europe's UTM zones.

### 7.5 Files

- Cells are stored in pack files with an index of cell id → (file, offset,
  length). The builder decides the grouping. One file per refresh run works, and
  so does one file per country, as long as a refresh can replace exactly the
  cells it rebuilt and nothing else. Writes go to a temp file and are renamed into
  place.
- Transit stays one file per country, `data/transit/<cc>.bin`.

## 8. Serving

### 8.1 Startup

- Read the cell index into memory: ~40 k cells for Europe, far under 100 MB.
- mmap the pack files and touch nothing else. There is no component labelling,
  no `set_view` and no `hot_edge` pass.

### 8.2 A request

1. Find the cells it needs:
   - a loop: the start's search radius plus a margin (default 1.5×, shrinking for
     long loops so per-request heap stays within §5; builder's call);
   - A→B: the corridor, an ellipse around start and finish matching today's
     `(D + |AB|)/2` bound;
   - `/api/route`: the waypoints' bbox plus a margin, capped.
2. **Assemble** them into a small `Graph`. Copy nodes, edges and geometry with
   fresh local ids, merge boundary nodes by stitch key, and rebuild adjacency.
   Routing records and view scores come along from the cells.
3. Run snap, `Region`, `route` and `generate` on it as today.
4. Drop it. Keeping a few recently assembled areas is optional (builder's call),
   if assembly dominates request time.

### 8.3 Snapping (owner)

The start snaps to the nearest allowed way. It no longer snaps only into the
largest connected group (`snap_start`, `src/snap.rs:133`). If the start sits on a
small disconnected group and no loop is found, the request fails with the
existing "no loop" error.

Other code that uses connected groups keeps them by labelling **the assembled
graph** per request (my call). That covers via and must-pass placement in
`src/generate.rs` (≈ lines 210, 406, 487), plus waypoint snapping and "no path"
in `compute_route`. It is cheap, because it never walks the whole map.

### 8.4 Legs that leave the loaded area

Today a leg that leaves the search region falls back to the whole graph
(`src/generate.rs:31`). That fallback now covers only the assembled area, and an
attempt that needs more is dropped.

### 8.5 Tiles, travel, health

- **Grid tiles** (view, town, roads) render from the cells a tile overlaps.
  They're served and shown only from **zoom 9** up, about a 75 km tile; zoomed
  further out the overlays are hidden (owner). The client sets the sources'
  `minzoom` to 9, and the server answers 204 below it.
- **Travel time:** the origin's country label (by §7.3) picks the timetable.
  Origins outside covered countries get an empty list, as today.
- **`/api/health`:** `shards` becomes `countries: [{ code, bbox, osm_date, view }]`.
  The union `bbox` and the other fields stay, and the client's search filter keeps
  using the country codes.

## 9. Import

- `trail-calc-import --region <cc>` rebuilds the cells that the country touches
  (§7.3a). The steps:
  1. read the needed extracts;
  2. label edges by country;
  3. apply each country's trail data and DEM;
  4. land cover, anchors;
  5. cut at cell edges;
  6. per cell: snap index, routing records, view scores, grids;
  7. write the pack and swap it in.
- View and heat grids are computed for the refreshed area as today, then cut per
  cell. `trail-calc-view` folds into the import or writes into the pack
  (builder's call).

## 10. Testing

- **Stitching:** a fixture with a way crossing a cell edge, and one crossing a
  country border. Both get assembled, and a route across each succeeds with the
  right length and no duplicated stretch.
- **Partial border:** a border cell with a missing neighbour country holds only
  the covered side, and a start there still routes on that side.
- **Refresh:** rebuilding country X leaves cells that don't touch X
  byte-identical.
- **Memory:** after startup with CH + DE, RssAnon stays under 200 MB. During two
  concurrent 80 km requests it stays well under the 4 GB target (measured, as in
  Task 8).
- **Swiss sanity, not byte identity:** the Task 0 baseline starts still return
  loops, with lengths within today's tolerance.

## 11. Left to the builder

- The H3 library (e.g. the pure-Rust `h3o` crate), the margin factor and its
  scaling for long routes, the assembled-area cache, the pack file grouping and
  layout, and how `trail-calc-view` folds in.
- The A* scratch (`src/route.rs:93`, `src/region.rs:71`) is sized to the
  assembled graph, so it no longer grows to a whole country's node count.
- Migration: CH and DE are re-imported into cells. The owner deletes the old shard
  dirs once the new server works, and updates the deploy files.
