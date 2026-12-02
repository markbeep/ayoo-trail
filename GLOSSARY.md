# ayoo

A web app that generates scenic trail-running routes from a start, a distance
and preference layers.

## Routes

**Loop**:
A route that starts and ends at the start; the default mode. The UI names loops
"Loop A", "Loop B"… best score first (ADR 0115).
_Avoid_: round trip, circuit

**A→B route**:
A route from the start through ordered stops to the last stop, the finish; the other mode besides a loop (ADR 0014). The UI calls the mode "A → B" and its results "routes".
_Avoid_: point-to-point, one-way, linear route

**Stop**:
A point an A→B route visits, in list order; the last one is the finish. At most 8 (ADR 0015).
_Avoid_: waypoint, via (those are the route's drag handles)

**Direct distance**:
The length of the route through the start and the stops under the current settings; the shortest distance an A→B route may ask for (ADR 0014).
_Avoid_: minimum distance, straight-line distance

**Via**:
A turning point a route is built through, placed by the generator and shown as a drag handle in edit mode.
_Avoid_: waypoint, anchor

**Copy**:
The edited version of a generated route, shown next to it with a star ("A\*"). It keeps its vias when settings change; the generated route is re-picked (ADR 0137).
_Avoid_: edited loop, variant

**Edit mode**:
The state where the selected route's vias can be added, moved or removed on the map. Entered with Edit in the route card header, left with Done there or on the map's edit bar, or Esc (ADR 0011, 0032).
_Avoid_: drag mode

**Checkpoint**:
A named point the user puts on the selected route; exported to GPX as a waypoint (ADR 0134).
_Avoid_: marker, POI

## Scoring and settings

**Score**:
0–100: how close a route gets to the best route the user's settings allow (ADR 0120).
_Avoid_: rating, quality

**Score bar**:
One term of the route card's breakdown (Surface, Forest, …): the route's own value for that term, whatever its weight (ADR 0109).
_Avoid_: metric bar

**Climb goal**:
How much climb the user asks for, in meters or as a notch (Gentle, Hilly, Mountain) or Max, with how closely to match it (ADR 0114, 0099).
_Avoid_: elevation target, hilliness

**Hardest trail**:
The highest SAC grade (T1–T6) a route may use; a hard limit, default T3 (ADR 0117).
_Avoid_: max difficulty

**Signed strength**:
A preference's value on −100…+100: 0 is off, negative avoids, positive prefers, and the row's factor is `1 + |n|` (ADR 0012).
_Avoid_: multiplier, weight (in UI copy)

## Ways

**Mapped way**:
A way counted as real: in Switzerland one on swisstopo's map (swissTLM3D); elsewhere one in an OSM hiking relation, or any road or track. With "Mapped ways" on, only these are routed; "All OSM" routes every way (ADR 0007, 0018, 0022).
_Avoid_: verified way, TLM-backed way, way on swisstopo's map

**Mapped-ways coloring**:
The "Color by: Mapped ways" view of a route: blue on mapped ways, red elsewhere. The default coloring (ADR 0018).
_Avoid_: mark gaps, swisstopo coloring, verify

**Marked trail**:
A way on the official hiking network: swisstopo's Wanderwege in Switzerland, OSM hiking relations elsewhere (ADR 0022).
_Avoid_: official trail (in UI copy), signed trail

## Areas

**Avoid area** / **Prefer area**:
A circle the user places on the map. Soft areas only make routes through them cheaper or dearer; hard ones are must-pass or must-not-pass (ADR 0133).
_Avoid_: zone (in UI copy), exclusion

**Must-pass area**:
A hard prefer area: every route has to go through it (ADR 0035). At most 10.
_Avoid_: required zone

**Must-not-pass area**:
A hard avoid area: no route may cross it (ADR 0035).
_Avoid_: blocked zone, no-go zone

## Travel time

**Travel origin**:
A numbered point someone travels from to reach a start.
_Avoid_: home, commute origin

**Time budget**:
The most one-way, door-to-door minutes a travel origin allows.
_Avoid_: commute time, limit

**Shared reach**:
The places that every travel origin reaches within its own time budget.

**Partial reach**:
The places that some, but not all, travel origins reach.

**Travel time** (layer):
The map layer that shows shared and partial reach.
_Avoid_: commute, isochrone (in UI copy)
