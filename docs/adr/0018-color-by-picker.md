# 0018: One "Color by" picker for the route line and the elevation chart

Date: 2026-11-30. Source: owner. Supersedes the "Color by preference" switch (ADR 0090) and the
colouring half of ADR 0009; closes Q29.

## Decision

- The selected route has one "Color by" choice: **Off, Preference, Elevation, Gradient,
  Surface, swisstopo**. It colours the map line and the elevation chart the same way.
- **Elevation**: relative to this route, its lowest point green, its highest red.
- **Gradient**: absolute grade, uphill and downhill alike; green flat, red steep, on a fixed
  scale so routes compare.
- **Surface**: one colour per surface type. Hovering the line or the chart names the surface.
- **Preference**: today's cost colouring. **swisstopo**: today's blue/red marking, blue where the
  way is on swisstopo's map, red where it is OSM only. It works the same in both routing modes
  (with swisstopo only, the whole line is blue).
- The swisstopo choice in Preferences drops to two modes, **swisstopo only** and **OSM**.
  "Show gaps" is now the swisstopo colouring, not a routing mode.
- Hovering the line or the chart shows the value of the chosen colouring under the chart.

## Builder's calls (inferences, to confirm)

- The default and Clear all pick **swisstopo** colouring, so a fresh session looks like today's default.
- Old share links with `v=0` open with OSM routing; the colouring is not part of the link.
- Gradient bands: under 3 %, 3–8, 8–15, 15–25, 25 % and up, over a ±25 m smoothing window.
  These are starting points to tune.
