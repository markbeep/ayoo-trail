# 0012: Preferences are signed sliders, −100 … +100

Date: 2026-11-29. Source: owner. Replaces ADR 0142's multiplier fields for preferences.

## Decision

- Every preference is a slider. The middle is 0 (off), negative avoids the thing the row
  names, positive prefers it, and both sides mirror each other.
- Scale −100 … +100. The number is about how many times stronger: the row's key factor
  is `1 + |n|`, so +1 is ×2 and +100 is ×101. The slider is curved, with fine steps near
  0 and big ones near the ends.
- Gradient has two sliders, Uphill and Downhill, and Technical terrain has one, Harder
  grades. Each is signed (− avoids steep or hard, + seeks it), and its size is the
  strength. The separate Strength controls go, so uphill and downhill each get their own
  strength (new weight `slope_down`).
- Advanced: "Running a trail twice" is signed (default −4). The avoid-area slider runs only
  −100 … 0 (default −4), the prefer-area slider only 0 … +100 (default +1). Stem
  (metres) and overlap (%) become plain sliders.
- The API keeps exponent weights (ADR 0087). The client converts, so stored weights, defaults
  and old share links don't change.
- The query card's climb fields and the travel budget keep their drag-number fields.
  They aren't preferences.
- The design (centre-fill slider or sliding ruler) is chosen after a prototype of both
  (Q28).

## Why

Multipliers like ×0.01 … ×5 hid whether a setting prefers or avoids, and big strengths
were hard to reach.
