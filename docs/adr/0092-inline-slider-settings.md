# 0092: Inline slider settings

Date: 2026-11-19. Migrated from docs/decisions.md (D56).
Superseded by ADR 0114.
Refined by ADR 0142.
Refined by ADR 0143.

## Decision

Settings UI is variant A, "inline sliders": each score bar's Adjust panel holds one continuous slider (Off … Normal notch … Above all; Hills has Uphills, Downhills and Counts), and the query card's "How hilly?" has Gentle/Hilly/Mountain/Max quick picks over a metre slider and a "Stick to it" slider. Keeps ADR 0063 explain-then-adjust. Rejected: a flickable climb ruler with named stops (B) and an all-sliders "Fine-tune" card (C). Mocks in `.impeccable/mocks/weights/`. Replaces the Q23 choice placeholders; the question wording stays under Q23.

## Why

Owner, impeccable variant round in the real app.
