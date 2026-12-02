# 0119: Vias at the cheapest nearby node

Date: 2026-11-19. Migrated from docs/decisions.md (D83).

## Decision

Q26 steps 1 and 4 (ADR 0118). Each via goes to the region node within r/3 of its seed point whose cheapest way out from the start and back (the ADR 0106 trees, now with path lengths) costs least per meter under the user's weights; a peak or viewpoint there wins if within 10 % of that. Loops rank by `preference` (best weighted factor product the weights and grade limit allow ÷ the loop's mean, 1 = ideal) at 1.0 against distance and climb error, instead of 0.2 × the default-weight score. The displayed score is not used for ranking: at unit weight (ADR 0109) it is too flat (Wattwil loops with 7 % and 44 % forest score 91 and 94 on the forest bar). 15 km, mean of the six loops, Off → Normal → Above all: built-up km Wattwil 5.5 → 4.9 → 2.9, Bichelsee 2.1 → 1.4 → 0.1, Zürich 7.7 → 5.9 → 6.5; paved km falls at all three; forest barely moves (Wattwil 24 → 25 → 24 %), with or without a climb goal. Generation 0.04 s (Wattwil, Bichelsee) to 0.3 s (Zürich), release.

## Why

Owner chose "1 + 4, then 3"; step 3 pending measurements.
