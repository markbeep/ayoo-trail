# 0100: Deployment image

Date: 2026-11-19. Migrated from docs/decisions.md (D64).

## Decision

Deployment image as planned in ADR 0047/0053: the Rust server serves the built client from `/app/web` and the API from one process. Three stages (Node slim → Rust alpine/musl → distroless static nonroot), ~14 MB; the graph stays on a `/data` volume (the CH graph is ~490 MB and rebuilt separately). `docker-compose.yml` runs `navilau-import` first (skips when `/data/graph.bin` exists, else builds `REGION` from `data/raw`) and then the server on :8080 with the data mounted read-only. The server now also shuts down gracefully on SIGTERM (136 ms). There is no fixture-based demo import, unlike plan task 15: the importer reads `data/raw`.

## Why

Owner asked for a lightweight deployment image.
