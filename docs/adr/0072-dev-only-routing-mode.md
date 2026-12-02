# 0072: Dev-only routing mode

Date: 2026-11-18. Migrated from docs/decisions.md (D36).

## Decision

The client gets a dev-only routing mode behind `?dev=route` (click waypoints → `POST /api/route`) for checking the cost model on real data. Not a product entry point; ADR 0049 stands.

## Why

Owner chose "Server + client hookup".
