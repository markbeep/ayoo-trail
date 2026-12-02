# Docs and Project Cleanup Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** One decision record (`docs/adr/`, numbered by date), a short top level of docs, no stale or planned-but-unbuilt content, and examples that still run.

**Architecture:** D1–D116 become ADR files 0037–0152, after the existing ADRs 0001–0036, which keep their numbers; one regex pass rewrites every `D<n>` reference. `docs/brief.md` is summarized into `AGENTS.md`, its open questions move to `docs/open-questions.md`. `docs/design.md` is deleted; its two parts that no ADR records (file format, API) move next to the code.

**Tech Stack:** Markdown, a throwaway Python 3 script in the scratchpad, jj, `just check`.

**Spec:** Owner's request and answers, 2026-12-02:
- "clean up the project structure. are the examples in examples/ really examples or just tests? move them to tests/ if they are"
- "clean up the markdown files all over … docs/decisions.md … should be ADRs and also migrated over. Top level of docs should only contain important documents like on how to add a country"
- Numbering: "dont rename the old ADRs, place the old decisions after the current ADRs". Brief: "Summary into AGENTS.md". Other docs: "Keep the plans, remove the design (important parts are already in the brief if I'm not mistaken), update the stale layers. Remove future/planned, but not implemented things from all docs"

## Global Constraints

- jj only: `jj commit -m "..."`. No git commands.
- Never edit `.claude/`, `.impeccable/` (tool-owned) except the reference rewrite of task 2.
- ADR file name `docs/adr/NNNN-slug.md`, heading `# NNNN: Title`, then `Date: YYYY-MM-DD. Source: …`, `## Decision`, `## Why` (format of the existing ADRs).
- Numbering: `D<n>` → ADR `<n + 36>` (zero-padded to 4). ADRs 0001–0036 and every `ADR NNNN` reference to them stay unchanged. Next free number after this plan: 0154.
- US English (old D62 rule).
- Keep `docs/superpowers/` plans and specs (owner). They are historical: only the number rewrite touches them.
- Examples stay examples: both are timing binaries that print numbers, need `data/`, and assert nothing. Moving them to `tests/` would make `cargo test` fail on a machine without data.

## Review Focus

1. Off-by-36: `D30` must become `ADR 0066`, not `ADR 0030` (which is a different, existing decision).
2. Ranges and lists: `D106–D112`, `D48/D49`, `D90, D97` must map every number and read `ADR 0142–0148`, `ADR 0084/0085`, `ADR 0126, 0133`.
3. False `D<n>` hits that are not decisions (e.g. a hex or a `D3` in code). Review the rewrite diff, not just the greps.
4. Dead links after deletions: `decisions.md`, `brief.md`, `design.md`, `milestones.md` referenced from code comments or live docs.
5. "Built" claims that are wrong: an overlay or term listed in README or layers.md that the client no longer has (Towns overlay is gone, ADR 0033).

---

### Task 1: Make `examples/prof.rs` run on the cell map

`prof.rs` opens `data/ch/graph.bin`, which no longer exists since the cell map (ADR 0023). It compiles but panics at runtime.

**Files:** Modify `examples/prof.rs`.

- [ ] **Step 1:** Run `cargo run --release --example prof` → expected: panic opening `data/ch/graph.bin`.
- [ ] **Step 2:** Per place, build the graph with `trail_calc::assemble::assemble_around(Path::new("data/cells"), start, MARGIN * 0.5 * km * 1000.0)` (as `examples/assemble_prof.rs` does), outside the timed loop, then `g.main_component(Profile::default().access())`. Update the doc comment's command.
- [ ] **Step 3:** `KM=15 RAYON_NUM_THREADS=1 cargo run --release --example prof` → expected: 8 lines, each with ≥ 1 loop.
- [ ] **Step 4:** `jj commit -m "fix(examples): prof assembles from cells"`

### Task 2: Migrate D1–D116 into ADRs 0037–0152

**Files:** Create `docs/adr/0037-…` to `0152-…`, `docs/adr/0153-decision-log-migrated.md`. Delete `docs/decisions.md`. Modify every text file outside `node_modules/`, `target/`, `data/`, `.jj/`, `.git/` that references a decision.

- [ ] **Step 1: Slugs and titles.** One TSV row per D entry: `n<TAB>slug<TAB>Title` (slug kebab-case ≤ 5 words, title ≤ 8 words, in the style of the existing ADR titles). Draft via `deepseek_run` with the table as context, check with `jev_judge`, then read all 116 rows yourself. Save to the scratchpad.
- [ ] **Step 2: Write the migration script** (scratchpad, not committed). It:
  1. (No renames: ADRs 0001–0036 stay.)
  2. Writes each D entry as `docs/adr/<n+36>-<slug>.md`: `Date: <date>. Migrated from docs/decisions.md (D<n>).`, `## Decision` = decision column, `## Why` = why/source column. Table-cell text stays as written (`\|` unescaped).
  3. For every entry whose text says `Supersedes D<k>` / `Replaces … D<k>` / `Refines D<k>` / `Amends D<k>`, adds `Superseded by ADR <n+36>.` (or `Refined by` / `Amended by`) under the Date line of ADR k+36.
  4. Rewrites references in all files from the Files line, in one regex pass with a callback: `\bD(\d{1,3})\b` → `ADR %04d` of n + 36; then `ADR 0aaa–ADR 0bbb` → `ADR 0aaa–0bbb`, same for `/` and `, `. `ADR NNNN` references are not touched.
     - Leaves out `docs/decisions.md` (deleted) and git history (cannot change).
- [ ] **Step 3: Run it**, then `jj diff --stat` and read the full diff of `src/`, `web/src/`, `tests/` for false `D<n>` hits (Review Focus 3).
- [ ] **Step 4: Write ADR 0153** "Decision log migrated into ADR files": D<n> is ADR <n + 36> (D1 = 0037 … D116 = 0152), placed after the existing ADRs so none is renamed, `docs/decisions.md` deleted, the `(D<n>)` line in each migrated file maps old commit messages. Source: owner, 2026-12-02. Add `Superseded by ADR 0153.` to ADR 0001. Delete `docs/decisions.md`.
- [ ] **Step 5: Verify.**
  - `ls docs/adr | wc -l` → 153; numbers 0001–0153 with no gap; `jj diff --summary docs/adr` shows only additions plus the edits to ADR 0001 and to ADRs that cite D numbers.
  - `grep -rnE '\bD[0-9]{1,3}\b' --exclude-dir={node_modules,target,data,.jj,.git,.claude} .` → no decision references.
  - Resolver: every number in `ADR \d{4}` (incl. list tails) has a matching `docs/adr/NNNN-*.md` → 0 misses. Spot-check: `src/cost.rs:616` now cites ADR 0068 (was D32).
  - `just check` passes.
- [ ] **Step 6:** `jj commit -m "docs: decision log D1–D116 as ADRs 0037–0152 (ADR 0153)"`

### Task 3: Brief into AGENTS.md, delete design.md, fix links

**Files:** Modify `AGENTS.md`, `docs/agents/domain.md`, `docs/adding-a-country.md`, `PRODUCT.md`, `src/graph.rs`, `src/server.rs`, `web/src/routes/types.ts`. Create `docs/open-questions.md`. Delete `docs/brief.md`, `docs/design.md`, `.superpowers/` (stale ledger for the deleted milestones plan, pointing at the old repo path).

- [ ] **Step 1: AGENTS.md.** Drop "then `docs/brief.md`" and the milestones reference. Add a "Why" section ≤ 15 lines from the brief: one-liner, the owner's six-tool workflow condensed, observed defaults (~15 km, ~1000 m, round trip, ≤ 1 h travel), goals (fast, deep, extensible), product shape (web app, no accounts or billing, server-side compute), prior art in one line. Docs table: `docs/adr/`, `docs/open-questions.md`, `docs/layers.md`, `docs/adding-a-country.md`, `docs/agents/`, `docs/superpowers/` (historical plans and specs), `PRODUCT.md`, `DESIGN.md`. Working rules: open questions go to `docs/open-questions.md`; ADRs are the only decision record, next number = highest + 1. Domain docs line: no `decisions.md`.
- [ ] **Step 2: `docs/open-questions.md`:** the brief's open-questions table as is (Q5, Q10, Q25, Q27, Q30–Q33), with one line on how answered questions become ADRs. The brief's backlog is not moved: every built row is in README "What it routes by", every unbuilt row (elevation-profile matching, hikr photos) is planned work and goes (owner). Q27 stays as an open question.
- [ ] **Step 3: design.md.** Owner's assumption to correct at handoff: the brief does not hold the as-built design. Most of it is in ADRs (cost model, generation, frontend) or README (setup). Two parts are in no ADR and move next to the code: §7 (cell file and `Graph` format, section table, grade bands, snap index) into the module doc of `src/graph.rs`; §10 (API endpoints and `profile` shape) into the module doc of `src/server.rs`. Update both values against the code (weights are signed now, ADR 0012). Then delete `docs/design.md`. Repoint `web/src/routes/types.ts:1` to `src/server.rs`.
- [ ] **Step 4: Other links.** `docs/agents/domain.md`: drop the `decisions.md` bullet. `docs/adding-a-country.md`: open questions → `docs/open-questions.md`; `design.md §12` → README; "record numbers in `docs/milestones.md`" → "in the country's ADR". `PRODUCT.md`: replace the "Settled in `docs/design.md` §5–6" sentence with the facts it pointed at, and remove claims the code contradicts (e.g. Switzerland only).
- [ ] **Step 5: Verify.** `grep -rnE 'brief\.md|design\.md|decisions\.md|milestones\.md' --exclude-dir={node_modules,target,data,.jj,.git,.claude,superpowers} .` → only `DESIGN.md` mentions (the visual doc, which exists). `just check` passes.
- [ ] **Step 6:** `jj commit -m "docs: brief into AGENTS.md, open questions file, format and API docs beside the code"`

### Task 4: layers.md and README as built

**Files:** Modify `docs/layers.md`, `README.md`.

- [ ] **Step 1:** Check each layer against code (`web/src/map/basemaps.ts`, `src/cost.rs`, `src/view.rs`, `src/import/`). In `layers.md`: retitle the header as the as-built source reference (no "research note 2026-11-16", no v1/later status lines); remove planned sections (Elevation-profile matching, hikr/photos, SLF/snow license line); describe the view layer as built (scores baked into cells, ADR 0026), not the horizon-profile plan; precompute summary only for what the import builds.
- [ ] **Step 2:** README: remove "**Planned**"; overlay list matches `basemaps.ts` (no Towns, ADR 0033).
- [ ] **Step 3: Verify:** `grep -niE 'later|planned|future|v1' docs/layers.md README.md` → no planned-work hits. Every overlay name in README appears in `basemaps.ts`.
- [ ] **Step 4:** `jj commit -m "docs: layers and README describe what is built"`

### Task 5: GLOSSARY up to date

Use mattpocock-skills:domain-modeling. `GLOSSARY.md` stays at the root: `docs/agents/domain.md` and that skill read it there.

- [ ] **Step 1:** Check each term against code and its ADR (e.g. **Signed strength** factor `1 + |n|`, **Mark gaps** as default mode).
- [ ] **Step 2:** Add the core terms it lacks, each with `_Avoid_` where synonyms float in the code: **Loop**, **Via**, **Score**/**Preference**, **Climb goal**, **Cell**, **Avoid/prefer area** (soft vs hard).
- [ ] **Step 3:** `jj commit -m "docs: glossary core terms"`
