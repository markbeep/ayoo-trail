# Sun shade overlay: design

Date: 2026-12-28. Decision: ADR 0159. Status: approved by the owner, 2026-12-28.

## Intent

When planning a run, see for every spot when the mountains take the sun away on a given date. Uses, all equal (owner): find ground still in the sun, find shade on hot days, finish before a place falls into shade.

## What exists today

- Overlays are listed in `web/src/map/basemaps.ts` (`OVERLAYS`) and switched in `web/src/components/LayersCard.tsx`. Slope and Travel time show a control under their switch.
- The Slope overlay (ADR 0020) is the model: `web/src/map/slope.ts` holds pure functions, and `web/src/map/controller.ts` wires them to a MapLibre `slope://` protocol that fetches a Mapterhorn terrarium tile (512 px), falls back to a coarser tile where the fine one is missing, and returns a PNG. Its setting changes the tile URL (`setTiles`), which makes MapLibre redraw.
- Nothing in the app computes the sun's position or cast shadows.

## Goals

- A **Sun shade** overlay, off by default, on any base map.
- A date field under its switch, default today. Changing it redraws the overlay.
- Colour = clock time of the last direct sun at that spot on that date.
- Works wherever the terrain tiles exist (CH, DE, HU and beyond), with no server change.
- The map stays responsive while tiles are computed.

## Non-goals

- A time slider, hours of sun, first sun in the morning as a colour (the popup line gives first sun for one spot).
- Shade from trees, buildings or clouds.
- A routing weight ("prefer sun"). The browser computation cannot feed the router; that would need the server skyline file of ADR 0159's rejected option.
- Storing the date between visits.

## Anti-goal

Colours that cannot be read as times. The overlay needs a scale with clock times next to it, or it is decoration.

## Approaches

- **A. In the browser from terrain tiles (chosen by the owner).** No server data, works everywhere, same shape as Slope. Costs roughly 0.5–1 s per tile (estimate, to measure) and only sees terrain within one tile width.
- **B. Skyline file on the server.** Instant for any date and usable for routing later, but about 2.2 GB of new data, a re-import and 100 m cells.
- **C. ShadeMap library.** Least code, but an API key, closed source and no last-sun mode.

## How it works

### What the user sees

```
Overlays
  [▒] Sun shade                    (on)
      Last sun on  [ 2026-12-28 ]
      ░░▒▒▓▓██  no sun
      16:40 … 13:00 … 09:00
```

- Clear: the sun stays until about the flat-horizon sunset (within 20 min, builder's call).
- A colour ramp for earlier last-sun times, lightest for late, darkest for early. Steps of the ramp are visible bands, since times are computed in 10 min steps.
- One neutral colour for spots with no direct sun all day.
- The scale's clock times are for the chosen date. Colours and exact stops are starting points to tune on the real map, as with Slope; they follow `DESIGN.md` and the surface brief.
- Below zoom 8 the overlay is not drawn.

### Computation (builder's calls)

- New pure module `web/src/map/shade.ts`, tested with `node --test` like `slope.test.ts`:
  - `sunPosition(date, lat, lon)` → azimuth and elevation. About 30 lines of standard solar formulas, no dependency.
  - `lastSun(elev, size, mPerPx, lat, lon, day)` → minutes after midnight (UTC) of the last sunlit step per pixel, with a value for "never".
  - a colour function and lookup table, like `slopeColor` and `slopeLut`.
- Shadow test: for one sun direction, walk the grid along lines parallel to the sun, away from it, keeping the running maximum of `height + distance × tan(sun elevation)`. A pixel is shaded when that maximum, taken over the pixels nearer the sun, exceeds its own value. That is one pass over the grid per sun direction.
- Per tile: the tile and its 8 neighbours at the same zoom form one 1536 px grid. Step the sun through the day in 10 min steps (51 steps in late December, 96 in June at 47°N) and record the last step at which each pixel of the centre tile is lit.
- Source zoom 8 to 10. A zoom-10 tile is about 27 km wide at 52 m per pixel, so terrain up to at least 27 km away is seen. MapLibre stretches the tiles at higher zooms.
- The sun's position is taken once per tile and step, at the tile centre.
- The heavy loop runs in a Web Worker. Decoded elevation tiles are cached there, so a date change does not fetch them again.
- A `shade://{z}/{x}/{y}?date=YYYY-MM-DD` protocol in `controller.ts`, next to `slope://`. Tile fetch, decode and the coarser-tile fallback are shared with Slope rather than copied.
- Clock times are shown in `Europe/Zurich` time through `Intl.DateTimeFormat`, which also handles summer time.

### Known limits (to state in `docs/layers.md`)

- Terrain further away than one tile width is not seen. With a 2.5 km high range 27 km away this matters only while the sun is below about 5°, the last 40 min of a winter day.
- Earth curvature and refraction are ignored (about 50 m at 27 km).
- 52 m pixels: a narrow gorge or a single rock face is not resolved.
- A spot where the sun hides and comes back shows only its final time.
- At zoom 8 one sun position serves a tile about 107 km wide, a time error of up to 3 min.

## Changes

| File | Change |
|---|---|
| `web/src/map/shade.ts`, `shade.test.ts` | new: sun position, last-sun grid, colours, tests |
| `web/src/map/shade.worker.ts` | new: runs `lastSun`, caches elevation tiles |
| `web/src/map/basemaps.ts` | `sunshade` in `OVERLAYS`, off by default |
| `web/src/map/controller.ts` | `shade://` protocol, source, `overlay-sunshade` layer, `setShadeDate` |
| `web/src/state.ts` | `shadeDate` signal, not stored |
| `web/src/components/LayersCard.tsx` | swatch, date field (native `<input type="date">`), scale |
| `docs/layers.md` | source, derivation, limits |

## Tests

- `sunPosition` against published values: Zurich at solar noon on both solstices, and a sunset azimuth.
- `lastSun` on synthetic grids: flat ground is lit until the last step everywhere; a ridge to the south-west makes the ground behind it lose the sun earlier, by the time the geometry gives; a pit surrounded by high walls gets "never".
- Colour function: clear near sunset, neutral for "never".
- By hand on the real map: a known deep valley in December (for example Lauterbrunnen) against its known sun hours.

## Left to the builder

- Ramp colours and band width, after seeing them on the map.
- Whether elevation tiles are decoded in the worker or on the main thread.
- First step is to measure the time per tile. If it is far above 1 s, fall back to 15 min steps or zoom 9 before anything more elaborate.

## Second step: popup line (owner, 2026-12-28)

After the overlay works, clicking the map with the overlay on also shows the exact times for that spot, for example "Sun 09:40–15:10": first and last direct sun on the chosen date, or "No direct sun". Builder's calls: the line appears only while the overlay is on, and comes from the same computation as the tiles.
