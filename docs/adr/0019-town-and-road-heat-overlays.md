# 0019: Town and loud-road heat overlays from our own import

Date: 2026-11-30. Source: owner.

## Decision

- Two new map overlays, **Towns** and **Loud roads**, drawn as soft heatmaps
  ("pollution-like").
- Data comes from our import, not from the client's vector tiles, so the overlays show
  what the router's `urban` and `traffic` terms see. Towns use the settlement polygons of
  ADR 0113 (at least 1 ha). Roads use tertiary and busier roads.
- Motorways and trunk roads are not walkable and are not in the graph. The import keeps
  their lines anyway as noise-only data for this overlay. It needs a re-import.
- The server serves both as 256 px raster tiles, like the 360° view (ADR 0136).

## Builder's calls (inferences, to confirm)

- 100 m LV95 grids (like `view.bin`), written at import as `town.bin` and `roads.bin` next to `graph.bin`.
- Road weights: tertiary 0.3, secondary 0.6, primary 0.8, trunk and motorway 1.0. The
  glow reaches about 300 m around roads and about 500 m around towns. Starting points to tune.
