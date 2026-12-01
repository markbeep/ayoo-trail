# 0036: Editing settings cancels the first search

Date: 2026-12-01. Source: owner.

## Decision

- While the first search ("Find loops") runs, changing distance, climb or any other
  setting aborts it and returns to the idle query. There is no automatic restart; the
  user presses Find loops again.
- With loops shown, edits still refresh live after a short debounce.
- Programmatic distance changes (A to B direct snap, URL or share restore) never cancel.

## Reason

- Before, edits during the first search were ignored and the stale request ran on.
- The backend already stops when the client aborts: `CancelGuard` sets the cancel flag
  when the `generate_loops` future is dropped (covered by an existing test in
  `tests/api.rs`), so no server change.

## Rejected

- Restarting automatically after the edit: the owner chose cancel only.
