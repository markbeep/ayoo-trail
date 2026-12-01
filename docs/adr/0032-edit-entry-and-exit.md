# 0032: Edit entry and exit

Date: 2026-12-01. Source: owner (impeccable recommendation accepted). Refines ADR 0011's "Done on the map".

## Decision

- The route card header has an Edit button (pencil + label) after the link button. In edit mode it
  becomes Done, inverted (ink fill, paper text), `aria-pressed`. The old link-button below the
  profile and the in-card hint are gone.
- In edit mode the map top shows an ink bar: "Editing <loop> · <hint>" and a Done button. It
  replaces the Done pill and is the only Done visible with the phone sheet at peek. It leaves the
  map tools column free on the right; on phones it sits below the brand and attribution.
- Esc exits edit mode, unless focus is in a form field or a map menu is open.
