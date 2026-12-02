# 0067: Infer missing tags from highway type

Date: 2026-11-18. Migrated from docs/decisions.md (D31).

## Decision

Missing tags are inferred from the highway type: highway class stored per edge; surface inferred for roads (asphalt) and tracks (`tracktype`), paths stay unknown; the missing-`sac_scale` penalty applies only to `path`/`bridleway`. Inferred values are flagged. No road-class/traffic factor yet (Q24).

## Why

Owner, after untagged village roads were shown to cost the same as untagged forest paths.
