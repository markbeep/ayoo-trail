# 0117: Hardest trail and technical preference

Date: 2026-11-19. Migrated from docs/decisions.md (D81).

## Decision

Technical terrain has three controls, like Hills: **Hardest trail** (T1–T6 notched slider, sent as `profile.max_sac`, default T3; a hard limit that was fixed and hidden before), **Technical trails** (`weights.technical`, −1 Avoid … 0 Don't mind … +1 Seek out, blending the ADR 0067 table `[1.0, 1.05, 1.15, 1.4]` for T1–T4+ with a flat row and its mirror `[1.4, 1.15, 1.05, 1.0]`; untagged stays 1.3 either way), and **Counts** (the exponent). Default −1 keeps loops and scores unchanged. The bar's ideal is the best grade the limit allows. Engelberg, 15 km, limit T4: Seek out moves the best loop from 4.2 km T1 / 3.8 km T2 to 1.2 km T1 / 6.0 km T2.

## Why

Owner: "what does it mean for more technical trails to count… have a way to limit the level"; chose "Limit + Avoid…Seek".
