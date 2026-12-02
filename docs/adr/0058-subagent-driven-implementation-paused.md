# 0058: Subagent-driven implementation, paused

Date: 2026-11-16. Migrated from docs/decisions.md (D22).
Partly lifted by ADR 0060.

## Decision

When implementation starts it runs subagent-driven: a fresh implementer per task, a fresh reviewer before the next, whole-branch review at the end. **Paused before execution by the owner; the project is still in design iteration**.

## Why

Owner; graph/cost interfaces are load-bearing and mistakes compound.
