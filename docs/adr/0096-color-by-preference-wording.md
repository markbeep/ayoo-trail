# 0096: Color by preference wording

Date: 2026-11-19. Migrated from docs/decisions.md (D60).

## Decision

The cost view speaks preference, not cost: the switch is "Colour by preference", the legend runs "Preferred … Avoided" with no numeric stops, and the caption explains that red marks where the loop had to compromise. Hovering gives the stretch in words (preferred, good, fine, avoided, strongly avoided) and its cost as a multiple of this loop's best stretch, instead of a raw cost per metre against the 0.63 reference. Refines ADR 0090.

## Why

Owner: "This doesnt tell me anything… I also am not told if cheap or costly is bad/good".
