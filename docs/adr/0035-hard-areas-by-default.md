# 0035: Hard areas by default

Date: 2026-12-01. Source: owner.

## Decision

- The map context menu's default area actions are "Must pass here" (prefer, hard) and
  "Must not pass here" (avoid, hard).
- "Must pass here" is disabled at 10 must-pass areas, with a note.
- Soft areas stay reachable through "Make soft" on an existing area.
- "Remove area" names the kind for hard areas: "Remove must-pass area" / "Remove
  must-not-pass area".

## Reason

- Hard areas are what users mean by "go through here" and "stay out of here"; soft
  areas are a tuning option.
