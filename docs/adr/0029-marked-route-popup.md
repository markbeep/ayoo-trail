# 0029: Marked-route popup with official links

Date: 2026-12-01. Source: owner ("link to official if exists, otherwise to waymarkedtrails").

## Decision

- With "Marked trails" on, a plain map click lists the marked hiking routes within 8 px
  (Waymarked Trails API `list/by_area`, at most 6), each with its waymark symbol, operator and
  one link: the route's official page (`details/relation/<id>` `url`, from OSM `url`/`website`)
  when it has an http(s) one, else its Waymarked Trails page. Replaces the SchweizMobil popup
  (ADR 0028) in every country.
- The browser calls Waymarked Trails directly (CORS `*`), like the webcam lookup.

## Builder's calls (inferences, to confirm)

- Label: "ref · name", else either, else "from → to" from the route's tags, else "Unnamed route".
- A webcam under the click still wins; no popup when no route is there.
