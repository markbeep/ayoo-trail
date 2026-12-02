# 0066: Slope from a per-edge grade histogram

Date: 2026-11-18. Migrated from docs/decisions.md (D30).

## Decision

Slope is costed from a per-edge grade histogram (share of length in 9 signed grade bands, DEM sampled every ~10 m), not from average gain/len. Replaces splitting edges at elevation extrema (design v4).

## Why

Owner, after the averaging flaw was shown (500 m flat + 500 m at 30 % averages to 15 %); `layers.md` and design §13 already assumed a histogram.
