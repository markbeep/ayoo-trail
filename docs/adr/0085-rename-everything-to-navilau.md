# 0085: Rename everything to navilau

Date: 2026-11-19. Migrated from docs/decisions.md (D49).
Superseded by ADR 0101.

## Decision

Everything is renamed to navilau, superseding ADR 0084's exceptions: crate and library `navilau`, binaries `navilau-server` and `navilau-import`, localStorage key `navilau:v1`, and the repo folder. The graph file magic `TRGR` stays, because it is a format id and changing it would invalidate built graphs.

## Why

Owner: "nothing has even been published yet… you can rename everything".
