# 0151: Readable collapsible settings

Date: 2026-11-24. Migrated from docs/decisions.md (D115).
Refined by ADR 0008.

## Decision

Settings made readable. The card is collapsed by default ("Settings · What loops prefer and avoid", with a count of changed values) and opens into five collapsible groups (Ground, Hills, Technical, Climb, Loop shape), each with a one-line subtitle and an "n changed" badge. Rows are two lines (name plus what it acts on in words, e.g. "Asphalt · Paved roads and paths") with the value and its avoid/prefer word on the right; the column-header row and the "acts on" column go; rows are 56 px tall. A one-line intro explains the × values. Phone typing: the scrub field focuses inside the tap (iOS opens the keyboard only then), with a decimal keypad and 16 px text (no zoom); the tap's follow-up mouse events are suppressed, as they had landed on the moved sheet and closed the field; the focused field is scrolled to the top of the full sheet, with extra room below so even the last row gets above the keyboard. Refines ADR 0141, 0143, ADR 0150.

## Why

Owner, 2026-11-24: "extremely confusing and unclear … Collapse the settings and give them a lot more space … add a subtitle"; "entering anything below the keyboard doesnt allow you to see what you're editing".
