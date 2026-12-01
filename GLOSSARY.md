# ayoo

A web app that generates scenic trail-running loops from a distance and
preference layers.

## Ways

**Way on swisstopo's map**:
A graph edge that matches a swissTLM3D road or path (`IN_TLM`). With the
filter on, only these are routed (ADR 0007).
_Avoid_: verified way, TLM-backed way, existing way

**Mark gaps** (mode "OSM, show gaps"):
Routing on every OSM way, with the loop drawn blue where a way is on swisstopo's map and red where it is not (ADR 0009). The default.
_Avoid_: verify, validate

**Edit mode**:
The state where the selected loop's vias can be added, moved or removed on the map. Entered with Edit in the route card header, left with Done there or on the map's edit bar, or Esc (ADR 0011, 0032).
_Avoid_: drag mode

**Signed strength**:
A preference's value on −100…+100: 0 is off, negative avoids, positive prefers, and the row's factor is `1 + |n|` (ADR 0012).
_Avoid_: multiplier, weight (in UI copy)

## A→B

**A→B route**:
A route from the start through ordered stops to the last stop, the finish; the other mode besides a loop (ADR 0014). The UI calls the mode "A → B" and its results "routes".
_Avoid_: point-to-point, one-way, linear route

**Stop**:
A point an A→B route visits, in list order; the last one is the finish. At most 8 (ADR 0015).
_Avoid_: waypoint, via (those are the route's drag handles)

**Direct distance**:
The length of the route through the start and the stops under the current settings; the shortest distance an A→B route may ask for (ADR 0014).
_Avoid_: minimum distance, straight-line distance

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

## Areas

**Must-pass area**:
A hard prefer area: every route has to go through it (ADR 0035). At most 10.
_Avoid_: required zone

**Must-not-pass area**:
A hard avoid area: no route may cross it (ADR 0035).
_Avoid_: blocked zone, no-go zone
