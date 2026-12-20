# ayoo

A web app that generates trail-running routes: give it a start, a distance and
preference layers (views, surface, technicality, forest, away from towns,
quiet roads, avoid/prefer areas) and it returns scored, distinct routes, as
round-trip loops or A→B routes through ordered stops (ADR 0014). Quick defaults
for casual use, many more controls for power users. Covers Switzerland, Germany
and Hungary as one continuous map in H3 cells (ADR 0023).

## Why

The owner plans runs in a manual chain of tools: relief maps to find hills, SBB
for travel time (≤ ~1 h each way), TrailRouter to generate a loop, gpx.studio and
satellite imagery to check the trails exist, swisstopo to verify the official
network, webcams for conditions, then the watch. Typical run: ~15 km, ~1000 m
climb, round trip, nature over city. ayoo collapses that chain into one screen,
with the verification data inline. So:

- Trail existence and official-network membership are quality requirements,
  not cosmetic layers. Views matter, but after terrain and trail quality.
- **Fast**: a few options, routes in well under a second. **Deep**: full
  control for power users. **Extensible**: layers are pluggable and may sit
  behind tiers later.
- Personal deployment: no accounts, no billing. Heavy computation runs on the
  server; the client (SolidJS + MapLibre) stays light.

Prior art: TrailRouter (loops, diverse alternatives), bikerouter/BRouter (cost
profiles), gpx.studio (dragging), Chronotrains (travel time), the owner's
[zill](https://github.com/markbeep/zill) (reference only, ADR 0046).

## Layout

- `src/` — Rust crate (`trail-calc`, lib `trail_calc`). Graph and cell format
  are documented in `src/graph.rs` and `src/cellfile.rs`, the API in `src/server.rs`.
- `web/` — Vite + Solid + MapLibre client. Routes come from `/api/generate`
  (`web/src/state.ts`); the layer registry is in `web/src/map/basemaps.ts`.
- `examples/` — timing binaries over `data/cells` (`prof`, `assemble_prof`), not tests.
- `PRODUCT.md`, `DESIGN.md`, `.impeccable/` — impeccable design context. The surface
  brief `.impeccable/surfaces/web-src-app-tsx.md` is the visual direction contract.
- `just dev` (server + Vite), `just web`, `just check`, `just smoke`.

## Docs

| File | Read when |
|------|-----------|
| `docs/adr/` | Working in an area: its decisions, one file each (`NNNN-slug.md`). The only decision record. |
| `docs/open-questions.md` | Something is undecided: open questions for the owner. |
| `docs/layers.md` | Touching a data source: sources, licenses, how each layer is built. |
| `docs/adding-a-country.md` | Adding a country or re-importing after a format change. |
| `docs/research/` | Choosing a data source: research notes with sources, one file per question. Not decisions. |
| `docs/agents/` | Using the engineering skills (issue tracker, labels, domain docs). |
| `docs/superpowers/` | Tracing why something was built a certain way: past plans and specs, historical. |

## Working rules

- Version control is **jj**. Use only jj commands: `jj status`, `jj diff`,
  `jj log`, `jj commit -m "..."`, `jj bookmark set`.
- Work in small steps: failing test, implement, pass, `jj commit`. Do not skip
  the test step or widen a step's scope.
- Ask the owner about product scope, UX and data sources rather than choosing:
  put the question in `docs/open-questions.md` and ask it. Technical
  implementation choices may be proposed as a default with the reason.
- Record every settled decision as a new ADR in `docs/adr/` in the same turn
  (next number = highest + 1), and remove its question from the open list.
  ADR 0037–0152 are the old D1–D116 (ADR 0153).
- Mark inferences as inferences; never present a guess as a requirement.

## Agent skills

### Issue tracker

GitHub Issues on `markbeep/ayoo-trail`, via the `gh` CLI. See `docs/agents/issue-tracker.md`.

### Triage labels

The default five: `needs-triage`, `needs-info`, `ready-for-agent`, `ready-for-human`, `wontfix`. See `docs/agents/triage-labels.md`.

### Domain docs

Single-context: root `GLOSSARY.md` plus `docs/adr/`. See `docs/agents/domain.md`.
