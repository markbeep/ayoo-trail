# 0017: Switching into A→B starts at Direct

Date: 2026-11-30. Source: owner. Refines ADR 0014.

## Decision

Switching from round trip to A→B sets the distance to Direct once the direct distance is
known, whatever distance the round trip had. A share link keeps its own distance.

## Why

A round-trip distance (e.g. 21 km) carried into A→B could silently ask for a route several
times longer than the direct way.
