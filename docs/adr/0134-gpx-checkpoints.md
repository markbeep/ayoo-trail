# 0134: GPX checkpoints

Date: 2026-11-20. Migrated from docs/decisions.md (D98).

## Decision

GPX checkpoints: placed by hand on the selected loop ("Checkpoint here" in the map menu, snapped to its nearest track point), editable names (default `CPn`, ≤40 chars), renamed or removed from their own menu. Kept across loops in localStorage and in share links (`k=`). Exported as GPX `<wpt>` before `<trk>`, on the nearest track point (Suunto needs that, COROS reads `<wpt>` as checkpoints), in route order; checkpoints over 100 m from the exported loop are left out.

## Why

Owner, 2026-11-20: "allow adding checkpoints on the route, which will then also be exported and … parsed by coros as Checkpoints"; chose manual only, editable names, in share links.
