# 0054: Flat mmapped graph and plain A*

Date: 2026-11-16. Migrated from docs/decisions.md (D18).

## Decision

Offline import produces one flat mmap'd graph file. A single server binary serves the API and the static client. Routing is plain A*, no CH in v1. Overlay PMTiles come with the layer milestone.

## Why

Architecture proposal; revisit if generation latency is too high.
