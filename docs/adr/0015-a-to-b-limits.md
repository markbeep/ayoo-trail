# 0015: A→B limits, must-pass areas and stored stops

Date: 2026-11-30. Source: owner. Settles Q32–Q34; refines ADR 0014.

## Decision

- An A→B route has at most 8 stops (Q32).
- Must-pass areas also apply in A→B mode: each joins the stop sequence where it adds the
  least distance (Q33).
- Stops are stored on this device and stay, hidden, when switching to round trip and back
  (Q34).
- A→B distances are capped at 80 km, like round trips. Presets above 80 km are not offered.

## Why

8 stops plus the start and up to 2 detour vias stay under `/api/route`'s 20 waypoints.
