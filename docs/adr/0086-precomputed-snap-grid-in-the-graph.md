# 0086: Precomputed snap grid in the graph

Date: 2026-11-19. Migrated from docs/decisions.md (D50).

## Decision

Snapping uses a precomputed 250 m grid stored in `graph.bin` (format version 2: per-cell offsets plus one `u32` segment-start id per entry) instead of an R-tree built at server startup. Graphs from version 1 must be re-imported. Replaces the snap R-tree in ADR 0073.

## Why

Owner chose the smallest grid layout. Release startup on the CH graph was 24 s with the R-tree, over 4 min in a debug build.
