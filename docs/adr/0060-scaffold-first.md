# 0060: Scaffold first

Date: 2026-11-18. Migrated from docs/decisions.md (D24).
Partly lifted by ADR 0065.

## Decision

Implementation starts with the scaffold only: Rust `trail-server` (axum, `/api/health`, serves `web/dist`) and the Vite + Solid + MapLibre client with map navigation, Topo/Satellite base maps and route-line rendering from synthetic data. No routing algorithm yet. Partially lifts the ADR 0058 pause.

## Why

Owner: "Do not start working on the backend algorithm yet. I want to flesh out the basic design and project structure first".
