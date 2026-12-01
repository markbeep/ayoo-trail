# 0033: Drop the Towns overlay

Date: 2026-12-01. Source: owner.

## Decision

- The Towns overlay (`town`) is removed from the client: no entry in `OVERLAYS`, no
  `overlay-town` layer, no swatch in the Layers card.
- The server tile layer `/api/tiles/town` and `town.bin` stay. The "Away from towns"
  weight (`urban`) still uses them.
- A stored overlay list that still holds `town` is harmless: `setOverlay` finds no layer
  for it and the Layers card only lists `OVERLAYS`. Nothing is filtered at restore time.

## Reason

- Owner: the overlay is "fairly useless".

## Rejected

- Removing the server tile layer or `town.bin`: the "Away from towns" weight needs them.
