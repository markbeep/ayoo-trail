# 0150: Kursbuch visual world

Date: 2026-11-22. Migrated from docs/decisions.md (D114).
Refined by ADR 0151.

## Decision

Visual world: Kursbuch, the Swiss printed timetable. A flush 400 px paper panel with ruled sections instead of floating cards; loops are timetable rows; settings sit in the same column rhythm with visible column rules; square corners; Archivo, self-hosted; ink for pressable things; signal red #d5281b only for the active loop and the primary action; stale state shown by a dashed rule. Replaces the ADR 0079 "Warm Consumer App" look. Direction contract in `.impeccable/surfaces/web-src-app-tsx.md`.

## Why

Owner picked Kursbuch on the impeccable decision page (the roll's assignment), after asking for less rounding, less padding and a denser, power-user UI.
