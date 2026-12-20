# 0157: The map menu stays on screen

Date: 2026-12-20. Refines ADR 0082.

Numbered 0157 because 0154–0156 are taken on `feature/i-m-working-on-a-tra-6e95a1`.

## Decision

The map menu opens beside the pressed point where it fits, on the other side of the point where that fits, and otherwise slides back inside the screen. Its position comes from its measured size, not from fixed numbers. A menu taller than the screen scrolls inside itself. On touch screens every row is at least 40 px tall. The Street View entry's subtitle is one line: "Photos on Google Maps" (builder's wording).

Not chosen: always sliding and never flipping (the menu would cover the pressed point near an edge, on desktop too), and a full-width action bar at the bottom on phones (a new layout that has to share the screen with the sheet).

## Why

Owner, 2026-12-20: "if you hold the right click on mobile, it causes the action menu to be cropped and be placed outside of the screen", then chose this option.

Measured on `feature/i-m-working-on-a-tra-6e95a1` with the Street View and Komoot entries, in a phone-sized headless Chromium: the menu only flipped, so on screens narrower than 480 px neither side had room and it lost up to 92 px on the left at 16–29 % of the pressable points; with nine rows on a 360×640 screen it also lost up to 76 px at the top; on a 390 px tall screen it was cropped at 74–95 % of the points.
