# 0160: An overlay's options sit under its own switch

Date: 2026-12-29. Refines ADR 0159.

## Decision

In the layers card, the options of an overlay (Slope: full red at; Sun shade: date and scale; Travel time: origins) are drawn directly under that overlay's switch while it is on, not together below the overlay list.

## Why

Owner, 2026-12-29, asked whether the sun shade input clashes with the travel time input, then said "Yes do that" to this fix.

Checked in a headless Chromium with Slope, Sun shade and Travel time on: the three option blocks stacked below the list with nothing between them, and the sun shade note ("Clear … Colour …") sat right above the travel note ("Dark … Light …"), so it was unclear which layer each belonged to. Nothing overlapped and both inputs worked.
