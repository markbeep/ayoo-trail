# 0010: Clear all also removes checkpoints and travel origins

Date: 2026-11-29. Source: owner. Extends ADR 0144.

## Decision

The preferences "Clear all" removes every map marker kept on this device: avoid and
prefer areas (as before), GPX checkpoints and travel-time origins. "Defaults" still
leaves all markers in place.

## Why

Markers persist across browser and tab restarts. On a phone, removing them one at a time
through the long-press menu is tedious.
