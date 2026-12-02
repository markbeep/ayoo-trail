# 0131: Shorter share links

Date: 2026-11-20. Migrated from docs/decisions.md (D95).

## Decision

Share links fixed and shortened. `openShared` `flush()`es after applying the link: Solid 2.0 batches signal writes, so `findRoutes()` had read the stored start instead of the shared one. The hash is plain `k=v` pairs instead of URL-encoded JSON (~400 → ~90 chars): `s=lat,lon&d=15&c=2070&t=1&x=3&w=<10 weights in fixed order>&l=1&n=Name`, plus `z=` and `p=` as `;`-separated points when present. New weights are appended to `w=`; missing ones decode to their defaults. No start name: the start shows as coordinates. The link is opened from a microtask after mount (2.0 forbids `flush()` inside `onSettled`) and again on `hashchange`, so pasting it into an open tab works too. Supersedes the ADR 0127 format.

## Why

Owner, 2026-11-20: "the share link doesnt work. try to shorten it"; "the start location can also be skipped from the url".
