# 0144: Clear all resets everything

Date: 2026-11-22. Migrated from docs/decisions.md (D108).

## Decision

"Clear all" resets everything so only distance drives the route: all × to 1, hills and technical neutral, climb target off (new "no climb goal" state), all map areas removed, hardest trail back to T3. Builder's calls: the hardest trail goes to its default rather than T6, and the ADR 0145 penalties go back to their defaults rather than ×1.

## Why

Owner chose "Everything".
