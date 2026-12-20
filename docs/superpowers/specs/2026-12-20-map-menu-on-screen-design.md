# Map menu stays on screen: design

Date: 2026-12-20. Decision: ADR 0157 (refines ADR 0082).

## Intent

A long-press on a phone opens the map menu partly off the screen at some places, so its rows cannot be read or tapped. The menu must be fully reachable wherever the map is pressed, on every screen size.

## What happens today

`web/src/components/MapMenu.tsx` puts the menu's corner at the pressed point and flips it left when the point is within 240 px of the right edge and up when within 290 px of the bottom (390 px on `feature/i-m-working-on-a-tra-6e95a1`, which adds two rows). It never moves the menu back inside. Measured on that branch in a phone-sized headless Chromium, at every 20 px point where the map can be pressed:

| Screen | Menu | Points cropped | How |
|---|---|---|---|
| 360×640 | 7 rows, 272 px | 29 % | left, up to 92 px, presses at x 120–222 |
| 360×640 | 9 rows, 352 px | 43 % | left as above, plus top up to 76 px at y 250–346 |
| 390×844 | 7 or 9 rows | 16 % | left, up to 52 px, presses at x 150–222 |
| 844×390 | 7 rows | 74 % | top, up to 256 px: always opens upward |
| 844×390 | 9 rows | 95 % | top, up to 336 px |

Rows are 34–40 px tall. The Street View subtitle wraps to two lines (56 px row).

## Goals

- The whole menu is inside the screen for every press, on every screen size.
- Where it already fits, it opens exactly where it does today (desktop right-click included).
- A menu taller than the screen can be scrolled to its first and last row.
- On touch screens every row is at least 40 px tall, the height the app uses for its other touch rows.

## Non-goals

- A different menu for phones (bottom bar or sheet).
- Changing which entries the menu has, or their order.
- Avoiding the sheet: the menu may cover it, as it does today.

## Anti-goal

The menu must not open under the finger so that lifting it could tap a row. It stays beside the pressed point whenever either side has room.

## Approaches

- **A. Flip, then slide (chosen by the owner).** Beside the point where it fits, on the other side where that fits, otherwise slid back inside. Uses the measured size. Desktop unchanged.
- **B. Always slide.** CSS only, but near the right or bottom edge the menu covers the pressed point, on desktop too.
- **C. Bottom action bar on phones.** Never crops and has bigger rows, but is a new layout that has to share the screen with the sheet.

Dropped earlier: panning the map to make room (a map move closes the menu), a positioning library (a dependency for a few lines), CSS anchor positioning (too new for phone browsers).

## Design

- One pure function decides the position from the pressed point, the menu's outer size and the area's size, one axis at a time.
- `MapMenu` measures itself (its box plus its 6 px margin) and the area it is positioned in, and sets `left`/`top`. It measures again when it is reopened at another point and when its size changes while open (the "Copied" state drops a subtitle).
- The margin is kept on every side, so a flipped menu sits 6 px before the point (today it overlaps the point by 6 px) and a slid menu keeps 6 px from the screen edge.
- The fixed 240 / 290 / 390 numbers and the CSS transform go.
- The menu's height is capped at the area's height minus the margin, and it scrolls inside when capped.
- `@media (pointer: coarse)`: rows at least 40 px.
- Street View subtitle: "Photos on Google Maps" (builder's wording), on the branch that has the entry.

## Left to the builder

Names inside `MapMenu`, and the order of the measuring calls, as long as the position is set before the first row is focused (focusing an off-screen element scrolls the page).
