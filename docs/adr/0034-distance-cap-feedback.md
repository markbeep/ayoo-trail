# 0034: Distance cap feedback

Date: 2026-12-01. Source: owner.

## Decision

- In the custom distance field, a typed value above 80 km shows "Max 80 km" under the
  field at once, in the existing `qnote warn` style.
- On blur or Enter the value snaps to 80 and 80 is used. The note goes away.
- Values from the minimum up to 80 are applied as typed, with no note.

## Reason

- Before, a value above 80 was silently ignored: the field kept showing it while the
  distance stayed unchanged.

## Rejected

- Clamping on every keystroke: typing "95" would pass through 9 and fight the user.
