# 0009: swisstopo check has three modes; marking gaps is the default

Date: 2026-11-29. Source: owner. Refines ADR 0007.

## Decision

The "swisstopo paths only" switch becomes a three-way choice in the Marked trails panel:

- **swisstopo only**: routing uses only ways with `IN_TLM`. This was the old "on" (ADR 0007).
- **OSM, mark gaps** (default): routing uses every OSM way. The selected loop is drawn
  blue where its way is on swisstopo and red where it is not.
- **OSM only**: routing as in the middle mode, drawn as a plain loop.

- Stretches outside CH and FL have no swisstopo data, so they are red in the middle mode
  (owner: "red like the rest").
- The blue/red colouring and "Color by preference" can't both show. Picking the middle mode
  turns cost colouring off. Turning cost colouring on while in the middle mode moves the
  choice to OSM only. From swisstopo only it stays (owner), since nothing clashes there.
- Moving between the two OSM modes doesn't regenerate, because routing is the same.
- Share links: no `v` still means swisstopo only, so old links keep their loop, and `v=0`
  means OSM routing. A link with `v=0` opens in the default "mark gaps" mode. Builder's
  call: which OSM view is shown is a display choice, not part of the loop.
- Defaults and Clear all set the middle mode.

## Why

The owner wants OSM's fuller network by default, but still wants to see where a loop
leaves swisstopo's more current map (the Ebnat-Kappel case in ADR 0007).
