# 0065: Engine, importer and route API round

Date: 2026-11-18. Migrated from docs/decisions.md (D29).

## Decision

Next implementation round: engine (plan tasks 1–5), real-data importer (tasks 6–8), `/api/health` + `/api/route` (task 11) and a dev-only client routing mode. No loop generation, no `/api/generate`, no cache yet. Lifts the ADR 0060 pause for these tasks only.

## Why

Owner: "implement the base engine and the basic metrics"; scope chosen as M1 + M2 + route API + client hookup.
