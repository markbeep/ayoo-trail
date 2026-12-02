# 0153: Decision log migrated into ADR files

Date: 2026-12-02. Source: owner, 2026-12-02: "docs/decisions.md … should be ADRs
and also migrated over"; "dont rename the old ADRs, place the old decisions after
the current ADRs".

## Decision

The closed log `docs/decisions.md` is deleted. Each of its entries D1–D116 is
now ADR file `D<n> + 36`: D1 is ADR 0037, D116 is ADR 0152. They come after the
existing ADRs 0001–0036, which keep their numbers. Every `D<n>` reference in code
and docs now reads `ADR <n + 36>`. Each migrated file names its old D number on
its Date line, so commit messages that still cite D numbers can be traced.
"Superseded by" and "Refined by" lines were added where a later entry said so.
`docs/adr/` is the only decision record. Supersedes ADR 0001.

## Why

Two decision records split the history; the engineering skills read `docs/adr/`
only. Placing the old entries after the existing ADRs keeps every existing
`ADR NNNN` reference valid, at the cost of ADR numbers no longer following dates.
