# Phase 2 review

- Date: 2026-12-05.
- Diff base: tag `phase-1` (737f67c) to HEAD (3d9adba, T-253). The range also holds T-301 and T-302 (Phase 3); `core/src/query` was not reviewed here.
- Baseline: `cargo xtask check` passes. Only `cargo deny` warnings.
- Method: spec sections cited by the Phase 2 tasks, a code read of the diff (not line by line over all 68,000 added lines), and a probe program outside the repository that drives `archviz_cli` and `archviz_export` with overflow checks on.
- Nothing was fixed.

| Rank | Count | IDs |
| --- | --- | --- |
| Critical | 1 | C-1 |
| High | 4 | H-1 to H-4 |
| Medium | 9 | M-1 to M-9 |

"Reproduced" means the probe showed it. "Code read" means it was found in the source and not run.

## Critical

### C-1 A failed log write permanently corrupts the project

- Where: `crates/cli/src/lib.rs:323-325` (`commit_to`), `crates/cli/src/store.rs:191-209` (`Project::append`). The app commits through the same path (`crates/app/src/session.rs:194`).
- Spec: 8.4 (the log is the record; a transaction is atomic), 3.1.
- Repro (reproduced): open a project in a long-lived `Project`. Commit once. Make `log.jsonl` read-only and commit again: the call returns `IO`, but the in-memory version has advanced from 1 to 2. Make the file writable and commit a third time: it succeeds and is written with sequence 3. Close and reopen: `CorruptProject: log.jsonl: expected log sequence 2, found 3`.
- Cause: `commit` changes `project.history` before `append` runs, and nothing rolls it back when `append` fails.
- Impact: any passing write failure (disk full, a sync or antivirus lock) while the app is open is enough. The user is told that one commit failed, sees its change on screen, keeps working, and every later commit appears to succeed. The project then does not open at all. Recovery means editing the log by hand.
- Missing test: an append failure leaves the history unchanged, and the project reopens after later commits.

## High

### H-1 Random ids decide which of two disagreeing measurements moves the walls

- Where: `crates/core/src/solver.rs:945-946` (order is authority, then constraint UUID), `:1137-1138` (the later one is demoted), `:179-181` (`apply_to` stores the demotion). App ids are random: `crates/app/src/session.rs:183-186`.
- Spec: 7.5, 7.3 (results must not depend on insertion order), P2, CLAUDE.md (same input gives byte-identical output).
- Repro (reproduced): a room with a Measured 20'-0" width. Add a second Measured dimension of 20'-0 1/8" between the same nodes. Over eight runs that differ only in ids, the second became Reference and the width stayed 240 in three times; five times the **new** one drove, the **old committed** one was demoted, and the width became 240.125 in. The DXF label changed with it.
- In every run the proposal's `consequences` was empty and there were no conflicts, ambiguities or violations. So `Review::asks()` (`crates/app/src/review.rs:725-780`) finds nothing to ask, and with `auto_commit_unambiguous` on, the move commits without review. With it off, the status change and node move appear only as raw diff lines.
- Impact: the same user actions give different geometry in different sessions, and adding a check measurement can move a wall that was already dimensioned.
- Missing test: the same commands with different ids give the same geometry; a newer Measured dimension never displaces an older one (or, if it may, the proposal says so).

### H-2 The residual of a demoted measurement is never shown

- Where: `crates/app/src/review.rs:410-588` (never reads `constraint_status`), `crates/app/src/dimension_layout.rs:180-190` (a Reference dimension shows only the computed value, in parentheses), `crates/export/src/dxf.rs:326` (only Driving dimensions are exported).
- Spec: 7.5 ("becomes a Reference constraint and the residual is shown"), 7.2 ("shows the computed value and residual"), 13.2.
- Code read: the core computes `residual` in `ConstraintReport`; no app, export or echo code displays it for a Reference or demoted constraint. The only "residual" in the app is the underlay's. The typed value of the demoted dimension also disappears from the plan.
- Impact: a disagreement between two field measurements, which is the thing 7.5 exists to surface, is silently absorbed.
- Missing test: an app test that adds a disagreeing Measured dimension and finds the residual in the review and on the plan or selection panel.

### H-3 Large but valid input panics the core and the DXF writer

- Where: `crates/core/src/space.rs:150` (`twice_signed_area`, unchecked `i128` sum), `crates/export/src/dxf.rs:570` (`height + height / 5`). The same unchecked sum pattern is at `crates/core/src/space.rs:192` and `crates/core/src/geometry.rs:371` (code read, not reproduced).
- Spec: CLAUDE.md hard rule (no panics on bad input; return Result).
- Repro (reproduced):
  - `create_slab` or `create_roof` with an explicit rectangle at about ±`i64::MAX` nm: `attempt to add with overflow` in `propose`.
  - `create_slab` with an explicit rectangle of half-size 15,000,000,000 ft: the command **commits**, then `write_dxf` panics on that document every time.
- Note: the other probes at extreme values returned errors correctly; wall coordinates are range-checked, explicit polygon points are not.
- Impact: absurd sizes, but reachable through the command API, which Phase 3 gives to an agent. Overflow checks are on in release, so these are panics, not wraps.
- Missing test: a proptest of explicit boundaries over the whole `i64` range, for `propose` and every export.

### H-4 The user cannot get a drawing or model out of the system

- Where: `crates/cli/src/lib.rs:271` (subcommands: no export). `crates/app` never calls `write_dxf` or `write_scene_package`. Only `cargo xtask slice` exports, and only the fixtures.
- Spec: 13.1 (DXF round trip for overlay in the client's CAD), P7 (a full manual path), 14.
- Impact: a non-expert can model the shop (T-208) but cannot produce the dimensioned DXF that section 14 calls the core client need. No Phase 2 task asks for it, and no later task in PLAN.md that I found adds an app or CLI export. This needs an owner decision, probably a new task.
- Missing test: export a project built in the app and compare with the fixture export.

## Medium

### M-1 A half turn writes an off-grid value marked user-stated

- Where: `crates/core/src/rotate.rs:229-248`.
- Spec: 5.3 (user-stated inputs lie on the 1/16 in grid), 6.4.
- Repro (reproduced): an item with a manufacturer-spec width of 1,000,000,000 nm (off the grid, which is allowed). Dimension its left edge at 3'-0" from the datum, then rotate two turns. The constraint value becomes 1,914,400,000 nm, off the grid, with `source: user_stated`.
- Impact: the document records a number the user never stated as something they did.
- Missing test: after any rotation, every user-stated value is on the grid or its source changes.

### M-2 Nonsensical values are accepted

All reproduced; each commits.

| Input | Where | Result |
| --- | --- | --- |
| `add_constraint`, Measured, `tolerance` -1 in | `crates/core/src/create.rs:225-232` | stored; a negative tolerance can never be met |
| `set_roof` `high_edge_height` -10'-0" | `crates/core/src/roof_edit.rs:76-90` | roof below its storey, low edge derived lower still; no violation |
| `set_roof` `low_edge_height` 20'-0" over a 10'-0" high edge | same | accepted; the roof rises against its stated slope direction |
| huge roof overhang or thickness, huge ceiling elevation | same, and `set_ceiling` | commits; GLB and/or Scene Package export then fail with "out of range" |
| `create_space` seed 1 nm off the grid | `crates/core/src/grid.rs:135` | accepted, although `set_space` checks its seed |

- Spec: 5.3, 6.5, 7.7.
- Missing test: refusals (or violations) for each row.

### M-3 Unbounded input and output

- Where: `crates/cli/src/host.rs:167-169` reads one line with no length limit and no timeout **before** the token check at `:175` (code read). Names have no length limit.
- Spec: 3.1, 9.6, 9.8.
- Reproduced: a 200,000-character space name commits and the response is 1.2 MB; an unknown command `kind` of 200,000 characters is echoed back in a 200 KB error.
- Note: CLI `query` bounds are deferred by DEC-9. The unauthenticated read and unbounded names are not covered by it.
- Missing test: an oversized request line is refused; error messages and names are bounded.

### M-4 Three of the four user-facing checks in 13.1 are missing

- Where: no code. 3D point-to-point measurement exists (T-206); `crates/app/src` has no 2D measurement.
- Spec: 13.1.
- Missing: 2D point-to-point measurement; a numeric diff report **after** every commit (only the pre-commit review, and nothing under auto-commit); user-defined assertions (core evaluates `MinClearance`, but the app cannot create one).
- No Phase 2 task asks for them. Needs an owner decision.

### M-5 Out-of-square handling (7.8) is not implemented and no task cites it

- Where: no code; `docs/PLAN.md` has no reference to 7.8.
- Spec: 7.8, and the first row of section 15's risks.
- Impact: diagonal field checks, the stated way to find an out-of-square existing building, cannot be entered, and the user is never warned that v1 idealized the geometry.

### M-6 Transcribed dimensions can commit without a separate confirmation

- Where: `crates/app/src/review.rs:777-780`; `asks()` at `:725-773` does not look at provenance.
- Spec: 6.6 ("MUST be confirmed by the user"), 9.4.
- Code read: with `auto_commit_unambiguous` on, a dimension marked "Transcribed from the underlay" commits like any other. Typing the value could be read as the confirmation; the owner should say which is meant.
- Missing test: a transcribed dimension under auto-commit.

### M-7 DEC-24 shipped without owner approval

- Where: `docs/DECISIONS.md:231`, still "proposed (awaiting owner approval)".
- Spec: CLAUDE.md (a deviation needs an approved entry). T-246 implemented it.

### M-8 New wall labels from a drawn run depend on random ids

- Where: `crates/app/src/join.rs:63-65` (walls taken in UUID order), `:171` (ties broken by that index), `:185-190` (split commands emitted in that order).
- Spec: P2, CLAUDE.md (sort before serializing; never depend on incidental order).
- Code read, not reproduced: a run that splits several walls can number the new halves differently in two identical sessions.
- Missing test: the same run on the same room built with different ids gives the same labels.

### M-9 genesis.json is not synced to disk

- Where: `crates/cli/src/store.rs:100` writes it with no `sync_data`; log appends are synced (`:202`).
- Spec: 8.4.
- Code read: a power loss soon after creating a project can leave synced commits with an empty genesis.

## Done-when and MUST coverage

Mapping was done from the 812 test names and spot reads, not by reading every assertion.

### Done-when lines with no automated test

| Task | Done-when part without a test | Evidence instead |
| --- | --- | --- |
| T-201b | "having hung before the fix" | PROGRESS.md (cdb stacks) |
| T-208 | a non-expert completes the shop slice | owner confirmation (before T-253 landed) |
| T-220 | 50 and 10 passing runs in a row | PROGRESS.md |
| T-221 | main.rs under 1,000 lines, no file over 2,500; same test names | none enforces it (today: 707 and 1,995) |
| T-239 | app tests under 180 s | PROGRESS.md (105 s); only the profile flags are tested |
| T-240 | no app test over 10 s | PROGRESS.md; nothing stops a regression |
| T-241 | release part under 116 s | PROGRESS.md |
| T-242 | cache restored, second run faster | CI run ids in PROGRESS.md; only the workflow step order is tested |
| T-244 | no xtask or cli test over 10 s | PROGRESS.md |

Every other Phase 2 Done-when line has a matching test. PROGRESS.md records that the T-225 tests were written after the code, with no mutation check.

### MUSTs in the cited sections

| MUST | Test | Gap |
| --- | --- | --- |
| 3.1 one writer | `concurrent_clients_cannot_corrupt_the_project` | write failure (C-1) |
| 3 core builds for wasm32 | `cargo xtask check` step | none |
| 5.2 echo parsed values | `dimension::tests::the_parser_echoes_or_refuses`, `units::tests::echo_on_grid_is_the_canonical_text` | none |
| 5.3 user-stated on the grid | `grid::tests` | M-1, M-2 |
| 6.2 name reference kinds | `echo::tests::a_reference_is_described_alone_as_the_echo_names_it` | none |
| 6.2 "room is 20 by 30" prompts for faces | **none** | no such input exists yet (agent, Phase 3); the app makes the user pick both references |
| 6.6 transcriptions confirmed | `underlay_ui` proposes Measured, Transcribed | **no test under auto-commit** (M-6) |
| 7.3 order independence | `solver::tests::shuffled_insertion_gives_identical_results` | **ids are held fixed** (H-1) |
| 7.4 provisional model; exports list Proposed | `params::tests`, `a_provisional_dxf_lists_its_proposed_items`, `a_provisional_glb_lists_its_proposed_items`, `lights_slots_bookmarks_and_proposed_items` | none |
| 7.5 demote and show residual | `solver::tests::measured_within_tolerance_becomes_reference` | **no test that the residual is shown** (H-2) |
| 7.7 validity checks | `validity::tests`, `validity::occurrence_tests` | extreme polygons (H-3) |
| 8.7 (b) consequences and alternatives | `edit::tests::case_b_chain_lists_consequences_and_alternatives` | none |
| 8.7 (c) ask which dimension | `review_ui::tests::choosing_a_candidate_commits_a_drag_that_8_7_c_makes_ambiguous` | none |

## Determinism experiments

| Experiment | Document, DXF, GLB, Scene Package |
| --- | --- |
| shop fixture replayed twice | identical |
| l-room fixture replayed twice | identical |
| shop and l-room with all `add_constraint` lines moved to the end and reversed | identical |
| Phase 2 command script (split, rooms, slab, openings, rotate, resize, roof, wall tops, underlay, delete, undo, redo) run twice | identical |
| same script: constraints in one transaction reversed | identical |
| same script: node creation order reversed | identical |
| same script: delete set reversed | identical |
| same script: `set_slab` space list reversed | identical |
| same script: wall-top commands reversed | identical |
| two disagreeing Measured dimensions, ids varied | **different geometry** (H-1) |

All the "identical" rows keep each command's idempotency key, so entity ids do not change.

## Scan results (step 4)

- Non-test `crates/core`: no `f32`, `f64`, `unsafe`, `HashMap`, `HashSet`, clock, randomness or I/O. No `unwrap`, `expect` or `panic`; the lints deny them. One `#[allow]` (`split.rs:72`).
- Non-test `cli`, `export`, `app`: two `unreachable!` (`app/src/gpu.rs:258`, `app/src/underlay.rs:127`). No `HashMap` or `HashSet`.
- Arithmetic: mostly checked or widened to `i128`. Widening is not enough for sums of products (H-3). Overflow checks are on in test and release, so a missed case panics rather than wraps.
- Map output: no unsorted map serialization found.
- Tool output: unbounded (M-3).

## Closure (2026-12-08)

Checked at HEAD 13ef6c9 (T-295). `cargo xtask check` passes. Closure is taken from the PROGRESS.md rows and the passing check, not from a second full audit.

| Finding | Closed by |
| --- | --- |
| C-1 | T-280 (two PROGRESS rows: stage/accept, then cutting an unsynced line off the log) |
| H-1 | T-281 (DEC-25, Q-106) |
| H-2 | T-282 |
| H-3 | T-283 |
| H-4 | T-284 |
| M-1 | T-285 |
| M-2 | T-286 |
| M-3 | T-287 |
| M-4 | T-288, T-289, T-290 |
| M-5 | T-291, T-292 (DEC-26, Q-108, Q-109) |
| M-6 | T-293 (DEC-27, Q-107) |
| M-7 | DEC-24 now reads "approved (owner, 2026-12-05)" |
| M-8 | T-294 |
| M-9 | T-295 |

Not changed by the fixes: the Done-when lines that rest on PROGRESS.md evidence (T-201b, T-208, T-220, T-221, T-239 to T-242, T-244) still have no automated test. They were listed as gaps, not findings, and no task was opened for them.

Open: the `phase-2` tag (PLAN.md section 11, step 4). Not created.
