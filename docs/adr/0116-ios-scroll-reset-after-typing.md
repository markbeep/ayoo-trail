# 0116: iOS scroll reset after typing

Date: 2026-11-19. Migrated from docs/decisions.md (D80).

## Decision

iOS: once no text field has focus, or the visual viewport is back to full height, the page scrolls back to the top. Safari scrolls the page up to keep a focused field above the keyboard and doesn't always undo it, which left the sheet stranded above where the keyboard had been.

## Why

Owner: the sheet stayed shifted up after typing a distance.
