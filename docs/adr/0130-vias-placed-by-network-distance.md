# 0130: Vias placed by network distance

Date: 2026-11-20. Migrated from docs/decisions.md (D94).

## Decision

Q25 step 3: vias are placed by network distance. Among the nodes in a via's search circle, those whose shortest path from the start (the ADR 0106 tree) is within ±25 % of the wanted spoke length (`r · 1.3`) win, the cheapest per meter among them; if none is in the band, the cheapest overall as before. `examples/prof` on the CH graph, one thread, Wattwil, Bichelsee, Zürich HB and Geneva at 15 and 20 km, with and without a climb target (48 loops): total time 4202 → 3554 ms (−15 %), seed attempts 124 → 109, mean distance error 4.5 → 3.5 %, mean preference 0.411 → 0.404. Bands of ±15 % (3456 ms, 0.398) and ±40 % (3746 ms, 0.408) trade the same way; ±25 % kept. Loops change for everyone. Step 4 (bidirectional A*) stays open; step 5 (merging sidewalks) is not needed.

## Why

Owner, 2026-11-20: "try 3 to see how well it works, 5 is not required".
