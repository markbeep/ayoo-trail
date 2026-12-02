# 0141: Phone keyboard handling

Date: 2026-11-22. Migrated from docs/decisions.md (D105).
Refined by ADR 0151.

## Decision

Phone keyboard, kept simple: focusing a text field (start search, custom distance) opens the sheet fully, instantly (animated, Safari scrolled the page while the field was still low and threw it off the top), which puts the field near the top of the screen, above the keyboard; leaving the field puts the sheet back where it was. Android shrinks the page for the keyboard (`interactive-widget=resizes-content` in the viewport meta), so the sheet sits on top of it; iOS ignores that, but a field near the top stays visible without Safari scrolling the page. A first try lifted the sheet by a JS-measured keyboard height (`visualViewport`); it fought the browsers' own handling and was dropped. The map credits also link the GitHub repo.

## Why

Owner, 2026-11-22: "the keyboard will just cover the panel"; then "its extremely jank … keep it simple and have it work correctly on ios/android"; "add a link to the github repo".
