# 0159: Sun shade overlay shows the last sun, computed in the browser

Date: 2026-12-28.

## Decision

- A **Sun shade** map overlay with a date field under its switch, default today.
- Its colours show, for every spot, the clock time of the last direct sun on that date, with terrain as the only thing that blocks the sun.
- It is computed in the browser from the Mapterhorn terrain tiles the map already loads. No server data, no import step.
- With the overlay on, clicking the map shows the exact first and last sun for that spot ("Sun 09:40–15:10"). Built as a second step, after the overlay.
- It serves three uses alike: finding ground that is still in the sun, finding shade, and knowing when a place falls into shade.

Not chosen:

- Shade at one chosen time with a time slider: easy to read, but the answer has to be found by dragging.
- Hours of sun per spot: shows where it is sunny, hides when.
- A skyline file built by the 360° view import (ADR 0136) and drawn by the server: instant tiles for any date, but about 2.2 GB of new data for CH, DE and HU at 24 directions, a re-import, and 100 m cells.
- The ShadeMap library: needs an API key, is closed source, and has no last-sun mode.
- Pointing the relief shading at the sun: it darkens slopes facing away but casts no shadow across a valley.

## Builder's calls (inferences, to confirm)

- Ground that keeps the sun until about the flat-horizon sunset stays clear, so flat country is not coloured.
- Ground with no sun all day gets its own neutral colour.
- A small colour scale with clock times sits under the date field.
- Times are Central European clock time everywhere (all three countries use it).
- The date is not stored: every visit starts at today.
- Shade from trees, buildings and clouds is not shown.
- Details in `docs/superpowers/specs/2026-12-28-sun-shade-overlay-design.md`.

## Why

Owner, 2026-12-28: "add a sun shade map layer. When the layer is selected, allow a date to be selected (default today). I want to somehow show when the sun goes down and there is shade for every spot, using some sort of colored overlay." Then chose "Last sun" for the colours, "In the browser" for the computation, and "All of these" for the purpose. Approved the design the same day, with the popup line "as a second step".
