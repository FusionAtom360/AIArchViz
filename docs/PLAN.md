# Implementation Plan for Claude Code

Nov 26, 2026 · @Joseph

Claude Code builds the System in six phases and 81 tasks, one task per session, with 14 human gates where only you can verify or decide.

## 1. How to use this plan

Each task fits one Claude Code session, ends with a green check and a commit, and is started with /task T-xxx in a fresh session. Work tasks in ID order unless a task says otherwise, and never start a task before every task it depends on appears in docs/PROGRESS.md.

1. Open a fresh Claude Code session in the repository root.
2. Run /task T-xxx (defined in section 3). Claude Code reads CLAUDE.md, the task entry and the specification sections the task cites.
3. Claude Code writes failing tests, implements, and runs cargo xtask check until it passes.
4. It commits as T-xxx: title, appends one line to docs/PROGRESS.md, pushes to origin, reports the evidence for each Done when line, and stops. It does not start the next task.
5. You review the diff and the evidence. At a human gate (section 4) you do the listed action and report back before the next task starts.
6. After the last task of a phase, run /review-phase N in a fresh session (section 12), triage the findings, and tag the repository phase-N.

Files Claude Code reads and writes:

| File | Purpose | Who edits it |
| --- | --- | --- |
| docs/SPEC.md | The design specification, exported from the first tab of this doc as Markdown. Source of truth. | You, when the spec changes. Claude Code never edits it. |
| docs/PLAN.md | This tab, exported as Markdown. | You |
| docs/PROGRESS.md | One line per finished task: ID, date, commit, notes. | Claude Code |
| docs/QUESTIONS.md | Blocking ambiguities with options and a recommendation. | Claude Code writes, you answer |
| docs/DECISIONS.md | Spike results and any approved deviation from the spec. | Claude Code drafts, you approve |
| docs/DEPENDENCIES.md | Every third-party dependency with license and reason. | Claude Code |

If the specification is ambiguous, contradictory or impossible, Claude Code stops, writes the question to docs/QUESTIONS.md, and waits. It never resolves a specification question by guessing.

## 2. Repository and toolchain

The repository is one Cargo workspace plus an Unreal project, licensed GPLv3 at the root and MIT inside ue/ArchVizBridge. Install these before task T-001 (gate G-1):

- Windows 11 x64 with Git.
- Rust stable, pinned in rust-toolchain.toml, with the targets x86\_64-pc-windows-msvc and wasm32-unknown-unknown.
- Visual Studio 2022 Build Tools with the C++ workload (needed by Rust and by Unreal).
- cargo-deny.
- Claude Code.
- Later, as the phases need them: Unreal Engine 5.8 from the Epic launcher (Phase 4), AutoCAD 2018 (gates G-3), Blender and FreeCAD (Phase 5, optional).

| Path | Spec component | Rules |
| --- | --- | --- |
| crates/core (archviz-core) | C1 | No I/O, no clock, no randomness, no f32 or f64, no unsafe. Integer and rational arithmetic only. Must build for wasm32. |
| crates/export | Export adapters | DXF, glTF and Scene Package writers. Floating point is allowed here and nowhere else except the UI. Depends on core. |
| crates/cli | C2 | Binary named archviz. JSON in, JSON out. |
| crates/mcp | C3 | MCP server over stdio. |
| crates/agent | C4 | Agent loop and provider adapters. |
| crates/app | C5 | egui app (eframe) and wgpu viewer. |
| crates/converters | C6 | Sandboxed runners for CAD, mesh and generator tools. |
| crates/eval | Evaluation harness | Case files and the runner for spec 9.7. |
| xtask | Tooling | cargo xtask check, golden, ue-build, package. |
| schemas | Contracts | JSON Schemas for the document, scene.json and every tool input. |
| fixtures | Test data | L-room, shop, golden files. |
| ue/ArchVizBridge | C7 | UE plugin, MIT, own LICENSE file. Shares no code with the crates. |
| ue/ArchVizHost | Host | UE 5.8 C++ project that hosts the plugin. |
| docs | Documents | The files in section 1. |

Dependency rule: every dependency must be GPLv3-compatible. The allowed license list in deny.toml is MIT, Apache-2.0, BSD-2-Clause, BSD-3-Clause, ISC, Zlib, CC0-1.0, Unicode-3.0, BSL-1.0, 0BSD (DEC-12) and MIT-0 (DEC-29), enforced by cargo-deny. Crates likely to be used, each to be license-checked before adoption: serde, serde\_json, uuid, thiserror, clap, proptest, insta, eframe and egui, wgpu, image, keyring, windows. Claude Code records every dependency in docs/DEPENDENCIES.md.

## 3. Working rules

Task T-002 commits the three files below verbatim. They are the only instructions Claude Code needs besides the task entry itself.

**3.1 CLAUDE.md**

```markdown
# CLAUDE.md

Project: parametric floor plan to Unreal Engine 5 visualization system.
Spec: docs/SPEC.md. Plan: docs/PLAN.md.
Priorities, in order: precision, predictability, ease of use, realism.

## Workflow
- Work on exactly one task ID per session. Before writing code, read the task in docs/PLAN.md and every spec section it cites.
- Write failing tests first, then implement, then run `cargo xtask check` until it passes.
- Commit as `T-xxx: title`, append one line to docs/PROGRESS.md, push to origin, and stop. Never start the next task.
- If the spec is ambiguous, contradictory or impossible, stop and write docs/QUESTIONS.md with options and a recommendation. Never guess.
- Never edit docs/SPEC.md. A deviation needs an entry in docs/DECISIONS.md approved by the owner.
- Do not add features, options or abstractions the task does not ask for.

## Hard rules
- crates/core: no I/O, no clock, no randomness, no f32 or f64, no unsafe, no panics on bad input (return Result).
- Lengths are i64 nanometers inside a Length type. Never pass raw integers for lengths.
- Same input gives byte-identical output. Use BTreeMap, sort before serializing, never depend on hash order.
- The agent never computes coordinates. Every displacement comes from deterministic code (spec P2).
- Every user-visible length is shown in feet-inches-fractions at 1/16 in; off-grid values get a leading ~.
- A new dependency goes in docs/DEPENDENCIES.md with license and reason, and `cargo deny check` must pass.
- crates and ue/ArchVizBridge share no code. The Scene Package is the only contract between them.
- A task without tests is not done. Unit tests sit beside code, proptest covers invariants, insta covers golden files.
- Never write secrets (API keys, tokens) to files, logs, commits or chat.

## Commands
- `cargo xtask check`: fmt, clippy with warnings denied, tests, wasm32 build of core, float lint, cargo deny.
- `cargo xtask golden`: regenerate golden files. Review every diff by hand before committing.
```

**3.2 .claude/commands/task.md**

```markdown
Implement task $ARGUMENTS from docs/PLAN.md.

1. Read CLAUDE.md, the task entry, and each spec section it cites in docs/SPEC.md. Confirm every dependency task appears in docs/PROGRESS.md.
2. State the files you will create or change and the tests you will write.
3. Write failing tests, implement, and run `cargo xtask check` until it is green.
4. For each line of the task's Done when, quote the command output that proves it.
5. Commit, append to docs/PROGRESS.md, push to origin, and stop. Report what changed, the evidence, and any open questions.

Stop and ask if: the spec is ambiguous, a dependency falls outside the license list, a test fails and you cannot explain why, or the task reaches a human gate.
```

**3.3 .claude/commands/review-phase.md**

```markdown
Review phase $ARGUMENTS as an adversarial reviewer with no stake in the code. Fix nothing.

1. Read the spec sections cited by the phase's tasks and the diff since the previous phase tag.
2. For every Done when line and every MUST in those sections, find the test that proves it. List each one that lacks a test.
3. Try to break determinism: run every export twice, and once with the command log in a different order where order should not matter. Compare bytes.
4. Search for floating point in crates/core, unwrap and panic paths, unchecked arithmetic, unsorted map output, and unbounded tool output.
5. Write findings to docs/REVIEW-$ARGUMENTS.md, ranked critical, high, medium, each with file and line.
```

## 4. Human gates

Fifteen points need something only you can do: a licensed program, hardware, a secret, or a judgment. Claude Code stops at each one and waits for your report.

| Gate | Before or after | You do | Report back |
| --- | --- | --- | --- |
| G-1 | Before T-001 | Create the repository and install the prerequisites in section 2. Export the first tab of this doc to docs/SPEC.md and this tab to docs/PLAN.md. | Repository path and confirmation |
| G-2 | Before T-121 | Provide the shop's dimensions from the paper plan: exterior outline, interior walls, openings, equipment list with footprints, the two new walls and the extension (roof high edge, slope, pitch or low-edge height). | A list or file, with every measurement you are unsure of marked and a tolerance estimate |
| G-3 | After T-118 | Open the exported DXF in AutoCAD 2018. | Checklist: opens without repair prompt; units read inches; a known wall dimension reads exactly; layers present; overlays on your own drawing with correct registration (S-7) |
| G-4 | After T-122 | Import the GLB into a UE 5.8 editor project by hand and walk the scene. | Fiducials correct (S-3); a known dimension measured in UE; screenshots |
| G-5 | After T-219 | Have a non-expert model a small plan in the app without your help. | Time taken and every point of confusion |
| G-6 | After T-305 | Review the evaluation cases. | Approved or corrected set |
| G-7 | Before T-306 | Store an OpenAI API key in Windows Credential Manager through the app and set a spending limit. | Confirmation only. Never paste the key into chat, files or commits. |
| G-8 | During T-402 | Run the ingest spike on the client-class machine (16 to 32 GB RAM, NVIDIA mid-range GPU). | Load times, frame rate, crashes |
| G-9 | Before T-503 | Provide one real STEP file of a machine and its manufacturer dimensions. | Files and source URL |
| G-10 | During T-505 | Run the mesh generator benchmark on an NVIDIA machine. | Timings, VRAM, quality notes |
| G-11 | During T-408 | Install on the client machine with the installer and have the client reproduce the first use case. | Acceptance notes and issues |
| G-12 | Before T-511 | Provide one material from your purchased library with its physical tile size and its license terms. The material counterpart of G-9. | Files, tile size and source |
| G-13 | After T-513 | Look at the textured materials in the packaged UE build. | Scale against a known dimension, visible seams, overall look; screenshots |
| G-14 | During T-515 | Run the material generator benchmark on an NVIDIA machine (can share a sitting with G-10), and provide a photo of a real surface in the shop with one known dimension. The material counterpart of G-10. | Timings, VRAM, quality notes, the photo and its dimension |
| G-15 | After T-304c (before T-305) | With the app open on a project, add the MCP server to Claude Code with the command in docs/MCP.md, run `/mcp`, and ask Claude Code to list the tools and call each one (Q-110 4 (b)). | Whether all 17 tools listed and answered, and what any call said |
| G-16 | After T-307b (before T-308) | Review the 60 added evaluation cases, as at G-6. | Approved or corrected set |
| G-17 | After T-517 | Look at imported equipment models in the packaged UE build. | Size against a known dimension, shading and textures, frame rate with many copies; screenshots |
| G-18 | After T-552 | In the app, look at the door and window symbols, swing arcs, barn-door track and garage strip on a plan with each door style, and change a hinge. | Hinge wording, arc direction against what you expect, conflict color, whether the markings are readable; screenshots |
| G-19 | After T-557 | Look at each window and door style, closed, in the packaged build. Run it with the default sky on (T-405b), so the room is lit and nothing is pitch black, and stand where the sun comes through a window. | Size against the opening, hardware, glass, light entering the room; screenshots |
| G-20 | After T-561 | Look at the can lights and fluorescent fixtures in the packaged build. First with the default sky on and the fixtures on, then with `-ArchVizNoSky` once you have seen the fixtures light the room (never judge a fixture in an unlit scene). | Fixture look, lens glow, light spread, frame rate with many fixtures; screenshots |
| G-21 | After T-562 | Cycle the color temperature of a room of can lights and of a fluorescent fixture with E and Shift+E, in a scene where the fixtures are the main light (sky on, but a package with no window or a night sun). | Whether the steps are distinguishable and the scope is clear; notes |
| G-22 | After T-565 | Move the sun in the packaged build with the T key, through day, dusk and below the horizon, with fixtures on so the room is never pitch black. | Whether the interaction feels right, range, and whether T-566 is wanted |
| G-23 | After T-573 | Pick materials and equipment with the new browser and popups. | What to change; screenshots |
| G-24 | After T-602 | Walk a room in the packaged build with the new overlay: change things with E, open the menu with Esc, and try every tab. | Whether the reticle and prompt are clear, whether the menu is easy to use, and what looks wrong; screenshots |

## 5. Phase 0: Bootstrap

Phase 0 produces an empty workspace whose single command, cargo xtask check, enforces every hard rule in CLAUDE.md. Exit: T-001 to T-004 done and CI green.

**T-001 Workspace skeleton.** Spec 3, D-1. Depends on G-1.

- Build: Cargo workspace with every crate in section 2 as an empty library or binary (crate names prefixed archviz-); rust-toolchain.toml; rustfmt.toml; clippy configured to deny warnings; .gitignore; GPLv3 LICENSE at the root.
- Done when: `cargo build --workspace` succeeds and `cargo build -p archviz-core --target wasm32-unknown-unknown` succeeds.

**T-002 Guardrail files.** Spec 2, D-19. Depends on T-001.

- Build: CLAUDE.md, .claude/commands/task.md and .claude/commands/review-phase.md copied verbatim from section 3; empty templates for docs/PROGRESS.md, QUESTIONS.md, DECISIONS.md and DEPENDENCIES.md; ue/ArchVizBridge/LICENSE containing the MIT text; deny.toml with the allowed licenses from section 2.
- Done when: `cargo deny check licenses` passes on the empty workspace and every listed file exists.

**T-003 The check command.** Spec 5.5, 13.2. Depends on T-001.

- Build: `cargo xtask check` runs fmt check, clippy, tests, the wasm32 build of core, cargo deny, and a float lint that fails when f32 or f64 appears in crates/core sources (comments excluded). Add a `cargo xtask golden` placeholder.
- Done when: adding `let x: f64 = 0.0;` to core makes check fail, and removing it makes check pass.

**T-004 Continuous integration.** Depends on T-003.

- Build: a workflow that runs `cargo xtask check` on Windows for every push. If the repository is not on GitHub, write the question to docs/QUESTIONS.md instead of guessing.
- Done when: the workflow file is committed and the first run passes.

## 6. Phase 1: Core and vertical slice

Phase 1 builds the exact core and ends with a vertical slice of the client's shop: a dimensioned DXF and a walkable UE scene generated from constraints. Exit: T-101 to T-122 done, gates G-2, G-3 and G-4 passed, and the results of S-1, S-3 and S-7 recorded in docs/DECISIONS.md. T-107 to T-111 may run in parallel git worktrees after T-106; merge in task order.

**T-101 Length type.** Spec 5.1, D-3. Depends on T-003.

- Build: `Length(i64)` in nanometers in crates/core. Constructors from inches, feet and millimeters. Checked add, subtract and multiply by an integer; divide by an integer through i128 with round half to even. Overflow returns an error, never wraps.
- Done when: proptest shows (a + b) - b equals a across the valid range; 1 in equals 25,400,000 nm; 1/64 in is exact; a rounding table test passes.

**T-102 Imperial parsing and formatting.** Spec 5.2, 5.3. Depends on T-101.

- Build: `parse_length` accepting forms such as 10'-4 1/2", 10 ft 4.5 in, 124.5in and a bare number in the project unit (inches by default). Metric is accepted only in an asset-specification context. In the user context, input finer than 1/16 in is rejected with an error carrying the nearest grid value. `format_length` prints feet-inches-fractions at 1/16 in and prefixes \~ when the stored value is off the grid. An echo function renders any parsed value for confirmation.
- Done when: table tests cover every example form; on-grid values round-trip by property test; off-grid rejection and the \~ prefix are tested.

**T-103 Identity.** Spec 5.5, D-12. Depends on T-001.

- Build: a Uuid wrapper; UUIDv5 derivation under a fixed project namespace constant; a label allocator (W-007, EQ-012 style) that never reuses a label; compression of a UUID to the 22-character IFC GlobalId.
- Done when: derivation is identical across runs; deleted labels are never reissued; the GlobalId function matches published test vectors. Claude Code must find the vectors in buildingSMART or IfcOpenShell documentation and cite them in the test; if it cannot, it writes docs/QUESTIONS.md.

**T-104 Document model and canonical JSON.** Spec 5.5, 6, 6.5 to 6.7. Depends on T-101, T-103.

- Build: Rust types for every entity in spec section 6, including Roof, Underlay and CameraBookmark; serde serialization; schema\_version; a canonical writer (sorted keys, no insignificant whitespace, integers only, BTreeMap throughout); a JSON Schema generated to schemas/document.schema.json.
- Done when: a golden file of a small document exists; parse then write is byte-identical; the schema validates the golden file.

**T-105 Commands, log and undo.** Spec 8.1, 8.2, 5.5. Depends on T-104.

- Build: a Command enum with the v1 set from 8.2 (variants not yet implemented return NotYetImplemented); a pure `apply(document, command)`; a log envelope that keeps timestamps outside the document; snapshots; undo and redo recorded as events.
- Done when: replaying a log yields a byte-identical document; undo restores a byte-identical state; running the same command twice in one process and across two processes agrees.

**T-106 Solver Layer A.** Spec 6.2, 7.1 to 7.5, D-6. Depends on T-104.

- Build: a Solver trait; Layer A as a weighted union-find per axis over reference-plane coordinates; Distance, Align, Equal and Fixed constraints; Driving and Reference status; a degrees-of-freedom report listing each underconstrained class with its members; conflict detection with the tolerance policy of 7.5; node positions derived from solved references.
- Done when: a property test that shuffles constraint order gets identical results; conflicting constraints raise a Conflict naming both; each underconstrained class lists exactly its members; solving 500 elements takes under 50 ms in release mode (record the measured time).

**T-107 Wall geometry.** Spec 6.1. Depends on T-106.

- Build: layer sets, left\_extent, wall footprint polygons, and joins (L mitered; T and X by join\_priority; free ends square) in exact integer rectilinear polygon arithmetic with no floating point.
- Done when: golden polygons exist for L, T and X joins and for a three-layer wall; results do not depend on wall creation order.

**T-108 Openings, doors, windows.** Spec 6, 7.7. Depends on T-107.

- Build: the host and hosted relationship; position along the wall by reference and offset; the void cut in the host profile; sill and head heights; default sizes from the defaults catalog, always flagged Proposed.
- Done when: tests cover position from each opening-edge reference, and an opening outside its host fails validation.

**T-109 Spaces, slabs, ceilings.** Spec 6. Depends on T-107.

- Build: Space boundary derived from the bounding wall faces; Slab and Ceiling from a Space or an explicit rectilinear polygon; a simple-polygon check.
- Done when: rectangular and L-shaped rooms give the correct boundary and area in exact integer arithmetic, and self-intersecting input is rejected.

**T-110 Validity invariants.** Spec 7.7. Depends on T-107, T-108, T-109.

- Build: every check listed in 7.7 returning typed violations, plus the Acknowledged flag.
- Done when: there is one test per invariant, and a move that carries a wall through another wall is caught.

**T-111 Element types and occurrences.** Spec 6, 6.3, 10.1, 10.2. Depends on T-104, T-106.

- Build: ElementType with declared\_dimensions, fidelity and license fields; Occurrence with floor, wall-mounted and ceiling-mounted placement; the Fixed flag and elevation for obstructions; clearance zones; MinClearance evaluated after solving; a parametric box type at the Proxy tier.
- Done when: wall-mounted items follow a moved host wall, floor items stay and are rechecked, and a Fixed item refuses to move.

**T-112 Proposals and commit.** Spec 8.3, 8.4, 9.4. Depends on T-105, T-110, T-111.

- Build: `propose` returning proposal\_id, base\_version, resolved commands, a diff in nanometers and display units, constraint status, violations, ambiguities and flags; `commit` that checks base\_version and is atomic; undo and redo through proposals.
- Done when: a stale base\_version is rejected; propose persists nothing (tested); the diff lists every changed entity.

**T-113 Editing under constraints.** Spec 8.7. Depends on T-112.

- Build: MoveWall, MoveOpening and MoveOccurrence resolved by cases (a) to (d) of 8.7, the consequence list, alternative absorbers as PolicyChoice ambiguities, and a ReferenceSemantics ambiguity for case (c).
- Done when: one test per case passes, and a chain edit lists every downstream entity that moves and offers each alternative with its resulting dimensions.

**T-114 Missing parameters and defaults.** Spec 6.4, 7.4. Depends on T-112.

- Build: a versioned defaults catalog applied with status Proposed; `required_parameters()` ordered by dependency; a provisional-model flag; the list of Proposed items attached to every export.
- Done when: a plan with no wall thickness yields a provisional model and a prompt list, and supplying the value clears its Proposed flag.

**T-115 Shed roof.** Spec 6.5. Depends on T-109.

- Build: a Roof entity with footprint, slope direction, high and low edge heights or pitch as rise:run, overhang, thickness, fascia depth and ledger reference. Heights derived from a pitch use the rounding rule in 5.1. With a ledger reference the slope direction is derived (the lean-to case).
- Done when: a 3:12 pitch over a 12 ft run gives exactly a 3 ft rise; the ledger case derives its direction; a missing pitch or low edge appears in `required_parameters()`.

**T-116 clearance\_resolve.** Spec 8.8. Depends on T-113.

- Build: the operator exactly as written in 8.8, with label-order determinism, shifts rounded to the 1/16 in grid, and a failure report naming the blocking chain. Its output is a proposal.
- Done when: tests cover a single push, a chained push, a chain blocked by a Fixed obstruction (fails and names the chain), and a label-order tie.

**T-117 Command-line interface.** Spec 3, 3.1, C2. Depends on T-112.

- Build: the `archviz` binary with JSON in and out and subcommands new, apply, propose, commit, undo, query, solve, validate and required-parameters; an exclusive project lock; stable error codes; a JSON Schema in schemas/ for every subcommand.
- Done when: golden transcripts pass, and a second process receives the lock error.

**T-118 DXF export.** Spec 11.1. Depends on T-117.

- Build: a writer in crates/export with layers per entity class; wall footprints, openings, slab outline and labeled equipment footprints; driving constraints as dimensions, falling back to dimension lines and text on a DIMENSIONS layer; header variables INSUNITS 1, LUNITS 4 and LUPREC 4; a DXF version AutoCAD 2018 reads (R2013 or older, choice recorded in docs/DECISIONS.md); decimal inches with at least six decimals.
- Done when: an independent DXF reader parses the output; coordinates round-trip to the nanometer within six decimals; a golden file exists. Then gate G-3.

**T-119 glTF export.** Spec 5.4, 11.3. Depends on T-117.

- Build: a GLB writer with one mesh per element in element-local coordinates plus a node transform; the mapping glTF = (x, z, -y) in meters; meshes from wall, slab, roof and opening profiles; equipment as boxes or referenced models.
- Done when: the L-room fiducials land at the expected glTF coordinates; the Khronos validator reports no errors (if it is not installed, say so in docs/DECISIONS.md); output is deterministic.

**T-120 Scene Package.** Spec 11.3. Depends on T-119.

- Build: a writer producing scene.json (schema\_version, unit in nanometers, coordinate system, storeys, elements with ids, labels, transforms and footprints, material slots, variant slots, lights, Proposed items, camera bookmarks), assets/\*.glb and manifest.sha256, plus schemas/scene.schema.json.
- Done when: the same document gives identical bytes on repeat; the schema validates the output; manifest hashes verify.

**T-120b Entity-creating commands.** Spec 8.2, 6, 7.1. Depends on T-117. Added by Q-60.

- Build: arguments, apply, CLI schemas and tests for CreateWall, AddConstraint and PlaceOccurrence; the creation commands 8.2 lacks (CreateDatum, CreateSpace, CreateSlab, CreateCeiling, CreateRoof, CreateElementType), recorded in docs/DECISIONS.md for owner approval.
- Done when: a script of CLI commands alone builds a document with datums, walls, openings, constraints, a space, a slab, a shed roof and box occurrences, and it solves.

**T-121 Fixtures.** Spec 5.4, 13.2. Depends on T-117, T-120b and gate G-2.

- Build: fixtures/l-room (asymmetric, with labeled fiducials) and fixtures/shop, built from your dimensions by a script of CLI commands rather than a hand-edited document. The shop includes both new walls, the extension with its shed roof, and equipment as parametric boxes.
- Done when: the shop solves with no Conflicts, its underconstrained items are listed, and every measurement you marked unsure is a Measured constraint with a tolerance.

**T-122 Vertical slice.** Spec 14 (S-1, S-3, S-7). Depends on T-118 to T-121.

- Build: docs/SLICE.md with the exact steps that regenerate the DXF, GLB and Scene Package for the shop from one command; the S-1 result recorded in docs/DECISIONS.md.
- Done when: outputs regenerate from one command, and you have completed gates G-3 and G-4 and recorded the outcomes.

**T-122b Slice geometry fixes.** Spec 6, 6.1, 6.5, 7.7, D-4; Q-67 to Q-70, DEC-5, DEC-6. Depends on T-122. Runs before gate G-4.

- Build: slab boundary `FromSpaces { spaces }` out to the bounding walls' far faces (DEC-5); roof heights at the underside with the thickness above, and no overhang on a ledger edge (Q-68); `WallTop::Roof { roof }` with integer, round-half-to-even top edges and the new violations (DEC-6); GLB meshes with shared indexed vertices and no normals (Q-70); the shop and L-room fixtures updated to use them (one slab per contiguous floor, L-room roof bearing on its walls at 120 in with a 2:12 pitch and walls following it, extension walls following the roof); fixtures, goldens and schemas regenerated with `cargo xtask golden`.
- Done when: in `cargo xtask slice` output, every slab reaches the walls' exterior faces and nothing is open under a door void; no roof passes through a wall or ceiling and the shop roof starts at the east wall's exterior face; no gap between wall tops and roof underside, shown by a test that checks every roof-following wall's top against the underside to the nanometer; each GLB element has one vertex per distinct position and is a closed solid; reversed wall creation order gives identical wall profiles; then gate G-4.

**T-190 Grid check on user-stated command values.** Spec 5.3, 8.3; REVIEW-1 C-1. Depends on T-122b.

- Build: `propose` rejects a submitted command that carries a user-stated length off the 1/16 in grid, naming the argument and echoing the nearest grid value (half to even, as the parser does). User-stated means every `Sourced<Length>` with source `user_stated`, the length values of an AddConstraint with source `user_stated`, the value of a SetConstraintValue, the delta or target of a move, and declared dimensions with authority `user_stated_exact`. Commands that move resolution or defaults generate are not checked, nor are values with another source or authority (derived, measured, imported, proposed, manufacturer, CAD).
- Done when: a test per command kind with a user-stated length shows an off-grid value rejected with the nearest grid value and an on-grid value accepted; a non-user-stated off-grid value is accepted; the CLI replay of the L-room with one constraint 1 nm off the grid fails with the nearest grid value and commits nothing.

**T-191 L-room fiducials in the DXF.** Spec 5.4, 11.1, 14 (S-3); REVIEW-1 H-2, Q-72. Depends on T-190.

- Build: the DXF writer puts each Point datum on a DATUMS layer as a POINT entity at the datum's position plus a TEXT entity holding its name, with coordinates in decimal inches like every other entity (DEC-1). Goldens regenerated with `cargo xtask golden`.
- Done when: a test reads the L-room DXF back and finds F-A to F-D at (0, 0), (240, 0), (240, 96) and (0, 180) in inches, exact to the nanometer, each labeled with its name; the DATUMS layer carries the Normal plot style like the other layers (DEC-1); `cargo xtask slice` output is byte-identical across runs. After it: gate G-4, then DEC-7 records S-3 for DXF, glTF and UE, and the owner approves DEC-4 and DEC-7 (Q-72).

**T-192 Checked arithmetic in the wall-length check.** Spec 5.1, 7.7; REVIEW-1 H-1. Depends on T-191.

- Build: the wall-length invariant in `validate` computes the along and across offsets between a wall's nodes with checked i64 subtraction, and a difference that does not fit returns `GeometryError::Overflow` instead of panicking or wrapping, as the rest of the function already does.
- Done when: a validity test with node coordinates at the i64 limits (along and across) gets `Err(GeometryError::Overflow)` in debug and release builds, with no violation computed from a wrapped value; the existing wall-length tests still pass.

**T-193 A torn log line does not brick the project.** Spec 8.4; Q-47, Q-73; REVIEW-1 H-3. Depends on T-192.

- Build: `store::open` reads log.jsonl as bytes and replays only the part up to and including its last newline; a final segment with no trailing newline is an uncommitted append and is ignored, whatever bytes it holds. The project remembers the committed length, and `append` truncates the file to it before writing the next line, then flushes as before. A newline-terminated line that does not parse is still CORRUPT_PROJECT, and subcommands that do not commit never write the log.
- Done when: tests on disk show that a log ending in a torn line (a partial entry, and a cut inside a multibyte UTF-8 character) opens with every complete entry replayed, that a read-only subcommand leaves the file byte-identical, that the next commit replaces the torn tail so the log holds only complete lines and replays to the same document as an untorn log, and that a bad newline-terminated line is still CORRUPT_PROJECT.

**T-194 `new` never overwrites a project.** Spec 3.1; Q-47; REVIEW-1 H-4. Depends on T-193.

- Build: `store::create` takes the project lock before it decides anything, then refuses with PROJECT_EXISTS when the folder already holds genesis.json or log.jsonl, and creates both files with create-new semantics so an existing file is never truncated or replaced. A folder holding only project.lock is still a fresh folder.
- Done when: tests show that `new` against a folder whose log has entries but whose genesis.json is missing gets PROJECT_EXISTS and leaves the log byte-identical; that `new` against an existing project still gets PROJECT_EXISTS; and that concurrent `new` calls on one empty folder leave exactly one winner, every other call getting PROJECT_EXISTS or LOCKED, with the winner's genesis and an empty log on disk.

**T-195 DXF and GLB exports list their Proposed items.** Spec 7.4, 11.1; T-114; REVIEW-1 H-5. Depends on T-194.

- Build: when `proposed_items` is non-empty, `write_dxf` adds a PROPOSED layer holding a left-aligned text block below the drawing's extents: a heading line "PROVISIONAL MODEL: n PROPOSED ITEMS" then one line per item in `proposed_items` order, "<label or entity id> <field> = <proposed default in feet-inches>"; `write_glb` puts the same list, serialized as in scene.json, in the root `extras.proposed_items`. A document with no Proposed items exports exactly as before, and the per-element GLBs of the Scene Package are unchanged (scene.json carries the list).
- Done when: tests show that each exporter carries every item of `proposed_items` for a provisional document, in order; that supplying the values removes the list; and that the existing DXF and GLB golden files are unchanged.

**T-196 No zero-length dimensions in the DXF.** Spec 11.1; T-118. Owner report 2026-11-27: the L-room and shop DXFs each show two 0'-0" dimensions. Depends on T-195.

- Build: `write_dxf` draws no dimension for a driving Distance constraint whose value is zero, such as the anchors that pin a plan to its origin datum on x and y; such a constraint fixes a position and has no span to dimension. The constraint itself is unchanged, and the remaining dimensions stack in order as before without gaps.
- Done when: a test on a derived plan anchored to its origin datum by zero distances on x and y shows no 0'-0" text and no zero-length line on DIMENSIONS, with one dimension per non-zero driving Distance constraint; the DXF golden is unchanged.

**T-197 Inverse deltas for move and set-value commands.** Spec 13.2, 8.3; Q-74; REVIEW-1 M-1. Depends on T-196.

- Build: core computes, for a committed MoveWall, MoveOpening, MoveOccurrence or SetConstraintValue, its inverse as a command of the same kind that moves back by the same displacement or restores the prior value, from the document before the commit. The inverse is ordinary deterministic code (P2); stored-state undo is unchanged.
- Done when: a proptest over random documents and random commands of each of the four kinds shows that committing the command and then its inverse gives a document byte-identical to the original in canonical form, and unit tests cover a move whose push chain (8.8) moved other items.

**T-198 The solver timing test runs in every check.** Spec 7.3; T-106; Q-74; REVIEW-1 M-2. Depends on T-197.

- Build: `cargo xtask check` adds a step that runs the timing test in a release build. The workload becomes 500 mixed elements (walls, openings and occurrences) with 1,500 constraints, built deterministically. The test asserts under 50 ms and prints the measured time.
- Done when: `cargo xtask check` fails when the 50 ms bound is exceeded (shown by a test of the step's pass and fail handling), and passes on the current solver with the time recorded in PROGRESS.md.

**T-199 The float lint catches decimal literals and f32/f64 inside names.** CLAUDE.md hard rules; Q-74; REVIEW-1 M-4. Depends on T-198.

- Build: the float lint also flags, in crates/core outside comments and strings, any decimal or exponent float literal (`0.5`, `1e3`, `2.`) and any identifier that contains `f32` or `f64` (`as_f64`, `to_f64`, `f64_from`).
- Done when: lint unit tests flag each of those forms and pass `0..5`, `x.0` tuple fields, integer literals with suffixes and the words in comments and strings; `core_crate_is_clean` still passes.

**T-199b Tooling enforces no panics and no wrapping in core.** CLAUDE.md hard rules; spec 5.1; Q-74; REVIEW-1 M-5. Depends on T-199.

- Build: the release profile sets `overflow-checks = true`. crates/core denies `clippy::unwrap_used`, `clippy::expect_used`, `clippy::panic` and `clippy::indexing_slicing` outside test code, and the indexed paths REVIEW-1 lists (edit.rs, geometry.rs, solver.rs, roof.rs, items.rs) use `get` or iterators, returning an error where an index could be out of range. `clippy::arithmetic_side_effects` is not enabled (Q-74).
- Done when: `cargo xtask check` passes with the new lints; a test or xtask check shows a release build of core panics on overflow instead of wrapping; every existing golden is unchanged.

**T-199c ExistingConditionEdit shows the baseline value.** Spec 6.7; Q-74; REVIEW-1 M-6. Depends on T-199b.

- Build: the baseline snapshot is the first committed state of each entity unless the user creates a snapshot. `Flag::ExistingConditionEdit` carries, for each changed path of the existing element, the baseline value in nanometers and in display units.
- Done when: a test shows that a second edit to an existing wall reports the baseline value, not the value after the first edit; an existing element added after the first commit uses its own first committed state; a proposal touching no existing element has no such flag.

**T-199d The CLI fallback error is valid JSON.** Spec 9.1 (C2); Q-74; REVIEW-1 M-9. Depends on T-199c.

- Build: the fallback response used when canonical serialization fails is built from a JSON value, not by string formatting, so any message is escaped.
- Done when: a test feeds the fallback a message containing `"`, `\` and a control character and parses stdout as JSON with the message intact.

**T-199e Proposals carry the echo text.** Spec 9.4; T-112; Q-74; REVIEW-1 M-10. Depends on T-199d.

- Build: each resolved command in a Proposal gets its canonical plain-language rendering, built by deterministic code from labels, directions and lengths in feet-inches-fractions (for example "Move L-003 4 in toward the east along W-007"). The CLI `apply` stays a one-call commit (DEC-10).
- Done when: a table test covers one rendering per command kind; the same proposal always renders the same text; the text uses labels, never ids, where a label exists.

## 7. Phase 2: App

Phase 2 puts the command API behind an egui app so a non-expert can enter measurements, review proposals and verify dimensions without the command line. Exit: T-201 to T-219 and T-220 to T-253 done and gate G-5 passed. T-209 to T-219, then T-220 to T-233, then T-234 to T-252, run before T-208 (Q-85 (9), Q-86 (11), Q-94, Q-97, Q-101). T-280 to T-295 close the findings of docs/REVIEW-2.md and must be done before the phase-2 tag (section 11).

**T-201 App shell and host process.** Spec 3.1, D-14. Depends on T-117.

- Build: an eframe app with open, save and autosave. The app is the host process: it serves the command API over a named pipe with a per-session token, and the CLI attaches to it when it is running.
- Done when: CLI commands issued while the app is open appear in the app, and a concurrency test shows two clients cannot corrupt the project.

**T-201b Host shutdown never hangs.** Spec 3.1; Q-80. Depends on T-201.

- Build: stopping a host always ends its accept loop. The wake connection `Server::drop` makes stays open until the accept thread has ended, so a host stopped before its accept thread first waits for a client still stops.
- Done when: a test that stops many hosts right after starting them, in parallel, finishes within its deadline, having hung before the fix.

**T-202 Plan view.** Spec 3.1, 5.3. Depends on T-201.

- Build: 2D rendering of walls, openings, slabs, occurrences and labels; pan and zoom with 64-bit transforms; snapping to the 1/16 in grid and to references; selection.
- Done when: zooming from the whole building to 1/16 in shows no jitter at either extreme, and a drag yields a command whose value is a snapped integer.

**T-202b Draw walls.** Spec 3.1, 5.3, 6.1, 6.4; Q-78. Depends on T-202.

- Build: a plan-view wall tool. On first use in a project with no storey or datum, it adds a storey and an origin datum (one proposal). Clicks at snapped points (3.1, 5.3) draw axis-aligned walls, each a catalog wall with Proposed layers (6.4), chained into an open run or closed into a rectangle at the first point; the nodes take the snapped click positions as placeholders until dimensions drive them. Each drawn run is committed once the user confirms its echo in the app (DEC-10).
- Done when: a user draws a closed rectangle of four walls in the app, every node coordinate committed is on the 1/16 in grid (tested from fractional pointer positions), and the walls join as an L at each corner (6.1).

**T-202c Snap to the visible grid.** Spec 3.1, 5.3; Q-79. Depends on T-202b.

- Build: the plan-view grid steps are powers of 2 of the inch up to 1 in (1/16, 1/8, 1/4, 1/2, 1 in), then 3 in and 6 in (1/4 and 1/2 ft), then powers of 2 of the foot (1 ft to 2048 ft), so a step at least 12 px apart exists at every zoom. Wall-tool clicks and drags snap to the step drawn at the current zoom, an on-grid reference within 8 px still winning (Q-79 (a)).
- Done when: every snapped value is a multiple of the visible step or an on-grid reference, and every step is a multiple of 1/16 in (tested at every zoom from fractional pointer positions).

**T-203 Dimensions and missing parameters.** Spec 6.2, 7.4; Q-78. Depends on T-202b.

- Build: add Distance constraints by selecting two references and typing a value with parser echo; highlight underconstrained and conflicting geometry; an interview panel listing required parameters with their proposed defaults. A dimension or parameter is committed once the user confirms its parser echo and proposal echo in the app (Q-78 (i), DEC-10); T-204 later routes these through its review panel. The interview panel groups walls with the same layer set, and a typed total thickness sets the core layer to the total less the non-core layers, keeping the reference line on the core center, through SetWallLayers with source UserStated for every wall in the group; each layer stays editable on its own (Q-78 (x)).
- Done when: a user can build a rectangular room from four typed dimensions and a wall thickness, and a conflict names both constraints.

**T-204 Proposal review.** Spec 8.3, 8.4, 9.4. Depends on T-202.

- Build: a panel with the diff, violations, ambiguities, Proposed flags, consequence list and alternatives, the echo text, and confirm or discard.
- Done when: no commit path bypasses this panel except the explicit auto\_commit\_unambiguous setting, which is off by default.

**T-204b Readable status and inputs.** Spec 5.3; Q-81 (a). Depends on T-204.

- Build: the project folder, project name, building name and save-copy text boxes four times their current width. One status line, in the bottom bar: the current mode's instruction first (for example "pick the first reference"), then the last message (a commit, a discard, a refusal or an error), then the pointer coordinates; the top bar keeps only the project controls and shows no messages.
- Done when: every message the app shows appears in the bottom bar and nowhere else, after the mode's instruction and before the coordinates (tested on the status text for each mode), and no text box in the top bar is narrower than four times its T-204 width. Amended by the owner on 2026-11-28: four times proved too wide; the boxes are 380 px, about a third of that.

**T-204c Pick highlighting.** Spec 6.2; Q-81. Depends on T-204b.

- Build: in Dimension mode, the reference the next click would pick (a wall face, a wall center or a datum, chosen exactly as `pick` chooses it) is highlighted under the pointer, and the first picked reference stays highlighted in another color until the dimension is proposed or cancelled. The status line names both.
- Done when: the highlighted reference is always the one a click at that point picks (proptest over the shop fixture and the T-203 room, any zoom and pointer position), and the first pick's highlight clears on Propose, Cancel and Esc.

**T-204d Dimensions on the plan.** Spec 5.3, 6.2, 7.1, 7.5, 8.2; Q-81 (b), (c). Depends on T-204c.

- Build: every Distance constraint is drawn on the plan as an architectural dimension: extension lines from its two references, a dimension line along its axis, and its value in feet-inches (with ~ when off the grid, 5.3). Placement is computed by the app from the document alone and stored nowhere: outside the plan's bounding box on the side nearer its references, stacked outward in rows ordered by value then label. Driving and Reference constraints are styled differently, and the constraints of a proposal's conflicts are drawn red. A click selects a dimension; Delete proposes RemoveConstraint for it, which goes through the review panel (T-204).
- Done when: the T-203 room shows its four dimensions with the values typed; the same document always gives the same layout (tested); selecting one and pressing Delete opens a review whose echo names the constraint, and Confirm removes it and leaves its wall underconstrained (orange).

**T-205 Underlay.** Spec 6.6. Depends on T-202 and T-204d.

- Build: import a PNG or JPEG; two-point calibration against a known distance; a second known distance reports the residual; transcribed dimensions are entered as Measured constraints with provenance Transcribed.
- Done when: the residual is displayed, and an underlay never changes geometry (tested).

**T-206 3D viewer.** Spec 13.1, D-14. Depends on T-202.

- Build: a wgpu view with orbit and walk navigation, picking, a section plane and point-to-point measurement reported in feet-inches. A view-context provider returns camera pose, heading, selection and hovered entity in the shape the get\_view\_context tool will use.
- Done when: measuring a known wall length reads exactly, and the view context matches the camera (tested).

**T-207 Existing, new, demolished.** Spec 6.7. Depends on T-204.

- Build: a baseline snapshot; function tags; the ExistingConditionEdit flag on proposals; a diff view showing all three states.
- Done when: editing an existing wall flags the proposal and shows the original value.

**T-209 DeleteEntity.** Spec 6, 6.1, 6.7, 7.7, 8.2 to 8.4; Q-85 (1) to (3). Depends on T-207. Added by Q-85.

- Build: the arguments, apply, echo, CLI schemas and tests for DeleteEntity, as Q-85 settles them. The recommended form is `{entities: [uuid, ...]}`, a set. Owned dependents cascade: nodes no other wall uses, hosted openings, mounted occurrences, constraints naming a removed entity or its references, Equal constraints naming a removed constraint, and feature targets. Every cascaded entity is listed in the proposal as a consequence. Shared definitions that are still in use, the last datum on an axis, constraints, features and feature children are refused with an error naming the reason or the command to use instead. Deleting an existing wall is flagged ExistingConditionEdit, and its echo names Demolish as the alternative.
- Done when: deleting a dimensioned wall of the T-203 room removes exactly the wall, its unshared nodes and the constraints that name it, and lists them all in the proposal. Undo restores the document byte for byte. The label of a deleted wall is never reissued. Each refusal has a test. The same set of entities in any order gives the same proposal (proptest).

**T-209b Delete in the app.** Spec 3.1, 8.3, 9.4; Q-85 (8). Depends on T-209.

- Build: Delete on a selected wall, opening, occurrence or slab in the plan view proposes DeleteEntity through the review panel (T-204), which lists every cascaded entity before Confirm. Delete on a selected dimension still proposes RemoveConstraint (T-204d), and Delete in a text box still does nothing. The status line names what Delete will remove for the current selection.
- Done when: on the T-203 room, selecting a wall and pressing Delete opens a review listing the wall and its dimensions. Discard changes nothing; Confirm removes them, and the adjoining walls show as underconstrained (orange). Undo brings the wall back exactly (tested through the app).

**T-210 SplitWall and MergeWalls.** Spec 6.1, 6.2, 7.3, 7.7, 8.2; Q-85 (4), (5). Depends on T-209.

- Build: the arguments, apply, echo, CLI schemas and tests for SplitWall and MergeWalls, as Q-85 settles them. The recommended forms are SplitWall `{wall, from: node_a | node_b, offset}` and MergeWalls `{walls: [a, b]}`. Split adds a UserStated Distance driving the new node, and the new wall copies every wall field except its id, label and nodes. Openings and wall-mounted occurrences re-host to the half that holds them, keeping their world position, and an opening that would straddle the split is refused. Merge requires a shared node no other wall uses, collinear walls and identical wall fields (otherwise it refuses, naming the field). It keeps the wall with the earlier label, re-points constraints and hosted elements to it, and removes the shared node's constraints, listing them as consequences.
- Done when: splitting a wall of the shop fixture and merging the halves again gives a document equal to the original, apart from the retired label and the removed split dimension (tested). Every hosted opening and occurrence keeps its exact world position through both (proptest over offsets on the 1/16 in grid). Each refusal has a test.

**T-210b Split and merge in the app.** Spec 3.1, 5.3, 8.3; Q-85 (8). Depends on T-210, T-209b.

- Build: a selected wall gets "Split", a mode in which the pointer shows a snapped point on the wall and its distance from the nearer end, in feet-inches. A click fills an offset box (parser echo, as in T-203) that the user can accept or retype before Propose. The wall also gets one "Merge with W-xxx" button for each wall it can merge with. Both go through the review panel.
- Done when: a user splits a wall at a typed offset and the committed node lies exactly at that offset (tested from fractional pointer positions). The Merge buttons appear exactly for the walls core would accept (tested on the shop fixture). Esc leaves Split mode with nothing proposed.

**T-211 RotateOccurrence.** Spec 6.3, 7.7, 8.2, 8.7; Q-85 (6), (8). Depends on T-209b.

- Build: the arguments, apply, echo, CLI schemas and tests for RotateOccurrence, as Q-85 settles them. The recommended form is `{occurrence, turns: 1 | 2 | 3}`, about the footprint center, for Floor placement only. A half turn updates the values of constraints on item edges; a quarter turn that would change an edge constraint's axis is refused, naming the constraints. A Fixed occurrence is a Conflict. In the app, a selected Floor occurrence gets "Rotate 90° left", "Rotate 90° right" and "Rotate 180°", each through the review panel.
- Done when: four quarter turns give back the original document (tested). The footprint center never moves (proptest over declared dimensions). Each refusal has a test. The app's buttons propose the matching command.

**T-212 Undo and redo.** Spec 8.4; Q-86 (3). Depends on T-211. Added by Q-86.

- Build: a `redo` CLI subcommand beside `undo`, with request and response schemas. In the app, Undo and Redo buttons and Ctrl+Z, Ctrl+Y and Ctrl+Shift+Z, applied at once without review, disabled with a reason when there is nothing to undo or redo, and inactive while a text box has focus. A pending proposal is discarded first, with a message. The status line names what was undone or redone by its echo text.
- Done when: in the app, committing three edits, undoing all three and redoing all three gives documents byte-identical to those after each commit (tested). Undo with nothing to undo changes nothing and says why. Ctrl+Z in a text box does not undo a commit. Edits made by the CLI while the app is open are undone in the same order.

**T-213 Acknowledging violations and constraint status.** Spec 7.2, 7.5, 7.7, 8.2; Q-28, Q-86 (1), (4). Depends on T-212. Added by Q-86.

- Build: the arguments, apply, echo, CLI schemas and tests for `AcknowledgeViolations {keys, acknowledged}`, and an optional `status` (Driving or Reference) on SetConstraintValue, both recorded in docs/DECISIONS.md for owner approval as Q-86 settles them. A key that names no violation present after the proposal's other commands is refused.
- Done when: a proposal that raises an overlap violation is blocked, and the same commands plus AcknowledgeViolations for its key commit (tested). A mark is pruned when its violation goes away and does not cover a later, different violation (tested). Setting one of two conflicting Distance constraints to Reference clears the Conflict and shows the residual (7.5, tested). Undo restores both exactly.

**T-213b Choices in the review panel.** Spec 7.5, 7.7, 8.7, 9.4; Q-86 (2). Depends on T-213.

- Build: in the review panel, each violation gets an "Accept" checkbox, each ReferenceSemantics candidate a radio button, each PolicyChoice a checkbox, and each Conflict a "Make reference" button for each of its constraints. Every choice re-proposes: Accept appends AcknowledgeViolations, a candidate or PolicyChoice sets the move's `edit` or `absorb`, and Make reference appends SetConstraintValue with status Reference. The echo and diff update before Confirm.
- Done when: on the shop fixture, a wall drag that 8.7 (c) makes ambiguous can be committed by choosing a candidate, and the committed value of the chosen dimension changes by exactly the drag (tested through the app). An accepted violation commits and shows "(accepted)" in the next review. Nothing commits until Confirm.

**T-214 Editing dimensions.** Spec 6.2, 7.1, 7.2; Q-86 (4). Depends on T-213b.

- Build: double-clicking a dimension on the plan opens its value with parser echo and proposes SetConstraintValue. A selected dimension gets "Make reference" or "Make driving". The Dimension tool gains a kind selector: Distance (as now), Align (two references, no value), Equal (pick two existing dimensions) and Fixed (one reference and a typed value from the origin datum on the chosen axis). Align, Equal and Fixed are drawn on the plan in their own styles, placed by the T-204d rules.
- Done when: on the T-203 room, retyping a dimension moves its wall by exactly the difference (tested). An Equal between two dimensions makes the second follow the first when the first is retyped (tested). Each kind can be created, drawn, selected and removed with Delete.

**T-215 Doors, windows and openings.** Spec 6, 6.2, 6.4, 7.7; Q-86 (5). Depends on T-214.

- Build: an Opening tool with a Door / Window / Opening selector, placed by clicking on a wall as Q-86 (5) settles: the snapped point gives the offset, the reference defaults to the face of the wall meeting the nearer end and can be re-picked, and the offset can be retyped with parser echo. Width, height and sill are blank for Proposed catalog defaults, or typed. A selected opening shows its fields for editing. The Dimension tool's `pick` gains OpeningEdge.
- Done when: the shop fixture's openings can be entered in the app, and each committed opening equals the fixture's (host, reference, anchor, offset, sizes; tested by comparing with fixtures/shop). An opening too close to a wall end shows its violation (7.7) before Confirm.

**T-215b Editing an opening's size.** Spec 6, 6.4, 7.7, 8.2; Q-87. Depends on T-215.

- Build: the arguments, apply, echo, CLI schemas and tests for `SetOpeningSize {opening, width, height, sill}`, each size optional (at least one given), user-stated on the 1/16 in grid, recorded as DEC-18. `propose` re-solves, so the opening's `start` and its 7.7 violations update; a size that is not positive or puts the opening outside its host is a violation, never a panic. In the app, the selected opening's read-only sizes become editable width, height and sill boxes with parser echo, proposing SetOpeningSize through the review panel; a blank box leaves that size unchanged.

- Done when: retyping each size in the app changes only that size, and its source becomes UserStated (tested through the app). Undo restores the document byte-identically. A non-positive size and a size that pushes the opening past its host each show a 7.7 violation before Confirm (tested).

**T-216 Equipment.** Spec 6, 6.3, 7.7, 10.1; Q-86 (6). Depends on T-215.

- Build: an Equipment panel listing element types, "New type" (name and typed width, depth and height; Proxy, UserStated), and placement by clicking a snapped center (Floor, rotation 0, elevation typed or 0, Proposed position) with Fixed and "may overlap" checkboxes and the clearance zone drawn. Ceiling-mounted placement with a Light option. The Dimension tool's `pick` gains ItemEdge and ItemCenter.
- Done when: the shop fixture's equipment can be entered in the app, and every committed occurrence's footprint equals the fixture's once its dimensions are entered (tested). A Fixed item cannot be dragged (6.3), and an overlapping item shows its violation, which can be accepted (T-213b).

**T-217 Rooms, floors and ceilings.** Spec 6, 6.4, 7.7; DEC-5; Q-86 (7). Depends on T-216.

- Build: a Room tool. A click inside walls proposes CreateSpace with the click as its seed and a typed name, plus CreateSlab and CreateCeiling with Boundary FromSpace (each a checkbox, checked by default) with Proposed thickness and elevation, in one proposal. A click with no closed boundary is refused with the reason. A selected space, slab or ceiling shows its fields for editing.
- Done when: the T-203 room gets a space, slab and ceiling in one proposal, and the slab's outline equals the walls' inner faces exactly (tested). Moving a wall afterwards moves the slab edge with it (tested).

**T-217b Editing a room.** Spec 6, 6.4, 7.7, 8.2; DEC-5; Q-89. Depends on T-217.

- Build: the arguments, apply, echo, CLI schemas and tests for `SetSpace {space, name, seed}`, `SetSlab {slab, thickness, elevation}` and `SetCeiling {ceiling, thickness, elevation}`, each field optional (at least one given), a given length stored UserStated on the 1/16 in grid, recorded as DEC-19. `propose` re-derives boundaries, so a seed that no longer lies in a closed boundary, or a non-positive thickness, is a violation or an Open/SeedInWall error in the proposal, never a panic. In the app, the Room panel's read-only lists become editable fields with parser echo, proposing through the review panel; a blank box leaves that field unchanged. Spaces and ceilings become selectable on the plan.

- Done when: retyping each field in the app changes only that field, and its source becomes UserStated (tested through the app). Undo restores the document byte-identically. A non-positive thickness and a seed outside the walls each show their error or violation before Confirm (tested).

**T-218a Roof footprint at the ledger.** Spec 6.5; DEC-5; Q-90. Depends on T-217b.

- Build: `roof_outline` cuts a ledger roof's footprint at the ledger face on the up-slope side (DEC-20); nothing else in core changes.
- Done when: a roof over `FromSpaces([Extension])` in the shop has the same outline as the fixture's explicit roof (tested), a footprint behind the ledger face is cut there and one in front is not (tested), and no golden file changes.

**T-218 Shed roof.** Spec 6.5, 7.4; DEC-5; Q-86 (8). Depends on T-218a.

- Build: with a space selected, "Shed roof" opens a form for footprint (the space, or the space and its walls), an optional ledger picked on an existing wall face, pitch as rise:run or low-edge height, and blank overhang, thickness and fascia for Proposed defaults. Missing values appear in the interview panel. The roof is drawn on the plan with its slope arrow and shown in the 3D view.
- Done when: the shop's extension roof can be entered in the app and equals the fixture's roof (tested by comparing with fixtures/shop), and its high edge sits on the ledger face at the stated height.

**T-219a Ceilings follow the storey's default height.** Spec 5.2, 6, 6.4; Q-93; DEC-21. Depends on T-218.

- Build: `Ceiling.elevation` becomes optional; None means the storey's default ceiling height. `CreateCeiling` with no elevation stores None (no longer a Proposed copy); a given elevation, and any `SetCeiling` elevation, is stored UserStated and fixed. Geometry, export, echo, interview and the CLI read the storey's value when it is None and list it as Proposed. Schemas and golden files regenerate and each diff is reviewed by hand.
- Done when: a ceiling created without an elevation moves when SetStorey changes the default ceiling height and a ceiling with a stated elevation does not (tested in core); undo restores the document byte-identically; the shop fixture's geometry is unchanged.

**T-219 Project and storey settings.** Spec 5.2, 6; Q-86 (9); Q-93. Depends on T-219a.

- Build: the project's default unit (inches or feet) in the top bar's project controls, through SetProjectUnits. A Storey panel for name, elevation, floor-to-floor and default ceiling height, through SetStorey.
- Done when: changing the default unit changes how a bare number typed afterwards is parsed and leaves every committed length unchanged (tested). Changing the default ceiling height moves every ceiling that takes the default and no other (tested). Then gate G-5.

**T-220 Reliable app tests.** Spec 13.2; CLAUDE.md (same input, same output); Q-94 (19). Depends on T-219. Runs before T-221 to T-233.

- Build: remove each known source of nondeterminism or stall in the app tests, as logged in docs/PROGRESS.md: `dimension_layout::tests::align_equal_and_fixed_are_laid_out_beside_the_distances` picks a constraint by an id that changes between runs (3 failures in 25 at T-216); a full `cargo test -p archviz-app` run stalled for over 10 minutes in the equipment test's `derive` (T-219); the app test binary once exited with STATUS_ACCESS_VIOLATION after every test passed (T-211). Each fix names its cause in PROGRESS.md; a stall is diagnosed from stacks of the hung process (cdb), not by guessing. A cause that cannot be found is written to docs/QUESTIONS.md with the evidence gathered, not hidden by a retry or a longer timeout.
- Done when: the named test picks its constraint deterministically and passes 50 runs in a row; `cargo test -p archviz-app` passes 10 full runs in a row with no stall and no abnormal exit (the counts and times recorded in PROGRESS.md); `cargo xtask check` passes.

**T-221 Split the app's main.rs.** CLAUDE.md (no new features); Q-94 (20). Depends on T-220.

- Build: crates/app/src/main.rs (about 7,400 lines) is split by feature with no change in behaviour: the App struct, `layout` and `main` stay in main.rs; the top bar, the side panel (info and selection), the interview panel, the review panel's drawing, the 3D view's glue and each tool's App methods move to modules beside the ones that already exist (draw, dimension, opening, equipment, room, roof, settings and the like); each test moves with the code it tests, and the shared test helpers (`click_on`, `shapes_after` and the rest) go to one test-only module. No new abstraction, option or public API beyond what the move needs.
- Done when: main.rs is under 1,000 lines and no file in crates/app/src is over 2,500; the set of test names (`cargo test -p archviz-app -- --list`, sorted, module paths dropped) is the same before and after; every test passes; no golden file changes; `cargo xtask check` passes.

**T-222 Window and bar layout.** Spec 3.1; Q-94 (1), (2), (3), (12), (13). Depends on T-221.

- Build: the window opens maximized. The bottom bar has two rows: the buttons, then the status line (T-204b) below them, so neither overflows. "Fit" fits the view shown (plan or 3D) and "Fit 3D" is removed. In the 3D view the plan-only tools (Draw walls, Dimension, Opening, Equipment, Room, Split and the like) are hidden, and the 3D controls (Orbit, Walk, Measure, Section and its axis) move from the viewer's toolbar into the bottom bar's button row; the plan view shows its own tools there as before. The per-collection counts table moves to the bottom of the side panel under a "Project contents" section, collapsed by default.
- Done when: at a window 1280 px wide, every bottom-bar button and the whole status line are on screen in both views (tested on the laid-out rects); no plan-only tool is shown in the 3D view and no 3D control in the plan (tested); there is one Fit button, and it fits the current view (tested); the app's NativeOptions request a maximized window (tested).

**T-223 Selection everywhere.** Spec 3.1, 6, 6.5; Q-94 (4), (14), (15), (16). Depends on T-222.

- Build: a selected element is drawn in the selection color whatever its state; an underconstrained or conflicting selected wall keeps that state as a thin outer halo, and the selection panel says it in words. A click in the 3D view on a ceiling or a roof selects it (they now give "nothing"). Roofs become an `Entity` and are selectable on the plan (a click inside the roof outline, stepping with slab, ceiling and space as T-217b does); the selection panel shows a selected roof's fields read-only (editing is T-230). "Frame selected" (button and the F key, inactive while a text box has focus) zooms the plan or the 3D view to the selection's extents with the Fit margin.
- Done when: a selected underconstrained wall's stroke is the selection color (tested on the drawn shapes); clicking a ceiling and the roof in the 3D view of the shop selects each and the panel names it (tested); a roof on the plan is selected by a click inside it (tested); Frame selected puts the whole selected element on screen and nothing changes without a selection (tested in both views).

**T-224 Walls drawn separately join.** Spec 6, 6.1, 3.1, 5.3; Q-94 (10). Depends on T-223.

- Build: the wall tool reuses an existing node when a click lands on it (within the 8 px reference snap of T-202c): the run starts, passes through or ends at that node instead of creating a new one at the same place, so two runs that meet at a corner share the node and core joins them as an L (6.1). The node under the pointer is highlighted while drawing. A run's first point on an existing node and its last point back on its own first point both work as before. Nodes are not a selection of their own: their x and y are solved (6), so there is nothing to edit on one. They are picked by the wall tool here and by the Dimension tool in T-225.
- Done when: two runs drawn one after the other, the second starting at the first's end, commit with one shared node and an L join, with no WallOverlap violation (tested through the app); a rectangle drawn as two L-shaped runs equals one drawn in a single run apart from ids and labels (tested on wall footprints).

**T-225 Dimensions to wall ends.** Spec 6.2, 7.1, 7.3; Q-94 (5). Depends on T-224.

- Build: the Dimension tool's `pick` gains Node: near a wall's end (within tolerance of the node, along the wall's axis), the pick is the node with the wall's along axis, named "W-xxx end at node_a/node_b". Its highlight (T-204c) is drawn across the wall's end. A Distance, Fixed or Align to it moves the wall along its own axis; a wall end already set by a joining wall's face shows the resulting Conflict as any other.
- Done when: on the G-5 shed, a Distance from the inside face of the west wall to the free end of an interior wall moves that end by exactly the retyped difference (tested); the highlighted reference near a wall end is always what a click there picks (the T-204c proptest extended).

**T-226 Dimensions in the selection panel.** Spec 6.2, 7.1, 7.2; Q-94 (8). Depends on T-225.

- Build: the selection panel lists, for a selected wall, its length (derived, with ~ when off the grid), thickness and height or top; for every selected element, each constraint naming one of its references, with kind, the other reference, value and Driving or Reference. A row's value can be retyped (SetConstraintValue, parser echo, review panel, as T-214), and clicking a row selects that dimension on the plan.
- Done when: selecting a wall of the T-203 room lists exactly the constraints naming it (tested); retyping a value there gives the same proposal as double-clicking the dimension on the plan (tested).

**T-227 Wall thickness where the user is.** Spec 6.1, 6.4, 7.4; Q-78 (x); Q-94 (7). Depends on T-226.

- Build: the wall tool gets a "Thickness" box beside Existing: blank draws catalog walls (Proposed) as now, a typed value draws them at that total with the core layer taking the rest, UserStated (the T-203 rule). A selected wall (or several of the same layer set) gets a Thickness box in the selection panel proposing SetWallLayers for those walls only. The Required parameters panel keeps its name and shows only values that still need the user: each `required_parameters()` item once, no row for a value already UserStated and no wall group whose layers are all stated, each in a sentence ("W-003 thickness: 4 1/2 in proposed, type a value to confirm it") with a Select button. The layer-group editor moves into a "Wall layers" part of the panel, collapsed by default.
- Done when: drawing the G-5 shed with 6" in the Thickness box commits four walls whose total thickness is 6" UserStated and leaves no wall-thickness row in the panel (tested through the app); every row shown corresponds to one `required_parameters()` item and stating its value removes it (tested); setting a selected wall's thickness changes only that wall (tested); each row's Select button selects its entity (tested).

**T-228 Default roof pitch.** Spec 6.4, 6.5, 7.4; Q-91 (b). Depends on T-227.

- Build: the defaults catalog gains a roof pitch of 3:12 and its version increases. A roof given neither pitch nor low-edge height takes the catalog pitch with source Proposed, so geometry, the 3D view and every export build a provisional roof, and the roof is listed among the Proposed items (7.4). The Required parameters row for it becomes a proposed default instead of "needs a value". The Shed roof form's note about a blank pitch is removed. Schemas and golden files regenerate and each diff is reviewed by hand.
- Done when: a roof created with no pitch and no low edge builds a 3D model and a GLB with a 3:12 slope, Proposed (tested); stating a pitch or a low edge clears the Proposed item (tested); the shop and L-room fixtures' geometry and exports are unchanged; `a_roof_missing_its_pitch_shows_in_the_interview_panel` is updated to the proposed default.

**T-229 Walls under a roof.** Spec 6.1, 6.5, 8.2; DEC-6; Q-92 (1), (2); Q-94 (17). Depends on T-228.

- Build: the arguments, apply, echo, CLI schemas and tests for `SetWallTop {wall, top}` (top Storey, Height or Roof, a height stored UserStated on the 1/16 in grid), recorded as DEC-22 for owner approval. It sets the same `WallTop::Roof` that DEC-6 added and the fixtures use, and the geometry that closes the gap between wall tops and the roof underside is unchanged. The fixtures can use it only because their scripts create the roof, with an explicit footprint, before its walls in one apply; in the app the walls exist first, since the roof's footprint comes from their space, so a command that sets the top afterwards is the missing piece. A Roof top naming a roof that does not exist is refused; one whose roof does not reach the wall raises the DEC-6 violations in the proposal. In the app, a selected wall gets a Top choice (storey, height, follows roof), and the Shed roof form gets "Walls follow the roof", checked by default, which adds SetWallTop for each wall bounding the space under the footprint in the same proposal.
- Done when: entering the shop's extension roof in the app with the box checked gives the three extension walls `top: Roof` equal to the fixture's, with no gap between wall tops and roof underside (the T-122b nanometer test, run on the app's document); undo restores the document byte-identically; each refusal has a test.

**T-230 Editing a roof.** Spec 6.5, 7.4, 8.2; DEC-19, DEC-20; Q-94 (17). Depends on T-229.

- Build: the arguments, apply, echo, CLI schemas and tests for `SetRoof {roof, high_edge_height, low_edge_height, pitch, overhang, thickness, fascia_depth}`, modelled on SetSlab and SetCeiling (DEC-19): each field optional, at least one given, lengths UserStated on the 1/16 in grid, recorded as DEC-23 for owner approval. Footprint, slope direction and ledger are not edited (delete and redraw). Giving a pitch clears a stated low edge and the reverse, as CreateRoof resolves them. `propose` re-derives the roof, so a non-positive thickness is an error in the proposal, never a panic. In the app, the selected roof's fields (T-223) become editable rows with parser echo and a "Change roof" button through the review panel; a blank box leaves that field unchanged, as for slabs and ceilings.
- Done when: retyping each field in the app changes only that field (and the one it derives), and its source becomes UserStated (tested); walls following the roof follow the new slope (tested); undo restores byte-identically; a non-positive thickness is an error in the proposal (tested).

**T-231 Walls drawn into walls split them.** Spec 6.1, 7.7, 8.2; Q-94 (9). Depends on T-230.

- Build: when a drawn run's point lands on another wall's reference line away from its nodes, the proposal adds SplitWall for that wall at the point and the run uses the new node, so core makes a T join (6.1). A drawn segment that crosses a wall gets a node at the crossing and splits both, making an X. A segment collinear with and overlapping an existing wall is refused with the reason. Everything is one proposal through the review panel.
- Done when: the G-5 interior wall drawn from the north wall's line to the south wall's line commits with both hosts split and T joins at both ends, no WallOverlap violation (tested through the app); a crossing gives one X node (tested); an overlapping collinear segment proposes nothing and says why (tested).

**T-232 Unlimited 3D drag.** Spec 13.1; Q-94 (11). Depends on T-231.

- Build: while the pointer drags to orbit or look in the 3D view, the cursor is hidden and grabbed (egui's CursorGrab and CursorVisible commands) and the camera turns by the raw mouse motion, so a drag never stops at the window edge; release restores the cursor where the drag started. Measure and picking are unchanged.
- Done when: a drag delivering more raw motion than the window's width keeps turning the camera (tested on the camera from synthetic raw-motion events); the grab and visibility commands are sent on press and undone on release and on losing focus (tested).

**T-233 Recent projects and a folder picker.** Spec 3.1; Q-94 (18). Depends on T-232.

- Build: the top bar's project folder box gets "Browse…" (a native folder dialog) and a "Recent" menu of the last five projects opened, newest first, kept in a small JSON file in the user's app data folder (never inside a project). A recent entry whose folder is gone is shown disabled with the reason. The dialog crate, if one is added, goes in docs/DEPENDENCIES.md and passes `cargo deny check`.
- Done when: opening three projects lists them newest first after a restart of the app state (tested against a temporary settings file); a missing folder is disabled (tested); the recent-list file is the same bytes for the same list (tested).

**T-234 Esc leaves a tool.** Spec 3.1; Q-97 (1). Depends on T-233.

- Build: Esc steps back one level at a time, the same way in every tool. With a text box focused it only leaves the box. Otherwise, if the active tool holds something in progress (a wall run's points, a first or second pick, a room, opening, equipment or split draft, a calibration, a 3D measurement), Esc cancels that and the tool stays active; if nothing is in progress, Esc leaves the tool for Select (plan) or Orbit (3D) and the status line says which tool was left; with no tool active, Esc clears the selection. Esc never discards a pending proposal: that stays the review panel's Discard. One function decides what Esc does from the app state, so the plan, the 3D view and the side panel cannot disagree.
- Done when: for each plan tool (Draw walls, Dimension and each kind, Opening, Equipment, Room, Split, underlay calibration) and each 3D control (Walk, Measure, Section), Esc once cancels the work in progress and Esc again leaves the tool (tested through the app); Esc with nothing active clears the selection (tested); Esc with a pending proposal leaves it pending (tested); Esc in a text box changes no tool (tested).

**T-235 A one-line status bar.** Spec 3.1, 5.3; T-204b; Q-97 (2). Depends on T-234.

- Build: the status line is always one row of fixed height, so the bar never grows. The pointer coordinates sit at its right in a fixed-width slot; the mode's instruction and then the last message fill the rest, cut with "…" when they do not fit, the whole text shown on hover. Every mode's instruction is shortened to fit in one row at a window 1280 px wide beside the coordinates; the longer guidance moves to the hover text of the tool's button.
- Done when: the bottom bar's height is the same in every mode, in both views, and with a 500-character message (tested on the laid-out rects at 1280 px); the coordinates are fully on screen in every case (tested); each mode's instruction alone fits uncut at 1280 px (tested); the T-204b order (instruction, message, coordinates) holds (the T-204b test still passes).

**T-236 Side panel layout.** Spec 3.1, 8.3, 9.4; Q-97 (5), (6), (9). Depends on T-235.

- Build: the side panel opens at one quarter of the window's width (never under 300 px) and stays resizable. A pending proposal's review (T-204) is the first thing in the panel, above the selection, whenever one is pending. The wall tool's options, Existing and Thickness, move from the bottom bar to a "Draw walls" section at the top of the side panel (below a pending review), shown while the tool is active, as the Room, Opening and Equipment tools' forms already are; the bottom bar keeps only buttons. The Thickness hover text loses its run of spaces.
- Done when: at 1280 and 1920 px the panel opens 320 and 480 px wide (tested); with a proposal pending and a wall selected, the review's echo is drawn above the selection text (tested on text rects); with Draw walls active, Existing and Thickness are in the side panel and not in the bottom bar, and the T-227 drawing test still passes (tested); the bottom bar's buttons are in the same order as before less those two (tested).

**T-237 Keyboard shortcuts.** Spec 3.1; Q-97 (7). Depends on T-236.

- Build: one table of shortcuts, from which both the key handling and the hover texts are built. Plan: W Draw walls, D Dimension, O Opening, E Equipment, R Room, S Split (a wall selected), P Phases. Both views: 3 toggles the plan and 3D view, Home Fit, F Frame selected (as now), Delete, Esc (T-234), Ctrl+Z, Ctrl+Y and Ctrl+Shift+Z (as now). 3D: O Orbit, W Walk, M Measure, X Section. A letter key acts only with no modifier, only in the view whose buttons show it, and never while a text box has focus. Each button's hover text ends with its key in parentheses, for example "Draw walls (W)".
- Done when: every key in the table activates exactly what its button does in that view (tested through the app, key against click); every button with a shortcut names it on hover, and the names are built from the table (tested); no key acts while a text box has focus or with a modifier held (tested); no two shortcuts in one view share a key (tested).

**T-238 Dashed dimensions.** Spec 5.3, 7.1; T-204d, T-214; Q-97 (3). Depends on T-237.

- Build: dimension lines and extension lines are drawn dashed, so they never read as walls. Driving dimensions are dashed in ink with their value; Reference dimensions keep the gray and the value in parentheses; Align uses a dotted pattern; Fixed keeps its origin dot; conflicting and selected dimensions keep their colors. Walls stay solid; demolished walls keep their dashed red outline (6.7), which differs from dimensions by color and by its filled footprint. The Phases legend shows the patterns.
- Done when: every dimension and extension line drawn for the shop fixture is a dashed shape and no wall outline except a demolished one is (tested on the drawn shapes); Driving, Reference and Align differ by pattern or color (tested); dimension layout and hit rects are unchanged (the T-204d layout test still passes).

T-239 to T-244 make `cargo xtask check` faster. Measured on 2026-12-01 with a warm cache, it took 13.7 min: running the workspace tests took 873 s, of which archviz-app's unit tests took 779 s, xtask's 55 s and archviz-cli's tests/fixtures.rs 20 s; every other step took under 3 s. After touching crates/core/src/lib.rs, the release build of core's lib tests took another 99 s and the release build of xtask's tests 17 s. Each task records the times before and after in its docs/PROGRESS.md line.

**T-239 Optimized test builds.** Spec 13.2; T-003, T-199b; REVIEW-1 M-5. Depends on T-238.

- Build: the root Cargo.toml's dev profile, which `cargo test` and `cargo clippy` use, builds workspace crates at opt-level 1 and every dependency at opt-level 2 (`[profile.dev.package."*"]`), and states `debug-assertions = true` and `overflow-checks = true` so every test build keeps panicking on overflow. Measured on 2026-12-01 in a separate target directory: archviz-app's tests fell from 779 s to 131 s and all passed; dependencies at opt-level 2 alone gave little, so the gain comes from the workspace crates. Also record the time of `cargo test --workspace --locked --no-run` after touching crates/core/src/lib.rs (56 s before). If that rebuild more than doubles, stop and write docs/QUESTIONS.md with the numbers and the alternative of setting the levels on `[profile.test]` only.
- Done when: an xtask test fails if the root Cargo.toml's dev profile turns off overflow checks or debug assertions (tested); `cargo xtask check` passes; archviz-app's tests finish in under 180 s on the owner's machine, with the before and after times recorded.

**T-240 No app test over 10 seconds.** Spec 13.2; T-234, T-236, T-237. Depends on T-239.

- Build: app tests that loop over a table and open the shop or a fresh project for every row are split so the test harness runs the rows in parallel, or open the fixture once and reuse a clone of it for every row. The slowest on 2026-12-01, under parallel load: `shortcuts::every_key_does_what_its_button_does` 589 s, `shortcuts::no_key_acts_in_a_text_box_or_with_a_modifier` 312 s, `escape::esc_cancels_the_work_then_leaves_each_plan_tool` 255 s, `bar_ui::the_side_panel_opens_a_quarter_of_the_window_wide` 162 s. Every case each test checked before is still checked; no test is deleted or marked `#[ignore]`.
- Done when: with T-239's profile, no archviz-app test takes more than 10 s when run alone (measured with `--report-time` and listed in the PROGRESS line); each split table test still visits every row of its table (tested on the row count); archviz-app's test run is faster than after T-239, with both times recorded.

**T-241 One release build for the timing and overflow steps.** Spec 7.3; T-198, T-199b. Depends on T-240.

- Build: `cargo xtask check` builds the release test binaries for the solver timing step (`-p archviz-xtask`) and the overflow step (`-p archviz-core --lib`) in one cargo invocation before running either, so cargo builds them in parallel. The two steps then run their tests with the same package selection, so feature unification matches and nothing rebuilds, and they judge the output exactly as before.
- Done when: the build and run arguments come from one function, which is tested; the timing and overflow steps still fail when their test is missing, does not run or fails (their existing tests still pass); after touching crates/core/src/lib.rs, the release part of the check takes less than the 116 s it took before, with both times recorded.

**T-242 CI caches builds.** Spec 13.2; T-004. Depends on T-241.

- Build: .github/workflows/ci.yml restores and saves the cargo registry and `target` with `Swatinem/rust-cache` pinned to a release, keyed on Cargo.lock and rust-toolchain.toml, before `cargo xtask check`. Today only cargo-deny is cached, so every push compiles everything from scratch.
- Done when: a second push with no dependency change restores the cache (shown in the CI log) and its `cargo xtask check` step is faster than the first, with both times recorded; CI is green.

**T-243 Cheap checks first.** T-003. Depends on T-242.

- Build: `cargo xtask check` runs `cargo deny check` right after fmt, before clippy and the tests, so a license or advisory failure shows in seconds. Nothing else changes: the same steps run, and each failure is reported as before.
- Done when: the step order is one list in xtask that a test reads (tested: float lint, fmt and cargo deny come before clippy and the tests, and every step from before is still in it).

**T-244 The xtask and cli tests under 10 seconds each.** Spec 13.2; T-105, T-122. Depends on T-243.

- Build: with T-239's profile, measure xtask's tests (55 s on 2026-12-01) and archviz-cli's tests/fixtures.rs (20 s). Each test that still takes over 10 s is made faster in the way T-240 does: split into parallel cases or reuse a built fixture. Child processes and release builds that a test needs for what it proves (the determinism child, T-105) stay.
- Done when: no xtask or archviz-cli test takes more than 10 s when run alone, or the PROGRESS line names each one that must and says why; every case each test checked before is still checked; before and after times recorded.

**T-245 Pending changes shown on the plan.** Spec 3.1, 8.3, 9.4, P2; Q-97 (4). Depends on T-244.

- Build: while a proposal is pending, the plan draws the document the proposal would produce, built by core's `apply` on a copy of the session's document (the app computes no geometry, P2): added and changed elements in a "proposed" color with a light fill, removed elements as dashed ghosts, and the committed position of a moved or changed element faded beneath. The review panel shows a one-line legend. A proposal core cannot apply draws nothing extra, and the review panel says the preview is unavailable and why. Confirm, Discard and Undo return the plan to its normal drawing. The 3D view is unchanged (Q-97 (4)).
- Done when: drawing the G-5 shed's rectangle shows its four walls in the proposed color before Confirm and none in the normal color (tested on the drawn shapes); a pending Delete of a wall shows it as a dashed ghost (tested); a pending dimension change shows the wall at its new and its old position (tested); Discard leaves the drawn shapes equal to those before the proposal (tested); the preview of a proposal equals, in geometry, the plan drawn after it is confirmed (tested).

**T-246 Slabs under the walls.** Spec 6, 6.1, 6.4, 7.7, 8.2; DEC-5, DEC-19; Q-67; Q-85 (2); Q-97 (10). Depends on T-245.

- Build: the Room tool's floor slab uses `FromSpaces` (DEC-5), so it runs out to the bounding walls' far faces instead of stopping at their inner faces; ceilings keep `FromSpace`. To keep one slab per contiguous floor, as the fixtures have, core gains, drafted as DEC-24 for owner approval: `SetSlab` takes an optional `spaces` (only on a `FromSpaces` slab, at least one space, each on the slab's storey), and DeleteEntity drops a removed space from a `FromSpaces` slab that keeps other spaces, listing the slab as a consequence, and removes the slab with its last space (both were refused before, Q-85 (2)). The Room tool adds the new space to an existing `FromSpaces` slab on the storey when the two share a bounding wall and the new slab's thickness and elevation (typed or catalog) equal that slab's; otherwise it creates a new one. Slabs already made with `FromSpace` are left as they are. Schemas and golden files regenerate and each diff is reviewed by hand. This supersedes T-217's "the slab's outline equals the walls' inner faces".
- Done when: a room made in the G-5 shed has a slab whose outline is the walls' outer faces (tested in the app and in the GLB); the shed with its interior wall, made into two rooms, has one slab spanning both and the interior wall (tested); deleting one of the two rooms leaves the slab over the other room and its walls only, and deleting the other removes it (tested); undo restores byte-identically (tested); `SetSlab` spaces on a `FromSpace` slab, an empty list and a space on another storey are each refused (tested); the shop and L-room fixtures' geometry and exports are unchanged.

**T-247 Selecting, deleting and refitting a room.** Spec 3.1, 6, 8.3; T-217, T-217b, T-223; Q-97 (8). Depends on T-246.

- Build: a click inside a space selects it even when it has no slab or roof: `pick` returns the slab, then the ceiling, then the space, then the roof under the point, and repeated clicks step through all of them (T-223's cycling, extended to start from any of them). The status line says that another click selects the next. A selected space's panel names what Delete removes (the space, its `FromSpace` ceiling and, by T-246, its share of the slab). The Room tool, clicked inside an existing space, offers that space's missing parts instead of a new space: "Floor slab" and "Ceiling" boxes for whichever it lacks, with no name box and no CreateSpace, and says so when it lacks neither. A disabled Propose always says why beside it, a blank name included.
- Done when: in the G-5 shed with its slab and ceiling deleted, a click inside selects the space and Delete removes it (tested through the app), after which the Room tool clicked there proposes a new space; with only the slab deleted, the Room tool proposes exactly one CreateSlab naming the existing space and no CreateSpace (tested); every case in which Propose is disabled shows a reason (tested); clicks stepping through slab, ceiling, space and roof on the shop visit each once and return to the first (tested).

**T-248 No sill on doors.** Spec 6, 8.2; T-215, T-215b; Q-101 (1). Depends on T-247.

- Build: the Opening tool's form and a selected opening's fields show no Sill box or sill line for a door; windows and cased openings keep it. A sill typed for a window and still in the draft when the kind becomes Door is not sent. Core, schemas and echo text are unchanged.
- Done when: the door form and a selected door draw no "Sill" text while window and cased opening do (tested on the drawn text); a door proposed after a window sill was typed has the catalog sill, Proposed (tested).

**T-249 Deleting a shed roof.** Spec 6.5, 8.2, 8.3; T-209b, T-229, T-230, DEC-22; Q-101 (2). Depends on T-248.

- Build: Delete on a roof that walls follow is refused today (InUse), and "Walls follow the roof" is checked by default, so a roof made in the app normally cannot be deleted. The app proposes, as one transaction, a SetWallTop to the storey height for each wall whose top is that roof, then DeleteEntity; the review lists every wall changed, and the status line's Delete text says the same before the key is pressed. No core command changes. A selected space with a roof over it gets a "Select roof" button, so the roof's fields do not depend on click cycling. Every Delete refusal the app shows names entities by label or kind, never by id.
- Done when: in the G-5 shed with a shed roof that its walls follow, selecting the roof and pressing Delete opens a review naming those walls; Confirm removes the roof and sets their tops to the storey height; one Undo restores the document byte for byte (tested through the app); a roof no wall follows is deleted as before; "Select roof" selects it (tested); no refusal text contains a UUID (tested on a refused Delete of an element type and of a space under a roof).

**T-250 A pending proposal is hard to miss.** Spec 3.1, 8.3, 9.4; T-204, T-236, T-245; Q-101 (3), (7). Depends on T-249.

- Build: while a proposal is pending, the review is drawn in a frame in the plan's proposed color, with Confirm and Discard directly under the echo text so they are on screen without scrolling; the other review sections follow. A second proposal no longer replaces the pending one silently (today `hold` overwrites it, for example a Default unit click while "Storey and origin datum" waits): the app refuses it, says to Confirm or Discard the named proposal first, and keeps what was typed or drafted. The review's own choices (accept, pick, make reference) still re-propose in place. Confirm stays a click; nothing new commits by itself except as the setting below already allows. Also review what "Commit unambiguous proposals without review" treats as unambiguous, since the owner finds that changes which seem not to need review still ask (Q-101 (7)). List the common app edits (draw walls, thickness, opening, move or retype, dimension, equipment, room, delete, storey and unit settings), run each with the box on, and record in docs/PROGRESS.md which commit, which ask, and why. With the box on, a review that still asks says why in one line (for example "Asks because: 2 Proposed values, 1 other element moves"). Fix only behaviour that departs from spec 9.4. If the rule itself looks too strict, change nothing and write the options in docs/QUESTIONS.md; a looser rule needs the owner and a docs/DECISIONS.md entry.
- Done when: with a long proposal pending at 1280 x 720, the Confirm and Discard rects are on screen and above the first review section (tested); with a proposal pending, the Default unit buttons, a tool's Propose, a wall run and Delete each leave it unchanged, show the message and keep the draft (tested); after Discard the same action proposes (tested); a table test pins, for each listed edit, whether it commits with the box on and the reasons shown when it does not.

**T-251 Names on the plan.** Spec 3.1, 5.3; T-216, T-217; Q-101 (4). Depends on T-250.

- Build: the plan draws each space's name inside its outline, and labels equipment with its element type's name in place of EQ-001. Two items of one type show the same name; the selection panel and status line name an item as name and label ("Band saw (EQ-001)"). Wall labels, echo text, exports and stored labels are unchanged.
- Done when: the shop plan draws every space name and every equipment type name and no "EQ-" text (tested on the drawn text); selecting an item shows its name and label (tested); a pending new room shows its name on the plan (tested).

**T-252 Openings by two clicks, with a live preview.** Spec 3.1, 6, 6.2, 8.3, P2; T-215, T-215b, T-245, T-248; Q-101 (6). Depends on T-251.

- Build: in the Opening tool, a click on a wall sets one side of the opening and a second click on the same wall sets the other, in either order. Both are snapped as the one click is today, and the distance between them fills the Width box (UserStated), which can be retyped, keeping the first side. Between the clicks the plan shows the opening from the first side to the pointer, with its width. While the second side is awaited a click on the host is that side even on a reference; re-picking the reference works afterwards, as now. A second click on another wall starts again there, as does a third click. Proposing after one click keeps today's behaviour (catalog width). Esc drops the second side, then the first, then leaves the tool. The draft is drawn on the plan in the proposed color and follows every change to kind, reference, anchor, offset and sizes; so is a selected opening while its offset or size boxes hold a change. The drawn geometry comes from core's apply on a copy of the document (as T-245), never from app arithmetic; while the fields do not parse or core cannot apply them, the last preview is removed and the panel says why. Nothing commits without Confirm.
- Done when: two clicks in either order give the same CreateOpening, its edges at the two snapped points (tested through the app); the preview equals, in geometry, the plan after Confirm for a new opening, a retyped offset and a resize (tested); changing each field changes the drawn preview (tested); one click followed by Propose gives the same command as before (tested); the Esc steps are tested; the shop openings test (T-215) still passes.

**T-253 Drawn splits add no dimension.** Spec 6.1, 6.2, 7.3, 8.2, 8.3, P2; T-210, T-231; Q-85 (4), Q-105 (1). Depends on T-208.

- Build: SplitWall gains an optional `keep_length`, default true, with which it does what it does now. With false it adds no Distance to the new node, except when the split re-points an opening or wall-mounted occurrence from the split-off end node to the new node: then the dimension is added as now, so the element cannot move with the drawn wall, and the echo says why. A command with `keep_length` omitted serializes as before. The app sends false for the splits a drawn run makes (T-231); the Split tool (T-210b), the CLI and the agent are unchanged unless they set it. The CLI schemas gain the field only. Walkthrough page "2. The inside wall" loses its Conflicts paragraph. Splits already committed keep their dimensions.
- Done when: on the G-5 shed, drawing the inside wall adds no constraint, and the 6'-0" dimension and its retype to 6'-6" each commit with no conflict (the walkthrough shed test, with no Make reference press); a drawn split that re-points an element keeps the dimension, its echo says why, and the element keeps its exact world position (tested); undo restores the document byte for byte (tested); the T-210 and T-210b tests pass unchanged.

**T-208 Usability pass.** Depends on T-202b, T-203 to T-207, T-204b to T-204d, T-209 to T-219 (with T-209b, T-210b, T-213b, T-215b and T-217b), T-220 to T-252 and gate G-5. Runs after T-252, not in ID order (Q-85 (9), Q-86 (11), Q-94, Q-97, Q-101).

- Build: fix the top issues found at G-5 that T-220 to T-252 do not cover, and add a first-run walkthrough. The walkthrough covers at least what G-5 found unclear (Q-101 (5)): nothing changes until Confirm, including the first storey and origin datum and the default unit; where the review appears; Esc leaves a tool so things can be selected; walls stay orange until dimensions tie them to each other and to the origin datum; which required parameters can be left Proposed.
- Done when: a non-expert completes the shop slice without help, confirmed by you.

**T-280 A failed log write changes nothing.** Spec 3.1, 8.4; REVIEW-2 C-1. Depends on T-253.

- Build: a commit, undo or redo whose log append fails leaves the in-memory project exactly as it was: the version, document, baseline and undo and redo stacks. The next successful append continues the sequence. This holds in the CLI, the host and the app, which say that nothing was saved. If the write reached the disk but could not be synced, the next append overwrites it, as a torn line is overwritten now.
- Done when: with log.jsonl made unwritable, a commit, an undo and a redo each return IO and leave the history unchanged (tested); after the file is writable again, further commits succeed and the project reopens at the expected version and document, byte for byte (tested); through the app, the failed change is not drawn (tested).

**T-281 Measured demotion does not depend on ids.** Spec 7.3, 7.5, P2; REVIEW-2 H-1; Q-106. Depends on T-280 and the answer to Q-106.

- Build: the rule Q-106 settles for which of two disagreeing Measured constraints is demoted, recorded in docs/DECISIONS.md where it adds to 7.5. No outcome of the rule depends on constraint ids. A proposal that moves geometry because of a demotion lists what moves as consequences, so auto_commit_unambiguous asks. Documents already committed solve as before.
- Done when: the same commands with different ids give the same geometry and the same demoted dimension (proptest over ids and values within tolerance); under the answered rule the case in REVIEW-2 H-1 behaves as stated (tested in core and through the app with auto-commit on); shuffled insertion still gives identical solver results; golden file changes, if any, are reviewed by hand.

**T-282 The residual of a demoted measurement is shown.** Spec 7.2, 7.5; REVIEW-2 H-2. Depends on T-281.

- Build: a proposal that demotes a Measured constraint says so in the review: both dimensions as the echo names them, the typed value, the computed value and the residual, from core's constraint report. auto_commit_unambiguous does not commit such a proposal. A Reference Distance keeps its typed value and shows value, computed and residual when selected on the plan and in the selection panel's Dimensions row; on the plan it stays in parentheses. The residual is computed in core, not in the app.
- Done when: the review of a disagreeing Measured dimension shows the residual in feet-inches (tested through the app); the committed Reference dimension shows its typed value and residual when selected (tested); with auto-commit on the proposal waits and says why (tested); a zero residual says so rather than nothing (tested).

**T-283 No panic on large input.** Spec 5.5; CLAUDE.md (no panics on bad input); REVIEW-2 H-3. Depends on T-280.

- Build: every coordinate and length a command gives is limited to a magnitude of 10^15 nm (about 621 miles), refused as InvalidArguments beyond it. The area sums (space.rs, geometry.rs) and the export arithmetic (dxf.rs and any other found by the proptest) use checked operations and return errors, so a document committed before the limit still cannot panic anything.
- Done when: a proptest over the whole i64 range of every command's coordinate and length arguments finds no panic in propose or in any export; the two REVIEW-2 H-3 cases each have a test; a hand-built document outside the limit makes each export return an error (tested); golden files are unchanged.

**T-284 Export from the app and the CLI.** Spec 5.4, 7.4, 11.1, 11.3, 13.1, P7; REVIEW-2 H-4. Depends on T-283.

- Build: a CLI `export` subcommand taking a format (dxf, glb or scene_package) and a destination, with request and response schemas, and an Export button in the app that offers the same three through the folder picker (T-233). Both go through the command API and the existing pure writers. An existing file or a used folder is not overwritten. A provisional model's export says it is provisional and how many Proposed items it lists. Exporting changes nothing in the project.
- Done when: a project built in the app exports byte-identical files from the app, the CLI and the writers called directly (tested); the shop built through the CLI gives the fixture's golden DXF, GLB and Scene Package hashes (tested); each refusal has a test; the log and document are unchanged by an export (tested).

**T-285 A half turn never states an off-grid value.** Spec 5.3, 6.4, 8.2; REVIEW-2 M-1; T-211. Depends on T-284.

- Build: when a command rewrites a user-stated constraint value and the result is off the 1/16 in grid, the value's source becomes Derived and the echo names the dimension and shows it with ~. A result on the grid keeps its source. Check every command that rewrites a value (rotate, split, merge) and apply the same rule.
- Done when: the REVIEW-2 M-1 case commits with source Derived and the echo says so (tested); after any rotation, split or merge, every user-stated value is on the grid (proptest over off-grid declared sizes); four quarter turns still give back the original document, sources included (tested).

**T-286 Refuse nonsensical values.** Spec 5.3, 6.5, 7.4, 7.7, 8.2; REVIEW-2 M-2. Depends on T-283.

- Build: refuse as InvalidArguments, in the command that gives them: a negative constraint tolerance; a roof high edge height of zero or less; a stated low edge height not below the high edge; an off-grid CreateSpace seed (as SetSpace does now). A roof, ceiling or slab size that a command accepts must export: a command whose result the GLB or Scene Package writer would refuse is refused. Documents already committed still open.
- Done when: each row of the REVIEW-2 M-2 table has a test of its refusal, with a message naming the argument; every document a proptest of set_roof, set_ceiling and set_slab can commit exports (tested); the shop and L-room fixtures are unchanged.

**T-287 Bounded input and messages.** Spec 3.1, 9.6, 9.8; REVIEW-2 M-3; DEC-9. Depends on T-286.

- Build: the host reads at most 16 MiB for a request line and gives up on a client that has not sent one within 10 s, before parsing or checking the token. Names and other free text given by commands are limited to 200 characters. An error message quotes at most 200 characters of input and is at most 8 KB. CLI query paging stays deferred (DEC-9). A project holding a longer name still opens.
- Done when: an oversized line and a silent client are each refused or dropped while another client is served (tested); a 201-character name is refused and 200 accepted for every command with free text (table test); the 200,000-character cases of REVIEW-2 M-3 give responses under 8 KB (tested).

**T-288 Measure on the plan.** Spec 5.3, 6.2, 13.1; REVIEW-2 M-4. Depends on T-287.

- Build: a Measure tool in the plan view: two picks, each a reference or a snapped point as the other tools pick them, show the distance in X, in Y and straight, in feet-inches, with ~ when off the grid. Straight-line distance is computed in core with integer arithmetic. Nothing is proposed or stored. Esc and a shortcut as for the other tools.
- Done when: measuring a known wall length and a known diagonal of the T-203 room reads exactly (tested through the app); the project is unchanged (tested); the Esc and shortcut table tests include the tool.

**T-289 A numeric report after every commit.** Spec 5.3, 8.4, 13.1; REVIEW-2 M-4. Depends on T-288.

- Build: after every commit, auto-commit, undo and redo, the side panel shows what changed: each entity by label or name, each changed length before and after with the difference, in feet-inches, from core's diff. The report of the last change stays until the next one or until closed. Changes made through the CLI while the app is open are reported the same way.
- Done when: retyping a dimension reports the moved wall's old and new positions and the difference (tested through the app); an auto-committed edit, an undo and a CLI commit each report (tested); no UUID appears in a report (tested).

**T-290 User assertions.** Spec 7.1, 7.7, 13.1; REVIEW-2 M-4. Depends on T-289.

- Build: in the app, add a minimum clearance between two items, or an item and a wall, as a MinClearance constraint through the normal review (for example aisle width at least 36 in). A list shows every assertion with its required and actual clearance, met or not, after each commit. Assertions are selected and removed like dimensions. Other kinds of assertion are not part of this task.
- Done when: a 36 in aisle in the shop can be added, is reported met, and is reported unmet with the actual clearance after an item is moved into it (tested through the app); the unmet one blocks commit unless accepted, as any violation (tested); Delete removes it (tested).

**T-291 Diagonal checks and out-of-square, core.** Spec 7.1, 7.2, 7.8; REVIEW-2 M-5; Q-108. Depends on T-290 and the answer to Q-108.

- Build: as Q-108 settles: a diagonal measurement between two references, always Reference, with a tolerance; its computed length and residual from integer arithmetic; a warning when a residual exceeds the tolerance, stating the amount and that v1 idealizes the building as orthogonal; the question of which wall faces are true, and storage of the answer; the flag on new work tying into an out-of-square wall. Record the new constraint kind in docs/DECISIONS.md.
- Done when: a rectangle with a diagonal 1 in long warns with that residual and one within tolerance does not (tested); the diagonal never moves geometry (proptest); computed lengths are exact to the nanometer rounding rule of 5.1 (tested); serialization round-trips and existing golden files are unchanged.

**T-292 Diagonal checks and out-of-square, app.** Spec 6.2, 7.8; REVIEW-2 M-5; Q-108. Depends on T-291.

- Build: enter a diagonal in the Dimension tool by two picks and a typed length; draw it on the plan with its residual; show the out-of-square warning and ask which wall faces are true; show the flag with its gap or overlap on affected new walls.
- Done when: a diagonal entered in the app appears with its residual (tested); the warning, the choice of true faces and the flag on a tied-in new wall each have a test through the app; every message uses feet-inches.

**T-293 Transcribed dimensions are confirmed.** Spec 6.6, 9.4; REVIEW-2 M-6; Q-107. Depends on T-282 and the answer to Q-107.

- Build: as Q-107 settles. Under its recommendation: auto_commit_unambiguous never commits a proposal that adds or changes a constraint with provenance Transcribed, and the review says why.
- Done when: with auto-commit on, a transcribed dimension waits for Confirm and says why, and the same dimension not transcribed commits as before (tested through the app); the T-250 table test includes both.

**T-294 Drawn splits are ordered by position.** Spec P2, 6.1, 8.2; REVIEW-2 M-8; T-231. Depends on T-253.

- Build: the splits and new walls a drawn run proposes are ordered by geometry (position along the run, then wall coordinates), never by wall id, so new labels are the same for the same drawing.
- Done when: a run that splits several walls, including crossings at equal distance, gives the same commands and the same labels on rooms built with different ids (proptest); the T-224 and T-231 tests pass unchanged.

**T-295 genesis.json is synced.** Spec 8.4; REVIEW-2 M-9. Depends on T-280.

- Build: creating a project syncs genesis.json to disk before the log is created, through the same helper that writes and syncs the log.
- Done when: a test of the helper shows that creating a project syncs both files, genesis first; creating over an existing project is still refused; the cli tests pass unchanged.

## 8. Phase 3: Agent

Phase 3 builds the tool surface first, proves it through an existing harness over MCP, and only then adds the built-in agent. Exit: T-301 to T-308 done and the S-5 thresholds met, or pivot trigger 3 applied. T-380 to T-390 close the findings of docs/REVIEW-3.md and must be done before the phase-3 tag (section 11). T-332b (done, owner to read docs/USABILITY-2.md) and T-334 to T-338 (drafted from docs/USABILITY-1.md and USABILITY-2.md, awaiting the owner's approval) follow T-332. T-320 to T-333 act on the owner feedback in docs/FEEDBACK-3.md and Q-124; T-320 to T-332 are also done before the tag, and T-333 is an owner gate that does not block it, and neither do its implementation tasks T-333a to T-333f and the review tasks T-333g to T-333m (DEC-58).

**T-301 Query tools.** Spec 9.1, 9.8. Depends on T-117.

- Build: get\_scene\_summary (counts and a region index), get\_entity, find\_entities (region, type, label, nearest to selection), measure, list\_violations and required\_parameters. Every result is bounded to 8 KB with pagination, and strings that came from outside the project are marked untrusted.
- Done when: a 500-element fixture stays within the bound, pagination is tested, and untrusted strings carry the marker.

**T-302 Reference and direction resolution.** Spec 9.1, 9.2, 9.3. Depends on T-206, T-301.

- Build: get\_view\_context (9.1); resolve\_reference (candidates with confidence) and resolve\_direction as written in 9.3: the camera right vector snapped to the nearest world axis, ambiguous when the minor to major component ratio exceeds 0.7, compass terms only when the user uses them, along-the-wall without a target ambiguous, toward X relative to the named entity.
- Done when: get\_view\_context returns the view context it is given (tested), and tests cover mirrored views, diagonal views and each ambiguity kind.

**T-303 Edit tools and echo.** Spec 8.3, 9.4. Depends on T-112, T-302.

- Build: propose\_edit, discard\_proposal, commit\_proposal (returns pending\_confirmation until the user confirms in the app), undo, redo and apply\_operator, plus the canonical echo-text renderer.
- Done when: echo text for every v1 command matches golden strings, and commit without confirmation is impossible under default settings. ApplyOperator and RemoveOperator get their arguments in T-506, which adds their goldens; until then apply\_operator covers clearance\_resolve only (Q-85 (7)).

**T-304 MCP server.** Spec 9.5, 9.6, C3. Depends on T-301, T-303.

- Build: a stdio MCP server exposing every tool, with JSON Schema validation, tier gating T0 to T4, no shell execution, and path confinement to the project directory.
- Done when: an external harness (Claude Code) lists and calls every tool, and a fuzz test shows invalid inputs are rejected before reaching core.

**T-304b App confirms agent proposals and reports the view.** Spec 9.1 (get\_view\_context), 9.3, 9.4, 3.1; DEC-28. Depends on T-304.

- Build: in crates/app, a panel listing the agent's pending proposals (`Shared::pending_proposals`: id, echo text, confirmed or not, stale ones marked) with Confirm (`edit.confirm`, the only place a proposal is confirmed) and Discard; the panel says confirming does not commit, the agent still calls commit\_proposal. The app reports the user's view to `Shared::view` from the plan view (frame plan) and the 3D viewer (camera pose), with the sorted selection and the hovered entity, so get\_view\_context, resolve\_reference and resolve\_direction answer. A commit made through the host refreshes the plan view as a CLI commit does. No business logic in the app.
- Done when: an agent proposal appears in the panel with its echo; after Confirm, commit\_proposal through `Attached` returns committed and the log holds the entry (tested); Discard removes it; get\_view\_context returns what the app reports in both plan and 3D views (tested); the session says whether it looked at the panel in the running window. Then gate G-15 can show a full propose, confirm, commit round trip from Claude Code.

**T-304c Tool schemas a client can read.** Spec 9.1, 9.6; DEC-28; G-15 finding. Depends on T-304.

- Build: the schemas the MCP server lists contain no `$ref` or `$defs`, and no tool's schema is only a top-level `oneOf`, because Claude Desktop drops both and shows `propose_edit` with `commands: {items: {}}` and `measure` and `apply_operator` with no properties. Every reference is inlined; a tool with variants (`measure`, `apply_operator`) lists the union of the variants' properties with a `kind` or `operator` field and a description naming each variant's required fields. Validation of a call stays against the full schema, as strict as now, so the flattened schema is only for listing. If the inlined `propose_edit` schema exceeds 64 KB, stop and write docs/QUESTIONS.md with options before choosing.
- Done when: a test shows no listed schema contains `$ref` or `$defs` and every listed tool has a non-empty `properties` object; a create\_node command and a measure call, each built from the listed schema alone, are accepted; the fuzz tests still show invalid input is rejected before core; the app is unchanged. Then gate G-15 (rerun from Claude Desktop, whose config is in docs/MCP.md).

**T-305 Evaluation harness.** Spec 9.7. Depends on T-304.

- Build: crates/eval with a case format (scene fixture, utterance, view context, expected resolved commands or expected clarification kind), a runner with a pluggable backend, five runs per case, the metrics from 9.7, a development and held-out split, and 40 starting cases covering ambiguous referents, approximate quantities, mirrored views and instructions hidden in asset names.
- Done when: the runner executes against a mock backend and reports every metric. Then gate G-6.

**T-306 Built-in agent.** Spec 9.5, D-17. Depends on T-305 and gate G-7.

- Build: the AgentBackend trait; an OpenAI adapter with a tool-use loop calling the same tool set in process; the API key read only from Windows Credential Manager; a data-egress disclosure; context-budget enforcement; a chat panel in the app.
- Done when: with a test key the agent completes three scripted edits and asks a clarifying question on an ambiguous one, and no key appears in logs (tested).

**T-307 Security hardening.** Spec 9.6. Depends on T-306.

- Build: untrusted-data marking end to end; a T3 allowlist and per-domain approval stub; a T4 approval flow stub with a spending cap; injection test cases in which instructions inside asset names or fetched text must not trigger a tier-escalating call without confirmation.
- Done when: every injection case passes, and no tool can write outside the project directory (tested).

**T-307b The rest of the evaluation set.** Spec 9.2, 9.7; Q-114. Depends on T-307.

- Build: 60 more cases, 30 development and 30 held-out, adding the kinds the first 40 lack (ReferenceSemantics, PolicyChoice, undo and redo, wall move, create) beside more of the four 9.7 names. The first 40 cases are not changed. The set version goes up. Where the case format cannot express a kind (undo and redo are not commands), extend the format and the runner. No tool description, prompt or resolution logic changes.
- Done when: the set has 100 cases, 50 in each half, with every added kind in both halves (tested); every expected command set proposes through core with no blocking ambiguity (tested); the runner reports `set_size_ok` against the oracle mock. Then gate G-16.

**T-308 Evaluation acceptance.** Spec 9.7, S-5; Q-114, DEC-31. Depends on T-307b and gate G-16.

- Build: the `ask_user` tool of DEC-31 in the built-in agent; an eval backend as an ignored test in archviz-agent, where each run starts a new project and conversation with the case as one user message, and the compared commands are those of the pending proposals in the order made. Then run the set five times per case against the pinned OpenAI model, tuning tool descriptions and resolution logic on development results only, never changing the held-out cases or reading their replies case by case, and record results in docs/DECISIONS.md. Report the token count of the first development pass before the first held-out run. The held-out half runs once per tuning round, at most two rounds.
- Done when: at least 95% of cases are correct in a majority of runs, at least 85% are correct in every run, and no run commits with an unresolved Referent or Direction ambiguity. Otherwise apply pivot trigger 3 from the spec.

**T-380 A proposal says what is wrong with it.** Spec 8.3, 8.7, 9.2, 9.8; REVIEW-3 H-1. Depends on T-308.

- Build: propose\_edit, apply\_operator, undo and redo return, besides the counts, the content behind them: each violation and conflict as list\_violations shows it, each ambiguity with its candidates (the constraint or opening id, its echo wording, and for a PolicyChoice the resulting dimensions), the flags, and the labels of the consequence entities. Lengths are feet-inches-fractions and stored strings are marked untrusted. The result stays within 8 KB; what does not fit is paged by a read tool for a pending proposal, listed in the tier table at T0. An agent can use a returned candidate id as `edit` or in `absorb`.
- Done when: the REVIEW-3 H-1 move of EQ-001 returns the violation it causes (tested); a ReferenceSemantics move returns both candidates, and a second call with one of them as `edit` commits after Confirm (tested); a PolicyChoice move returns each alternative with its dimensions (tested); a proposal with 500 violations stays within the bound on every page, and the pages hold each one once (tested); the MCP schema tests still pass.

**T-381 The panel shows the state of a proposal.** Spec 7.4, 8.7, 9.2, 9.4; REVIEW-3 H-1, M-4. Depends on T-380.

- Build: `PendingProposal` carries blocked, provisional, the violations, conflicts, flags, consequences and ambiguities of T-380. The Agent proposals panel shows them under the echo, says why a proposal cannot commit, and disables Confirm on a blocked one. `confirm` itself refuses a blocked proposal. The text "Confirm commits this." is shown only when it will. No business logic in the app.
- Done when: a blocked proposal shows its reason, Confirm is disabled and `Shared::confirm` refuses it (tested); a proposal with a PolicyChoice shows each alternative before Confirm (tested); a clean proposal looks and commits as now (tested); the session says whether it looked at the panel in the running window.

**T-382 Approximate values are flagged Proposed.** Spec 9.2, 9.4, 8.7, P6; REVIEW-3 H-2. Depends on T-380.

- Build: a motion and set\_constraint\_value take an optional `source`; absent means UserStated, so existing logs replay byte for byte. A Proposed value is stored on the dimension it sets, is echoed with (Proposed), raises a Magnitude ambiguity, is never auto-committed, and is listed by required\_parameters. A move committed with an untaken PolicyChoice marks the values it sets Proposed. The tool schemas and the built-in agent's prompt say when to set it. Evaluation cases with an approximate quantity expect it, and the set version goes up. Where the model cannot hold a source for a value a move sets, stop and write docs/QUESTIONS.md.
- Done when: an approximate move of a wall, an opening and an occurrence each echo (Proposed) and leave a Proposed value in the document (tested); a PolicyChoice move commits as Proposed (tested); inverse and undo still restore a byte-identical document (proptest); the existing fixtures and logs give unchanged bytes; golden diffs are reviewed by hand.

**T-383 The agent states lengths and positions as the user did.** Spec P2, 5.3, 9.1, 9.8; REVIEW-3 H-3. Depends on T-382.

- Build: first write docs/QUESTIONS.md with options and a recommendation, and stop. The question covers how a tool takes a length (the user's text, for example "5 ft 6 in", parsed by core, instead of nanometers) and how a new wall, node or item is placed without the agent giving coordinates (relative to a named reference, resolved by core). Then build the answered option and record it in docs/DECISIONS.md. The CLI, the log and stored commands keep integer nanometers.
- Done when: under the answered rule, no tool argument the agent fills holds an absolute coordinate or a converted length (a test over the listed schemas); "a wall 4 ft north of W-007" and a move of "5 ft 6 in" can each be proposed from the user's own words and give the expected geometry (tested); text core cannot parse is refused with a message naming the argument.

**T-384 Export results are bounded.** Spec 9.8; REVIEW-3 H-4. Depends on T-308.

- Build: commit\_proposal on a confirmed export returns the status, destination, format, file count, total bytes, the SHA-256 of the manifest (or of the single file), provisional, proposed\_items and the notice, without the file list. The CLI and the app keep the full result.
- Done when: the result of a Scene Package export with 500 occurrences is under 8 KB (tested), and every tool in the tier table that has a backend has a bound test on a 500-element project.

**T-385 A 500-element project works within 32K tokens.** Spec 9.8; REVIEW-3 H-5. Depends on T-383 and T-384.

- Build: find\_entities takes a name filter that matches part of a stored name, ignoring case, so a shortened name needs no listing; a result says how many matched. Within one exchange the agent drops the oldest tool results, leaving a note that they can be asked again, before it refuses a request as TooLarge. The prompt searches by name instead of listing. resolve\_reference keeps matching whole names. Record the new filter in docs/DECISIONS.md.
- Done when: with a scripted backend on a 500-element project, the agent finds an item by part of its name and proposes its move, and also pages through all 500 items, without TooLarge and with every request within the budget (tested).

**T-386 "Correct in every run" counts cases.** Spec 9.7, S-5; REVIEW-3 H-6. Depends on T-308.

- Build: the runner reports the share of cases correct in every one of their runs, and acceptance uses it for the 85% threshold. The per-run figures stay in the report. Add a note to DEC-32 giving the held-out lower bound under this metric.
- Done when: a mock where each run fails a different set of cases reports the share correct in all runs and is not accepted below 850 permille, although its worst run is above it (tested).

**T-387 An unresolved referent or direction blocks the commit.** Spec 9.2, 9.3, P4; REVIEW-3 M-1. Depends on T-380.

- Build: first write docs/QUESTIONS.md with options and a recommendation, and stop: a proposal does not record which phrase it came from, so core cannot tell today. Options include tying a resolve result to the proposals that follow it, having propose\_edit take the resolution it used, or recording in docs/DECISIONS.md that the echo and Confirm are the safeguard. Then do what was answered.
- Done when: under the answered rule, a proposal made after an ambiguous resolve\_direction or resolve\_reference, without the user's answer, cannot commit through MCP or the built-in agent (tested), or docs/DECISIONS.md records the owner's decision that it can.

**T-388 Disclosure, actor and export names.** Spec 9.4, 9.5, 9.6, P6; REVIEW-3 M-2, M-3, M-8. Depends on T-381.

- Build: the disclosure also names stored names (project, spaces, datums, materials, element types), asset source addresses and the echo text. A commit records who made it: `mcp` for an MCP client, `agent` for the built-in agent and its confirmed chat proposals. An export destination holding a Unicode format or bidirectional control character is refused.
- Done when: the panel shows the new text; a log entry from each path holds its actor (tested); a destination with U+202E is refused and nothing is written (tested).

**T-389 Agent requirements are tested without a key.** Spec 9.5; T-306; REVIEW-3 M-6, M-7. Depends on T-385.

- Build: tests that run in `cargo xtask check`: a scripted backend completes three edits through the real tools and asks a clarifying question on an ambiguous one; after a chat with a test key, no file in the project folder holds the key.
- Done when: both tests pass and neither is ignored or needs the network.

**T-390 Evaluation rerun.** Spec 9.7, S-5; DEC-32, DEC-33; REVIEW-3 M-5, M-6. Depends on T-380 to T-389 and the owner's go-ahead, since the run costs money (the T-308 runs used about 31M input tokens).

- Build: run the current set five times per case against the pinned model with the ignored tests of T-306 and T-308, tune on development results only as T-308 did, and record the results, with the set version, in docs/DECISIONS.md.
- Done when: the T-308 thresholds are met under the T-386 metric, or pivot trigger 3 is applied.

**T-320 Origin datums exist by default.** Spec 6.1, 6.2; FEEDBACK-3 item 1; Q-124 (3). Depends on T-390.

- Build: a new project is created with an origin datum on each axis, so the solver has an anchor before any wall exists. Draw walls no longer creates one. An existing project is not changed.
- Done when: a new project's first commit-free state holds both datums (tested); a wall drawn in an empty new project is anchored without a datum command; opening an old project adds nothing (tested).

**T-321 The plan view shows pending proposals.** Spec 9.4, 8.3; DEC-28; FEEDBACK-3 item 2. Depends on T-390.

- Build: in crates/app, the plan view draws the selected or newest pending proposal's diff as an overlay: new entities dashed, moved entities at both positions, removed entities struck through, Proposed values in the Proposed style. Selecting a proposal in the Agent proposals panel selects it in the view. The overlay is derived from the proposal's `diff`; the app computes no geometry of its own.
- Done when: offscreen tests show a pending create, move and removal each drawn, and that a discarded or committed proposal leaves no overlay; the session says whether it looked at the running window.

**T-322 Auto-commit levels.** Spec 9.4, 9.2, P4; DEC-28; DEC-42; Q-124 (1). Depends on T-390.

- Build: a per-project setting `auto_commit` with levels off (default), unambiguous (today's `auto_commit_unambiguous`) and all\_but\_blocked. At all\_but\_blocked a proposal commits without a user confirm, including Proposed values and consequence moves; a blocked proposal (unresolved Referent, Direction or ReferenceSemantics, a held question, a Conflict) never does. Each such commit is logged with its actor and lists its Proposed values and consequences, and the app shows them in the chat panel and the plan view as Proposed. The setting is changed only in the app. A project file written before this reads as off.
- Done when: at each level a table test covers an unambiguous, a Proposed, a consequence-move and a blocked proposal; no level lets a blocked proposal commit; the setting cannot be changed through any tool (tested); the default is off.

**T-323 An agent run is one undo step.** Spec 8.4, 9.4; DEC-42; Q-124 (1). Depends on T-322.

- Build: commits made by one agent exchange with auto-commit on share a group id; undo reverses the whole group and redo restores it. The panel says how many commits an undo will reverse.
- Done when: three dependent commits in one exchange undo in one step and redo in one step (tested); a commit in a later exchange is a separate step; a user edit between two agent commits splits the group.

**T-324 The agent learns of a confirm without being told.** Spec 8.4, 9.4; FEEDBACK-3 item 4. Depends on T-322.

- Build: with auto-commit off, `commit_proposal` waits a bounded time (default 60 s, a setting) for the user to confirm in the app and then returns committed or still pending; the built-in agent's panel keeps the exchange open meanwhile. The agent may queue proposals that depend on a pending one; each is checked against the state after the earlier ones, and the panel offers Confirm all, which confirms them in order and stops at the first that fails.
- Done when: a scripted backend completes a propose, confirm, dependent propose, confirm sequence without a user message (tested); a timeout returns pending and leaves the proposal intact; a failed link stops Confirm all and leaves later proposals pending.

**T-325 Under-constraint is reported and minimally fixed.** Spec 7.3, 8.3, 9.1, P2; FEEDBACK-3 items 5, 6. Depends on T-390.

- Build: in core, `constraint_status` of a proposal lists the Underconstrained classes the proposal introduces, each with its members. A query returns the smallest set of driving dimensions that fixes every free class given the existing ones, chosen by a stated deterministic rule (fewest, then shortest, then lowest id) and independent of insertion order. `required_parameters` lists the under-dimensioned classes.
- Done when: for a drawn rectangle with no dimensions the set has two dimensions and an anchor, not four (tested); proptest shows adding the set leaves no free class and removing any member leaves one; the result is independent of constraint order; golden tests cover the output.

**T-326 The agent dimensions what it draws.** Spec 7.3, 8.6, P1; FEEDBACK-3 items 5, 6. Depends on T-325, T-320.

- Build: the agent's prompt and tool descriptions say that dimensions drive a plan and that new geometry is to be left determined; after it proposes geometry it calls the T-325 query and proposes the minimal set, with the drawn lengths as values, in the same exchange. It states a remaining free class to the user as under-dimensioned, with how to fix it.
- Done when: the scripted backend's room-drawing test ends with a determined plan and two dimensions plus an anchor for a rectangle; new evaluation cases (T-331) expect it; no dimension is added to a class already determined.

**T-327 Centered openings resolve.** Spec 6.2, 7.3, 8.2; FEEDBACK-3 item 7. Depends on T-390.

- Build: first reproduce the failure in a core test: a door and a window "centered on" a wall in the L-shaped and 12 by 14 ft rooms, with and without dimensions and anchor. Then fix the cause so `WallCenter` as an opening's reference resolves to the offset in core. If the cause is a spec ambiguity, stop and write docs/QUESTIONS.md.
- Done when: the failing tests of the reproduction pass; a centered opening is placed by the agent with no offset from the user (scripted test); the opening stays centered when the wall is resized by its driving dimension.

**T-328 Semantic placement.** Spec 6.2, 8.2, 8.6, P2; DEC-36; FEEDBACK-3 items 7, 8. Depends on T-327.

- Build: `propose_edit` placement arguments resolved in core: `against` (a wall face or item edge, with side), `gap_from` (a face or edge, with distance as the user's text), `centered_on`, and a corner or edge of the item as the anchor. The agent never sends a coordinate for them. Echo text says how each was given. A placement that overlaps a wall or item is refused with the clearance found.
- Done when: "a 4 by 6 by 2 ft bed against W-004, 3 ft from the north wall" resolves to commands with no coordinates from the agent and passes the overlap check (tested on the 12 by 14 ft room); echo goldens cover each argument; the user's earlier failing placement (corner anchor) is a test.

**T-329 Proposed defaults are proposed, not asked.** Spec 9.2, 8.6, P6; Q-124 (2). Depends on T-322.

- Build: the agent's prompt and tools propose wall layers, door height and sill, slab and ceiling thickness and storey heights as Proposed values without a question; it asks only for Referent, Direction, ReferenceSemantics and Magnitude it cannot propose. Every Proposed value is listed by `required_parameters` and marked in the plan view.
- Done when: the scripted room conversation completes with no question about defaults (tested); the evaluation cases for asking when the answer is obvious (T-331) expect no question; an ambiguous referent still asks.

**T-330 Copy transcript.** FEEDBACK-3 item 10. Depends on T-390.

- Build: a button in the chat panel copies the conversation as plain text: speaker, message, and each committed echo. The disclosure and any key are not included.
- Done when: a test shows the copied text for a short exchange; it holds no key (tested).

**T-331 Evaluation set 5 and rerun.** Spec 9.7, S-5; DEC-32, DEC-38; FEEDBACK-3. Depends on T-320 to T-330 and the owner's go-ahead, since the run costs money.

- Build: add cases from the owner's 12 by 14 ft session: dimension and anchor on creation, minimal dimensions, centered openings, semantic placement, defaults without questions, and a dependent chain in one run. Keep the development and held-out split; tune on development only as in T-390. Run five times per case and record the set version and results in docs/DECISIONS.md.
- Done when: the S-5 thresholds are met under the T-386 metric, or pivot trigger 3 is applied.

**T-332 Scripted usability runs.** Spec 9, P1 to P4, S-5; FEEDBACK-3. Depends on T-320 to T-331 and the owner's go-ahead, since the runs cost money.

- Build: a few scenarios in `crates/eval` (new `usability` folder, versioned), each a goal an unskilled user would state ("a 10 by 12 shop with a door and two windows", "add a workbench against the north wall", "make the room 2 feet longer"). A mock user is a second backend with a fixed persona: it knows what it wants in everyday words, gives no coordinates unless asked in terms it understands, does not know the tool's vocabulary, answers a question only with what a person could know, and says "I confirmed" only when the panel asks it to. The agent runs on the pinned model through the real tools and the app's confirm; each scenario is run several times at the T-331 settings. Every run is written as a transcript with its commits and final project. Alongside, each scenario's manual cost is counted: the commands and clicks a skilled user needs for the same result through the CLI or app.
- Checks that fail a run, whatever its usability: a commit holding an unresolved Referent, Direction or ReferenceSemantics ambiguity; a value the user did not state that is not Proposed; any length or coordinate computed outside core; a final project that differs from the one the same resolved commands give when replayed (determinism); a final plan that is not determined or has a Conflict; a length off by any amount from what the user stated.
- Evaluation, by Claude, written to docs/USABILITY-1.md: for each scenario the user turns, questions asked, how many were needed, confirms the user had to give, commits, time to a determined plan, and the manual cost beside them. The goal is that the agent needs fewer user actions than doing it by hand and that no avoidable question or repeated request occurs; a finding names the transcript turn, the cause (prompt, tool, core, app) and a proposed fix that keeps no ambiguity, determinism and precision. Findings become new tasks for the owner to approve; this task changes no product code.
- Done when: the scenarios and the mock user are in the repository with tests that run without a key (scripted mock user and backend); the invariant checks fail on a planted violation of each kind (tested); docs/USABILITY-1.md holds the results and proposed tasks; the owner has read it.

**T-332b Skilled-user usability set.** Spec 9, P1 to P4; docs/USABILITY-1.md. Depends on T-332 and the owner's go-ahead for the paid runs (give a token cap; T-332 used 1.7M for 9 runs). Drafted for the owner's approval; to be done before T-334 to T-337.

- Build: a second scenario file in `crates/eval/usability` (`skilled/v1.json`, versioned) and a second persona. The mock user knows CAD, dimensioning and wall, opening and item labels (W-003, EQ-004), but not the tool's data structures, ids or commands. It describes what it wants semantically ("move W-003 north 2 ft", "center the door on W-001", "dimension the room 12 by 14, corner at the origin") and gives exact lengths and direct answers when asked. It gives no coordinates unless it would on a drawing, and says "I confirmed" only when the panel asks. Scenarios are the same jobs as set 1 and a few larger ones (a room with partition, three doors and a row of equipment; resize one room and see the rest follow). Each scenario also counts the manual cost of a skilled user, as in T-332, and the same checks run. The scripted persona and backend run without a key; the persona prompt is tested for each rule.
- Evaluation, by Claude, written to docs/USABILITY-2.md: per scenario the user actions, questions, confirms, commits, time to a determined plan and the manual cost beside them, next to set 1's numbers for the same jobs. The goal is to show whether the workflow speeds a skilled user's design work: fewer actions than by hand, with no avoidable question. Findings name the transcript turn, the cause and a proposed fix; this task changes no product code.
- Done when: both persona sets run from the same driver with tests that need no key; the checks of T-332 apply to the new runs; docs/USABILITY-2.md holds the results, the comparison and any new proposed tasks; the owner has read it.

**T-334 Derived source for resolved values.** Spec 5.3, 6.2, 8.2, P4; docs/USABILITY-1.md F-1; docs/USABILITY-2.md G-1. Depends on T-332b. Drafted for the owner's approval.

- Build: a value core derives from a relative statement (`against`, `gap_from`, `centered_on`, a move's resulting dimension) is stored with source Derived, not UserStated; only a length the user typed or said is UserStated. Echo text and the Required parameters panel read the source as before. If UserStated is intended for these values, stop and write docs/QUESTIONS.md.
- Done when: the workbench, bench-row and room runs of both usability sets no longer fail the `UnstatedNotProposed` check (the scripted tests that assert F-1 as expected are updated); goldens cover each placement argument and a move; no existing golden changes except the source field, reviewed by hand.

**T-335 A wall move that changes no length.** Spec 8.7, 9.2, P4; docs/USABILITY-1.md F-2. Depends on T-334.

- Build: (a) a wall move whose only edit is an anchor (a fixed dimension), and which leaves every wall length unchanged, returns a ReferenceSemantics or PolicyChoice ambiguity listing the distance dimension that would lengthen the room; (b) a resize operator by delta on a wall's distance dimension, in core, so the agent states "2 ft" and computes nothing; (c) the agent reads the wall lengths after a proposal before saying a room is longer. If the spec leaves the policy open, stop and write docs/QUESTIONS.md.
- Done when: "make the room 2 feet longer" on the 12 by 14 ft room yields 12 by 16 ft (tested in core and with the scripted agent), the anchor-only move is refused as ambiguous (tested), and the room scenario of the usability set passes `check_lengths`.

**T-336 Prompt pass on questions.** Spec 9.2, P6; docs/USABILITY-1.md F-3, F-4, F-6, F-7; docs/USABILITY-2.md G-2, G-4, G-5. Depends on T-335 and T-338.

- Build: the prompt asks by compass direction or wall label, never by a dimension the user has not seen; "against a wall" is centered unless the user says otherwise; a question is asked only about what the user's words leave open, and never while a proposal that depends on it is pending; a spacing the user gave in the goal is never asked again; floor items get the T-326 dimension step (all 6 item runs of set 2 ended undetermined), named in `propose_edit`'s description for `place_occurrence`; the skilled mock user answers a yes/no question with yes or no and one clause, not its goal again (G-5); the closing message states results in feet and walls, with Proposed defaults left to the Required parameters panel.
- Done when: a prompt test per rule (written first); the scripted conversation tests pass; both usability sets are rerun five times per scenario with the owner's go-ahead, and the avoidable questions and repeated requests named in USABILITY-1 no longer occur in them.

**T-337 Echo wording for wall sides.** Spec 8.3, 9.4; docs/USABILITY-1.md F-5. Depends on T-334.

- Build: the echo names a side of a wall by its room: "on the room side of W-003 (its south face)", and the proposal diff marks the item in the plan view.
- Done when: echo goldens cover each `against` side; the workbench scenario no longer draws a "wrong side" objection in a rerun.

**T-338 Item rows in one pass.** Spec 8.2, 8.3, 9.1; docs/USABILITY-2.md G-3, G-6. Depends on T-334. Drafted for the owner's approval.

- Build: (a) an `invalid arguments` answer from `propose_edit` names the path and the reason, as the core message does ("commands[2].args.placement.gap_from[0].target: name a wall or an item"), never a bare `/commands/0`; (b) an item created earlier in the same `propose_edit` call is a valid target of `against`, `gap_from` and `centered_on` in a later command of that call, resolved in core with no coordinate from the agent (T-328 does this for the element type only); (c) the prompt says a row is one call, each item placed from the one before.
- Done when: a core test places three benches in a row (1 ft from W-004, 6 in apart) in one call and gets the exact centers of the bench-row scenario; a test shows each rejected argument's message names its path and reason; the bench-row scenario takes 2 user actions in the scripted run, and in a paid rerun with the owner's go-ahead takes no more than 3 in each of 5 runs and makes no failed proposal.

**T-339 Gaps the combined usability rerun left.** Spec 5.3, 9.2, 9.1, P4; docs/PROGRESS.md (the combined rerun line of 2026-12-13); transcripts in docs/usability-1-t336 and docs/usability-2-t336. Depends on T-336, T-337 and T-338. Drafted for the owner's approval.

- Build: (a) the dimensions `determining_dimensions` returns, and any constraint value core works out rather than the user stating, are stored Derived or Proposed, never UserStated, so the 16 ft of the room runs and the 3 ft 6 in of bench-row run 0 pass `UnstatedNotProposed`; the prompt says "user_stated only for a length the user said". If a user-stated source is intended for any of these, stop and write docs/QUESTIONS.md. (b) The room question names a wall, not a dimension: set 1 room-2ft-longer asked "the 12-foot side or the 14-foot side?" in 5 of 5 runs despite the T-336 prompt rule. Decide in core or the tool, not the prompt alone: a `reference_semantics` or `direction` ambiguity for a lengthen request carries candidate labels by compass wall ("the north wall" and "the east wall"), and `ask_user` refuses a question that names a dimension of the room (a length with "-foot side") when the ambiguity has wall candidates. (c) A row of items is one `propose_edit` call: the tool answers a second `place_occurrence` proposed with `after` for an item of the same type and wall by telling the agent to send the row in one call (as a hint in the result, not a refusal), and the bench-row scenario takes 2 user actions in 5 of 5 paid runs. (d) The set 1 shop run that asked 3 questions (which wall, what widths): the prompt rule that a catalog default is proposed, not asked, names door and window widths and heights, with a prompt test written first.
- Done when: a test for each of (a) to (d), written first; both usability sets are rerun five times per scenario with the owner's go-ahead and a token cap sized for the whole run (the rerun of 2026-12-13 hit 3M tokens in set 2 before bench-row finished; use at least 3.5M for set 2), and the run shows: no `UnstatedNotProposed` in any run, no question that names a dimension, bench-row in 2 actions in 5 of 5 runs with no failed proposal, shop in at most 3 actions with at most 1 question in 5 of 5 runs. This closes the open paid lines of T-336, T-337 (the workbench "wrong side" check) and T-338.

**T-333 UI and UX redesign mockup.** FEEDBACK-3 item 11. Depends on T-332 and T-332b. Owner gate.

- Build: mockups of the app's main views (plan, 3D, chat and proposals, constraints) for the owner to review, using the functions that exist by then. No product code.
- Done when: the owner approves a direction, recorded in docs/DECISIONS.md, and its implementation tasks are written into this plan.
- Result (2026-12-19): the mockups, statecharts and panel inventory are in docs/mockups; the direction is DEC-57, approved by the owner with the New rules of docs/mockups/statecharts.md; the implementation tasks are T-333a to T-333e below; the import dialog and Library window (owner-approved the same day) are T-333f.

**T-333a Statechart types for the UI.** DEC-57 6; docs/mockups/statecharts.md charts 1 to 5. Depends on T-333.

- Build: in crates/app, one module per chart (shell, plan tool, 3D controls, proposal, constraints), each a state enum and a pure transition function from (state, event) to (state, action), with no egui in it. The existing `escape.rs` rule becomes a row of the plan tool chart. One active tool at a time. Undo and Redo are disabled while a proposal is Pending; closing a project with a proposal Pending asks first. The modules are not yet wired to the screen.
- Done when: a test for each row of each event table in statecharts.md (the row's id is in the test name); a proptest that no event sequence leaves two tools active and that Esc never changes a Pending proposal; no file over 500 lines.

**T-333b Window frame.** DEC-57 1, 2, 5; docs/mockups/01, 02, 05. Depends on T-333a.

- Build: the one-row top bar (project name, version, Open, Save copy, Export, Plan/3D, Undo, Redo, Help), the start screen shown with no project open, the left tool rail (plan tools; 3D controls in 3D), Fit and Frame selected and the scale as canvas overlays, and the status line as the only bottom bar. The right panel keeps its built content until T-333c. Wired to the T-333a charts.
- Done when: every function of the built top bar and bottom bar is reachable (listed against docs/mockups/panel-inventory.md); the keys of shortcuts.rs behave as before; the app tests pass; I looked at the plan and 3D views in the running window and say so.

**T-333c Right panel tabs.** DEC-57 3; docs/mockups/01, 02, 04; panel-inventory.md. Depends on T-333b.

- Build: the Inspect, Constraints, Assistant and Project tabs, the panel opening one quarter of the window wide and never under 300 px, the sections of `info()` moved as panel-inventory.md says, and a tab changing only by a click, Details, Select on a Constraints row, or Send. The assistant input is docked at the bottom in every tab; the data disclosure is a closed line that opens to the built text. The Constraints tab label counts conflicts and violations when there are any and required parameters otherwise (DEC-57 open item 2, as drawn).
- Done when: no section listed in panel-inventory.md is missing; the built panel tests pass or are moved with their section; the tab never changes without one of the listed events (a test over the chart); a wall selection fits the Inspect tab without scrolling in a 1080 px high window, looked at in the running window.

**T-333d Proposal bar.** DEC-57 4; docs/mockups/03; statecharts.md chart 4. Depends on T-333c.

- Build: the proposal bar above the status line, in both views and every tab, with the echo text, Confirm, Discard, Details and the "Changed" label when a ticked alternative changes the text; Confirm and Discard removed from every other place; the Assistant tab shows details, alternatives and the conversation, read only except the alternatives. A download, purchase or material waiting for review shows a count on the Project tab and no bar (DEC-57 open item 3, as drawn).
- Done when: a proposal made from a plan tool, a form and the agent each shows in the bar in every tab and in 3D; the echo text in the bar equals the text core returns; Esc never discards one; a stale proposal disables Confirm and says why; the built review and agent-panel tests pass or are moved.

**T-333e Look at the new layout.** Owner gate. Depends on T-333d.

- Build: nothing.
- Done when: the owner has used the app on the Shop project and the walkthrough project, compared it with docs/mockups, and recorded in docs/DECISIONS.md what to change; each change becomes a task.

**T-333f Import dialog and Library window.** DEC-57 addendum; docs/mockups/06 to 09 and import-flow.md; spec 10.1 to 10.6. Depends on T-333d.

- Build: (a) one Import dialog for a model file, a texture folder and the review of an assistant download (source read-only), with the fields of the built forms, errors under the field that failed, Esc as Cancel, and Cancel disabled while a conversion runs; (b) the Library window (Waiting for you, Models, Materials, Rules, the library list) opened from Project, Assets and spending, which shows the count of what waits; (c) the import statechart of import-flow.md as a state type with a test per row of its table; (d) an import ends in a proposal in the proposal bar, and the echo text for it comes from core: if the built echo text lacks the fidelity, license class and whether the files go into a package, add them in core first, with a test. An import stays refused while a proposal is Pending, and a finished conversion waits for it.
- Done when: the tests above, written first; every function of the built assets, material and import panels is reachable (listed against panel-inventory.md); a core test for the echo text of an asset import; I looked at each of the four mockup states in the running window and say so.

**T-333g Start screen layout.** DEC-58 finding 1; docs/mockups/05-start.svg. Depends on T-333e.

- Build: the start screen content as one centered column of limited width with padding, the two panels side by side with a divider, the recent list as name left and path right (a missing folder dimmed with its reason), and the line under Create project.
- Done when: a layout test (content centered in windows of 800 and 2000 px wide, never touching the window edge); I looked at it in the running window beside 05-start.svg and say so.

**T-333h Operator form and baseboard Delete.** DEC-58 findings 2 and 3. Depends on T-333e.

- Build: (a) an open operator form (Add baseboard and the others) closes when the selection changes, so it never targets a wall that is not selected; the form names its target; a proposal already made is not touched; (b) Delete on a selected baseboard (an operator instance, `Entity::Feature`) proposes removing it, or says in the status line why it cannot; find the cause first and quote it.
- Done when: tests written first: select wall A, open Add baseboard, select wall B, and the form is closed, and Propose from a reopened form targets B; select a baseboard, press Delete, and a proposal that removes it appears in the bar (or a refusal with its reason is shown).

**T-333i Right panel width and alignment.** DEC-58 findings 11 and 13; docs/mockups/01-plan-inspect.svg, panel-inventory.md. Depends on T-333e.

- Build: (a) the right panel keeps its width unless the owner drags it; long text wraps or is cut with a tooltip and never widens it; (b) list each difference between the built Inspect, Constraints, Assistant and Project tabs and the mockups, fix them, and record the list in the PROGRESS line.
- Done when: a test that renders each tab with a 200 character name and a long path and checks the panel width is unchanged; the difference list is written; I looked at each tab in the running window beside the mockup and say so.

**T-333j Constraints tab.** DEC-58 findings 4 and 12; spec 7.5, 7.7. Depends on T-333e.

- Build: the tab label is "Constraints" with no count; the tab lists each conflict and each violation (rule, element, a plain sentence), and selecting a row selects the element.
- Done when: tests written first: with 2 violations the tab lists both with their text, the label has no number, and a row click selects its element.

**T-333k Assistant tab behavior.** DEC-58 findings 7 and 9. Depends on T-333e.

- Build: proposal details opening or growing does not move the content below them (they scroll inside a fixed area); the transcript stays at the bottom as messages arrive unless the owner has scrolled up; a Clear chat button empties the transcript and starts a new agent conversation, and changes no project data or pending proposal.
- Done when: tests written first for each of the three; I reproduce finding 7 in the running window first and say whether it is fixed.

**T-333l 3D view status and Section slider.** DEC-58 findings 6 and 8. Depends on T-333e.

- Build: the view line (eye, heading, pitch, in feet-inches) shown in the status bar in the 3D view; the "view context" pane removed from the Inspect tab; the Section height gets a slider beside the typed value, both set the same value and the slider's range comes from core.
- Done when: tests written first; the status bar text equals the old Inspect line; the slider and the typed value agree; I looked at the running window and say so.

**T-333m Top bar and left toolbar spacing.** DEC-58 findings 5 and 10; docs/mockups/01 to 05. Depends on T-333e.

- Build: the top bar contents aligned as in the mockups; space above the first tool of the left toolbar.
- Done when: layout tests for the positions; I looked at the running window beside the mockup and say so.

**T-333n Walkthrough redesign.** DEC-57 walkthrough addendum; docs/mockups/10 to 13 and walkthrough-flow.md; spec 3.1. Depends on T-333c (the Project and Constraints tabs).

- Build: (a) `Page` becomes title, goal, numbered actions, notes and the part of the shed to highlight; the 12 pages keep the built words except the changes in walkthrough-flow.md (titles without numbers; page 2 names the Project tab for Default unit; page 12 names the Constraints tab and the ? at the top); (b) the panel: default width 260, resizable, never under 200; header with Steps and Close, a 12-segment progress strip that jumps on a click, "Step n of 12", the shed figure drawn from constants (no model access), a scroll area, and a docked footer with Back and Next, Done on the last page; (c) the Steps list popup, closed by a pick, Esc or a click outside; (d) a Default unit row in the Project tab if none exists (T-333c decides where it is built; this task only adds it if missing); (e) a state type for rows W.01 to W.14 of walkthrough-flow.md.
- Done when: tests written first, one per row W.01 to W.14; the pages' text tests and the shed-building test (`following_the_pages_builds_the_shed`) updated to the new page data and still passing; a test that the figure's length strings equal those in the page text; a test that the panel never reads the model; I looked at mockups 10 to 13 in the running window and say so.

**T-333o Inspect tab layout as drawn.** DEC-58 finding 11 (the part T-333i left); docs/mockups/01-plan-inspect.svg, panel-inventory.md. Depends on T-333i.

- Build: the Inspect tab of a selected wall laid out as 01-plan-inspect.svg: (a) a header with the bold element id and a line "Wall, storey 1, new"; (b) Geometry as rows of label, field and status tag (Length with its driving dimension, Thickness and Top with Proposed or stated), replacing the text lines and the separate "Set thickness" and "Set height" boxes; (c) Function as a drop-down; (d) "Dimensions on this wall (n)" as rows (id, text, Driving or Reference, Select); (e) "Openings (n)" as rows with Select; (f) Finish as Outside and Inside pickers; (g) Wall layers and Operators as closed rows with counts; (h) Split and Delete at the bottom, Delete proposing DeleteEntity as the Delete key does. Other selection kinds keep their built forms until a later task. Many built tests match the text "Selection: …" and the old box labels: change them to the new layout, and list each changed test in the PROGRESS line.
- Done when: tests written first for each of (a) to (h); the tab still fits 1080 px high and the panel width test of T-333i passes; every function of the built wall panel is still reachable (listed against the old one); I looked at the running window beside the mockup and say so.

**T-333p Rail bottom controls, 3D view line slot, Split colour.** DEC-60 (1) to (3). Depends on T-333o.

- Build: Plan/3D, Undo, Redo and ? at the bottom of the left rail (plan and 3D; ? stays in the top bar with no project); the 3D view line in the status bar's right slot, shortened to eye, heading and pitch, with the hover and measure readout moved to the left text; Split drawn as a filled button; every other `Button::selectable` used as a choice or switch in a panel audited and fixed (`widgets::choice`; the rail and the Plan/3D switch keep their flat form).
- Done when: tests written first (positions in the rail, slot contents, a fill on the unselected Split); every command still reachable; I looked at the running window and say so.

**T-333q Inspect layout for openings and equipment.** DEC-60 (4). Depends on T-333p.

- Build: the field, tag and header helpers of wall_inspect.rs moved to a shared module (wall_inspect.rs is 460 lines); a selected door or window and a selected equipment item laid out as the wall: header, Geometry rows (opening: offset, width, height, sill; equipment: X, Y, rotation, with elevation, clearances, Fixed and Overlap read-only), dimensions, operators, Select host wall, Delete. Old forms removed; each changed test listed in the PROGRESS line.
- Done when: tests first for each row and button; every function of the old forms reachable; the tab fits 1080 px; looked at the running window.

**T-333r Inspect layout for roofs, spaces, slabs, ceilings and operator features.** DEC-60 (4). Depends on T-333q.

- Build: the same layout for each; operator parameters as inline rows; Delete or Remove on each; panel-inventory.md updated.
- Done when: as T-333q.

**T-333s Inspect layout for dimensions, then a quality sweep.** DEC-60 (4). Depends on T-333r.

- Build: a selected dimension with Value, Status and References rows, Select and Delete, no double-click needed; then every selection kind and nothing selected checked against the mockup and the old forms, in 3D and the plan.
- Done when: tests first; a list of old controls against new ones; looked at the running window for each kind.

## 9. Phase 4: Unreal

Phase 4 proves runtime ingest first, then builds the loader, interaction and installer on whichever path passes. Exit: T-401 to T-408 done, S-2 and S-3 passed in UE, and gates G-8 and G-11 passed. Unreal C++ must build with Visual Studio 2022 and UE 5.8; Claude Code cannot judge visual results, so every visual check ends at a human gate.

**T-401 Host project and plugin scaffold.** Spec 12, D-15. Depends on T-120.

- Build: ue/ArchVizHost (a UE 5.8 C++ project) and the ue/ArchVizBridge plugin (MIT). The first loader, path C, reads scene.json and the vertex and index buffers of the GLB files and builds UE mesh components from them, without re-deriving any geometry. Add `cargo xtask ue-build`, which runs UAT BuildCookRun for Win64.
- Done when: the L-room Scene Package loads in a packaged build, the fiducials match (S-3), and the build runs from one command.

**T-402 Ingest spike.** Spec 12.1, S-2. Depends on T-401.

- Build: paths A (Datasmith Runtime) and B (a glTF runtime plugin) behind the same loader interface as path C; an `xtask` generator for a synthetic 500-element Scene Package; measurements of load time, collision correctness, lights, a variant swap, and reload when only project data changes (no repackaging).
- Done when: a result table for each path is in docs/DECISIONS.md and gate G-8 has been run on the client-class machine.

**T-403 Ingest decision.** Depends on T-402.

- Decided by the owner (2026-12-11): path C, our own loader, for generated geometry and imported models alike. This task records it. T-404, T-513 and T-517 build on it.
- Build: record the chosen path and the fallback chain from the spec risk table in docs/DECISIONS.md; remove unchosen paths or keep them behind a feature flag with a note.
- Done when: you approve the decision.

**T-404 Full loader.** Spec 5.4, 12.1, 12.4. Depends on T-403.

- Build: actors tagged with entity ids; a world-aligned parametric master material with tile size in real-world units; physical lights (lumens, Kelvin, optional IES); a light's own fixture casts no shadow, since the light sits on its face (DEC-40); collision generated from scene.json footprints, never from imported meshes; the mapping UE = (x, -y, z) in centimeters; an on-screen list of Proposed items.
- Done when: an Unreal automation test shows the fiducials and a known dimension match the document within 1 mm.

**T-405 Interaction.** Spec 12.3, 12.6. Depends on T-404.

- Build: a first-person pawn with collision; a look-at trace; an interact key (default E) that cycles the focused entity's variant slot (materials, lighting presets, pre-imported variants); camera bookmarks; a screenshot key; selections.json written on every change; a reload key that loads the current Scene Package again in the running packaged build, without repackaging (spec 12.2, 12.5).
- Done when: an automation test cycles each slot type and the written selections.json matches, and another changes the package on disk, reloads, and finds the change in the scene.

**T-405b Default sky.** Spec 12.4, which is silent on ambient light. Depends on T-404. Added after a packaged-build run of a model with no lights showed a black screen.

- Build: the viewer adds the same sky the default UE5 project template has when it loads a package: a directional light as the sun, SkyAtmosphere, a SkyLight capturing the sky, ExponentialHeightFog and VolumetricCloud, with the template's default values. It is a viewer default only: nothing is written to scene.json or the document, and the lights in scene.json stay the only lights the document describes. A package whose scene.json has lights still gets the sky unless a command-line switch (`-ArchVizNoSky`) turns it off, so a lighting preset can be judged without it. Record the choice, and that it adds an unspecified default to 12.4, in docs/DECISIONS.md for the owner's approval before the task is done.
- Done when: an automation test shows a package with no lights loads with the five sky actors present and `-ArchVizNoSky` loads it without them; and a packaged window opened on the L-room shows the room lit, looked at in the running window.

**T-406 Selection round trip.** Spec 12.3. Depends on T-405, T-117.

- Build: a CLI command that imports selections.json as SetVariantSelection commands through propose and commit.
- Done when: a selection made in UE appears in the document after import, and the next export reproduces it.

**T-407 Installer.** Spec D-15. Depends on T-405.

- Build: `cargo xtask package` producing a Windows installer with a free tool (record the choice in docs/DEPENDENCIES.md) that installs the app and the packaged UE build side by side with version numbers, per user where possible, and uninstalls both completely.
- Done when: install and uninstall on a clean Windows machine leave no residue.

**T-408 Client acceptance.** Depends on T-407 and gate G-11.

- Build: nothing new. Install on the client machine; the client reproduces the first use case from the paper plan; issues are triaged into docs/QUESTIONS.md or new tasks.
- Done when: you sign off v1.

## 10. Phase 5: Assets, operators and IFC

Phase 5 adds real equipment models and materials, finishing operators and IFC export. Materials follow the same pipeline as models (spec 10), and each material task mirrors a model task:

| Step | Models | Materials |
| --- | --- | --- |
| Model, authority and normalization | T-501 | T-509 |
| Parametric fallback | T-502 templates | T-510 Proxy materials |
| Converters | T-503 (gate G-9) | T-511 (gate G-12) |
| Into the Scene Package and UE | T-516, T-517, T-517b (gate G-17) | T-512, T-513 (gate G-13) |
| Acquisition tools | T-504 | T-514 |
| Generator adapter | T-505 (gate G-10, S-6) | T-515 (gate G-14, S-8) |

T-501 runs first. After it, the model tasks, the material tasks (in the order of the table, each after its model counterpart where it says so), T-506 (then T-506b) and T-507 can run in any order; T-510b follows T-510. T-516 follows T-512, T-517 follows T-516, and T-517b follows T-517. T-508 runs last. Exit: T-501 to T-517, T-506b, T-510b and T-517b done and gates G-9, G-10, G-12, G-13, G-14 and G-17 passed.

**T-501 Asset model and normalization.** Spec 10.1, 10.2, 10.4. Depends on T-111.

- Build: fidelity tiers; declared\_dimensions with source; license classes (Unknown is blocked unless the user overrides with a recorded note); packaging permission, with export falling back to the Proxy box and listing the item in Proposed items when a model may not be packaged; provenance; normalization where uniform scale is free, non-uniform scale up to 2% is logged, and anything beyond is rejected or downgraded to Proxy; a Scene Package validator that rejects a model variant whose footprint differs from its slot owner beyond the tolerance.
- Done when: there is a test for each rule.

**T-502 Parametric templates.** Spec 10.1. Depends on T-501.

- Build: parametric types for desk, shelving unit, workbench, toolbox and a labeled machine box, each taking its dimensions as parameters and producing an exact mesh.
- Done when: every template's dimensions equal its declared values exactly, and golden meshes exist.

**T-503 Converters.** Spec 10.5, D-10. Depends on T-501 and gate G-9.

- Build: crates/converters running STEP to mesh (an OpenCascade-based command-line tool such as FreeCAD's) and headless Blender cleanup, with fixed argument templates, a restricted working directory, no network, and time and memory limits through a Windows job object. Core re-validates every output.
- Done when: your real STEP file normalizes to within 0.5% of its declared dimensions (S-4), and a crashing or hung converter is reported as a failed import without freezing the app.

**T-504 Asset acquisition tools.** Spec 10.3, 10.4, 9.1. Depends on T-503, T-307.

- Build: search\_assets and fetch\_asset with an allowlist and per-domain approval; request\_purchase showing price, seller and license, with a per-project cap and checkout performed by the user; license recording; validation of every download before it enters the library.
- Done when: injection tests pass, and a purchase can never complete without a user action.

**T-505 Mesh generator adapter.** Spec 10.6, D-18, S-6. Depends on T-503 and gate G-10.

- Build: an adapter interface; a local runner for the model chosen after benchmarking TRELLIS, TripoSR, Stable Fast 3D and, if its license fits, Hunyuan3D-2 on an NVIDIA GPU under Windows or WSL2; a hosted-adapter stub; output marked fidelity Generated.
- Done when: docs/DECISIONS.md holds a benchmark table (time, VRAM, quality, license), and a photo plus declared dimensions yields a normalized mesh within 0.5%.

**T-506 Feature operators.** Spec 8.5. Depends on T-112.

- Build: the Feature framework with regeneration and UUIDv5 child ids; the operators baseboard, ceiling\_light\_grid, wall\_finish and floor\_finish. The arguments, apply, echo (with goldens), CLI schemas and tests for ApplyOperator `{operator, version, parameters, targets}` and RemoveOperator `{feature}`, as Q-85 (7) settles them. Parameters are checked against the operator's schema, and RemoveOperator removes the feature, its children and the constraints that name them, listed as consequences.
- Done when: moving a wall regenerates its baseboard with stable ids, and regenerating twice gives identical bytes. Applying and then removing an operator gives back the original document (tested). No 8.2 command still returns NotYetImplemented.

**T-506b Operators in the app.** Spec 8.5, 8.3; Q-85 (7), (8). Depends on T-506, T-209b.

- Build: a selected wall, slab or space lists the operators whose targets fit it. Choosing one opens its parameters with units and Proposed defaults (parser echo for lengths) and proposes ApplyOperator through the review panel. A selected feature child selects its feature, which offers Edit parameters and Remove (RemoveOperator).
- Done when: a user adds a baseboard to a wall, sees it in the plan and 3D views, and removes it again, each through the review panel (tested through the app).

**T-507 IFC export.** Spec 4.1, 11.2. Depends on T-117.

- Build: an IFC4 writer for walls with material layer set usage, openings, doors, windows, spaces, furniture proxies, property sets, and GlobalIds from D-12.
- Done when: the file opens without errors in a free viewer (name the viewer in docs/DECISIONS.md) and entity counts match the document.

**T-509 Material model and normalization.** Spec 6, 10, 10.1, 10.2, 10.4. Depends on T-501. Mirrors T-501.

- Build: Material gains fidelity, tile\_size with source and D-11 authority (library-published ranks as measured), texture\_set\_ref, license class, packaging permission and provenance, through the same types T-501 uses for models; an Asset kind texture\_set whose maps each record kind, content hash, pixel size and color space; normalization where a pixel aspect within 2% of the tile aspect is logged and anything beyond is rejected or downgraded to Proxy (base color = the mean of the base color map, supplied by T-511); a missing tile size is a Proposed value; the Scene Package validator rejects a texture set whose maps differ in pixel size or carry the wrong color space for their kind.
- Done when: there is a test for each rule, each beside its T-501 counterpart where one exists.

**T-510 Proxy materials.** Spec 10.1. Depends on T-509. Mirrors T-502.

- Build: a Proxy form (base color, roughness, metallic) for every catalog material, created on first use as catalog materials are today; scene.json `materials` entries carrying Proxy values; every material slot resolves.
- Done when: every material slot in the shop and L-room fixtures resolves to a material whose values equal the declared ones exactly, and the Scene Package golden files are regenerated and reviewed.

**T-510b Materials and variants in the app.** Spec 6, 10.1; Q-86 (10). Depends on T-510, T-219. Added by Q-86.

- Build: a material picker for wall layers, space finishes and roof material slots, listing the project's materials and creating a Proxy material (name, base color, roughness, metallic) through CreateMaterial. No command creates a VariantSlot, so this task first writes a QUESTIONS.md entry on how slots are created, then builds the variant selector (SetVariantSelection) the answer allows.
- Done when: a user gives a wall layer a new Proxy material in the app and it appears with that material in the 3D view and the Scene Package (tested), and the variant selector changes the selected option of a slot through the review panel.

**T-511 Texture converter.** Spec 10.3, 10.5, D-10. Depends on T-509, T-503 and gate G-12. Mirrors T-503.

- Build: a texture conversion process in crates/converters under the T-503 job-object limits, plus caps on pixel count and decoded size: decode PNG and JPEG, resize to a power of two within the 4096 px budget, convert DirectX normal maps to OpenGL and log it, compute the mean base color and a seam score on opposite edges; outputs stored by content hash and re-validated by core; a local-folder import that records license class and a source note per material, for your purchased library.
- Done when: your material from gate G-12 normalizes to its declared tile size with its aspect within 2%; a DirectX normal map converts to the expected pixels; a malformed image, an oversized image and a decompression bomb are each reported as a failed import without freezing the app.

**T-512 Textures in the Scene Package.** Spec 10.4, 11.3. Depends on T-510, T-511.

- Build: the Scene Package writer copies texture files byte for byte into assets/textures/ named by content hash, lists them in manifest.sha256, and writes their paths by map kind into scene.json `materials`; a material whose texture set may not be packaged is written in its Proxy form and listed in Proposed items with the reason; schemas/scene.schema.json updated.
- Done when: the same document gives identical bytes on repeat; the schema validates the output; manifest hashes verify; a CC0 fixture material with a 12 in by 24 in tile appears with that size in nanometers; a non-packageable material appears as Proxy and in Proposed items.

**T-513 Textured materials in UE.** Spec 12.3, 12.4. Depends on T-512, T-405.

- Build: the plugin loads textures from the package at runtime in the packaged build and feeds them to the T-404 world-aligned master material with the tile size from scene.json; Generated materials and Proxy fallbacks appear in the on-screen Proposed list; material variant slots cycle textured options.
- Done when: an Unreal automation test shows exactly one texture repeat per 24 in on a test wall with a 24 in tile; cycling a material slot writes the expected selections.json; then gate G-13.

**T-513b Textured materials from the project library.** Spec 10.2 to 10.4, 11.3. Depends on T-511, T-512, T-510b. Added by Q-142.

- Build: the project library is `<project>/library/`; a core command that adds an imported texture set with its material (name, tile size from the user, license class, source note, packaging permission); a CLI `import_material` command and an app "import texture folder" action that run the T-511 folder import into that folder; CLI, app and MCP export read `<project>/library/<sha256>.png` and pass it to the Scene Package writer.
- Done when: a folder of CC0 maps imported through the CLI gives a textured material that can be put on a wall; the app and CLI export identical bytes, and identical bytes on repeat; a missing library folder or file is an error naming the material and file, not a panic; a material that may not be packaged exports as Proxy and appears in Proposed items; then gate G-13.

**T-514 Material acquisition tools.** Spec 9.1, 9.6, 10.3, 10.4. Depends on T-511, T-504. Mirrors T-504.

- Build: search\_materials and fetch\_material on the T-504 allowlist, per-domain approval and request\_purchase; adapters for one or two CC0 libraries with public APIs, chosen after checking their terms (record the choice in docs/DECISIONS.md); search lists CC0 results before paid ones; a library-published physical size becomes tile\_size, otherwise the tile size is Proposed; names and descriptions marked untrusted; validation of every download through T-511 before it enters the library.
- Done when: injection tests pass, including instructions hidden in a material name and description; a fetched CC0 material enters the library with its license and source URL; a material with no published size cannot be committed until the user confirms its tile size; a purchase can never complete without a user action.

**T-515 Material generator adapter.** Spec 10.6, D-18, S-8. Depends on T-511 and gate G-14. Mirrors T-505.

- Build: an adapter interface shared in shape with T-505; a local runner for the model chosen after researching and benchmarking candidates whose licenses permit commercial use of their output, on an NVIDIA GPU under Windows or WSL2; a hosted-adapter stub; two input modes, a photo of a real sample plus one known dimension, and a text prompt plus a stated tile size; output marked fidelity Generated with model id and version, seed and input hash recorded; output passes T-511.
- Done when: docs/DECISIONS.md holds a benchmark table (time, VRAM, seam score, quality, license), and your photo from gate G-14 with its known dimension yields a material whose tile size equals that dimension exactly.

**T-516 Models in the Scene Package.** Spec 10.2 to 10.5, 11.3, 12.3. Depends on T-501, T-503, T-512.

- Build: one stored form for every library model, the only form the plugin has to read: a GLB with node transforms applied, no compression or extensions, indexed triangles with positions, normals and one set of texture coordinates, one primitive per material, and textures as files within the T-511 limits. The T-503 cleanup produces it from STEP and from user glTF, and T-502 templates are written in it. The Scene Package writer copies each model an element or model variant uses, and its textures, byte for byte, named by content hash and listed in manifest.sha256; scene.json says which file each element and variant option draws; a model that may not be packaged is written as its Proxy box and listed in Proposed items; schemas/scene.schema.json updated.
- Done when: a CC0 fixture model with two materials and a node hierarchy is converted to the stored form at its declared size; the same document gives identical bytes on repeat; the schema validates the output and the manifest hashes verify; two occurrences of one model name one file; a model variant's file is in the package; a non-packageable model appears as a Proxy box and in Proposed items.

**T-517 Imported models in UE.** Spec 12.1, 12.3, 12.4. Depends on T-516, T-513, T-405.

- Build: path C reads the T-516 stored form: normals and texture coordinates, one section per material, each material using the model's own texture coordinates and textures (walls, floors and ceilings stay world-aligned); model variant slots swap the mesh; elements that name the same file share its mesh data and are drawn as instances, building static meshes where a procedural mesh component cannot share; collision stays from scene.json footprints.
- Done when: an Unreal automation test loads the T-516 fixture model and finds its sections, normals, texture coordinates and textures, with bounds matching its declared dimensions within the 10.2 tolerance; cycling a model variant slot writes the expected selections.json; docs/DECISIONS.md holds load time, frame time and memory for 50 placements of a 100,000-triangle model; then gate G-17.

**T-517b Imported models from the project library.** Spec 10.2 to 10.4, 11.3. Depends on T-516, T-517, T-513b. Added by Q-146.

- Build: a core command that adds an imported model asset (license class, source note, packaging permission, converter log) with its element type (name, declared dimensions with their source, fidelity); a CLI `import_model` command and an app "import model file" action that run the T-516 converter on a glTF or STEP file into `<project>/library/`; CLI, app and MCP export read the model and its textures from that folder and pass them to the Scene Package writer.
- Done when: a CC0 model imported through the CLI can be placed as an occurrence; the app and CLI export identical bytes, and identical bytes on repeat; a missing library folder or file is an error naming the element type and file, not a panic; a model that may not be packaged exports as its Proxy box and appears in Proposed items; then gate G-17.

**T-518 Lighting presets.** Spec 6, 12.3, 12.4; Q-123 (2). Depends on T-405, T-510b. Added by Q-123.

- Build: what a lighting slot's option stands for, starting with a QUESTIONS.md entry on what a preset holds; its stored form in the document and scene.json; cycling a lighting slot in UE changes the lights.
- Done when: an Unreal automation test cycles a lighting slot, finds the lights at the preset's values and the written selections.json matching.

**T-519 Bundled external tools.** Spec D-10, D-15, 10.5. Depends on T-407, T-503. Added at the owner's request (2026-12-14); it should land before T-408 if the client imports STEP files, and it grows to cover later external tools (the T-505 and T-515 generators) as they arrive.

- Build: `cargo xtask package` and the installer carry every external tool the app calls (today FreeCAD and Blender at the versions pinned in docs/DEPENDENCIES.md), with the pins kept in one place. At install time the installer first looks for each tool: the configured path (`ARCHVIZ_FREECADCMD`, `ARCHVIZ_BLENDER`), its default install folder, and any other installed version. Rules: the pinned version found, so it is used and not copied; another version found, so it is left untouched (never changed or removed) and the pinned copy is installed beside the app instead, since a pin is exact; nothing found, so the pinned copy is installed. The choice is written to the app's tool settings, and the app shows which copy each converter uses. The container (T-503) needs read and execute access to the tool folder, so the installer grants it on its own copies. Uninstall removes only what the installer put there. Licenses (LGPL, GPL) are shipped with each copy, with the source offer they require. The first step is a QUESTIONS.md entry on installer size, whether tools are an optional installer component, redistribution terms, and whether "all dependencies" also covers the Unreal prerequisites and the Visual C++ runtime.
- Done when: on a clean Windows machine the installer installs the tools and the T-503 converter tests pass against them; on a machine with the pinned versions already installed it installs no copy and uses theirs; on a machine with only other versions it leaves them untouched, installs the pinned copies and uses those; uninstall leaves the pre-existing installs unchanged and no residue of its own.

**T-520 Source files of 500 lines or less.** CLAUDE.md. Added at the owner's request (2026-12-15), when 116 of 263 source files were over the limit. The limit is 500 lines, tests included, for every tracked .rs, .cpp, .h, .cs and .py file; generated and golden files are exempt. One session per subtask, in order.

- T-520a Gate. Build: a `cargo xtask check` step, among the cheap ones, that fails on a file over the limit unless a committed baseline lists it, fails on a listed file that grew past its recorded count, and fails on a listed file that is now within the limit or gone, so the baseline only shrinks. Done when: tests show each of the three failures and a pass, and the check is green with the current files listed.
- T-520b and T-520c split crates/core (b: first half of its listed files in path order; c: the rest). T-520d and T-520e split crates/app the same way. T-520f splits crates/export and crates/converters. T-520g splits crates/cli, crates/agent, crates/eval and xtask. T-520h splits ue/.
- Each split (b to h). Build: move code and tests into submodules or new files along existing responsibilities, with no change in behavior, public API, golden files or test assertions. Tests that assert moved paths or test names may be updated to the new ones. Done when: no file in scope is in the baseline; the number of tests run is the same before and after; `cargo xtask check` is green with no golden diff. For T-520h, `cargo xtask ue-build` and the Unreal automation tests pass instead of the test count. These subtasks move tested code, so they add no new tests.
- T-520h also removes the line-limit check from `cargo xtask check` entirely: the baseline, the code that reads it, the step itself and its tests. The 500-line limit stays in CLAUDE.md as a guideline, not a gate. Done when: `cargo xtask check` has no line-limit step and is green.

**T-521 A faster `cargo xtask check`.** CLAUDE.md. Added at the owner's request (2026-12-15). Depends on nothing; run it before T-520b, since every later task runs the check. CI run for 21a1fa3 took 925 s in the check: tests 367 s compiling and 291 s running, release build 171 s.

- Build, one commit's worth in one session, with no check step or test dropped:
  1. `a_client_calls_tools_through_the_host_pipe` (crates/cli/tests/tools.rs) appears to sit out the default 60 s confirm wait. Confirm the cause, then give the test a short wait.
  2. Move the release solver timing test out of xtask into a small workspace crate that depends only on what the test needs, so the release build no longer compiles archviz-cli. The timing test stays outside crates/core, which has no clock.
  3. Combine each crate's integration test files into one test binary per crate, with the files kept as modules.
  4. Run the test step with `cargo-nextest`, pinned, installed and cached in CI as cargo-deny is, and recorded in docs/DEPENDENCIES.md; keep the doc-test run. Fix tests that fail only because of parallel runs; do not ignore them or raise a timeout.
- Done when: the number of tests run and ignored is the same before and after; the release build compiles no archviz-cli; `cargo xtask check` is green locally and in CI; docs/DECISIONS.md holds the per-step times before and after, both on the development machine and in CI.

### Phase 5b: Openings, fixtures, sun and the asset browser (T-550 to T-579)

Added at the owner's request (2026-12-20) after T-333r. Five requests: (1) a material and asset browser and picker with previews and more sources, (2) procedural windows and doors, (3) procedural light fixtures with color temperature on E, (4) door clearance and hinge markings, (5) a sun control in the UE host. Rules that bind every task here:

- Geometry is made by core and written in the T-516 stored form; the plugin never derives a mesh from parameters (spec 12.1). A window or door is therefore parameters in the document, an exact mesh from deterministic code, and a GLB in the Scene Package.
- The document stays authoritative: style, hinge and slide side are document fields set through commands and the review panel. The UE host only shows them, except the sun (T-565), which is viewer-only like the T-405b sky.
- Every default size or position below is a Proposed value from the defaults catalog (spec 6.4), not a number to hard-code. Numbers in a task are starting values for the owner to confirm, not facts.
- Spec 6 lists no style, hinge or swing for an opening, and spec 12.4 lists no sun control. T-550, T-562 and T-565 each begin with a docs/DECISIONS.md entry for the owner's approval; none edits docs/SPEC.md.

Order: T-550, T-551, T-552 and T-553 are the opening data, clearance and drawing, and can start now (they need no models). T-554 to T-557 follow T-550 and need the T-516 stored form and T-517 loader. T-560 to T-562 follow T-557 for the glass and emissive material work. T-565 depends only on T-405b. T-570 to T-574 depend on T-504, T-510b, T-511, T-513b, T-514 and T-516; T-570 first. T-508 stays last. Gates: G-18 after T-552, G-19 after T-557, G-20 after T-561, G-21 after T-562, G-22 after T-565, G-23 after T-573. A gate that looks at the packaged build is run with the T-405b sky on or with fixtures lit, so the scene is never pitch black.

**T-550 Opening styles, hinge and swing.** Spec 6, 6.4, 8.2; request 2 and 4. Depends on T-111. First step: a DECISIONS.md entry (spec 6 gives an opening only host, reference, offset, width, height and sill) and a QUESTIONS.md entry on the conventions below, with a recommendation.

- Build: `Opening` gains `style`, serialized with a default so existing documents load unchanged, every default marked Proposed. Door styles: `hinged` (single leaf), `garage` (sectional overhead), `barn` (sliding leaf on a rail). Window style: `slider_2` (two panes, one fixed and one sliding; others, such as single hung, fixed and casement, are added later as new values, so the enum is open to them). Plain openings have no style. Fields: a hinged door has `hinge` (the edge nearer node_a, or the one nearer node_b), `swing_to` (the wall's left or right face, as Q-153 names faces) and `swing_angle` in whole degrees (default 90); a barn door has `slide_toward` (node_a or node_b), `mount_face` (left or right face), `overlap` beyond each jamb, `standoff` from the wall face and `rail_height` above the head; a garage door has `panel_count`. Lengths are `Length` with `Sourced`. Commands SetOpeningStyle and SetOpeningSwing with echo (goldens), CLI and MCP schemas, inverse, and canonical goldens regenerated and reviewed. Hinge is described to the user as "hinge on the left or right as seen from the swing side", and the inspector, echo and review panel all use that one wording; the stored value is the edge, so it never depends on the viewer.
- Rules: a style is refused on a kind it does not fit (a barn door on a window); a hinged door whose swing angle is not within 1 to 180 degrees is refused; a barn door needs an unobstructed slide span (checked in T-551, not here); moving or resizing a wall keeps the style and keeps `hinge` as the same edge.
- Done when: a test for each rule; a document without styles loads and re-serializes to the same bytes; the same command twice gives identical bytes; adding a window style value later changes no existing golden.

**T-551 Opening clearance zones.** Spec 6.3, 7.1, 8.8; request 4. Depends on T-550. Read crates/core/src/clearance.rs first; if a swing zone does not fit its constraint kind, write the QUESTIONS.md entry before building.

- Build: a derived clearance zone for each styled door, in integer nanometers, never stored: hinged door, the swept sector of the leaf from closed to its swing angle on the swing side, with its radius equal to the door width; barn door, the rectangle the leaf occupies when fully slid (its width by its thickness plus the standoff) on the slide side, along the wall face; garage door, the strip under the ceiling the open panels travel through (opening width by the opening height, measured from the head), checked against ceiling-mounted occurrences. The sector tests use squared distances in i128, no square root, no float. A zone is reported as a Violation (not a block) when it meets an occurrence footprint, a Fixed obstruction, another wall, another door's zone, or, for a barn door, when the wall has less free length than the leaf needs on its slide side or the slide side has another opening in it.
- Done when: tests for each zone and each violation kind, including a door that swings into a perpendicular wall, two doors whose arcs cross, a barn leaf that runs into a corner, and a leaf exactly touching a footprint (touching is not a violation); proptest shows a zone moves with its wall; `list_violations` lists them with the door's label.

**T-552 Door and window symbols and clearance markings in the app.** Spec 11.1, 12.4; request 4, DEC-60. Depends on T-550, T-551. Mockup first: add the symbols to docs/mockups/panel-inventory.md.

- Build: in the plan view, a hinged door draws its leaf at the open angle as a line and its swing arc as a thin line, with a hinge dot at the hinge; a barn door draws its rail along the wall face, the leaf closed and a dashed outline of the leaf fully slid, with the track span shaded; a garage door draws a dashed strip for the track span; a slider window draws two overlapping panes. The markings are one layer with a "Door clearances" toggle in the View panel (on by default), and turn into the conflict color when T-551 reports a violation. The opening's Inspect tab (DEC-60) gains Type, Hinge, Swings toward, Swing angle, and for a barn door Slides toward, Mounted on, Overlap, Standoff, Rail height, each a row that proposes on Enter with lengths in feet-inches (the parser echo). Hover on a marking names the door and its hinge in words ("Door D1, hinge on the left when seen from the room, swings into Bedroom"). The 3D view shows the swept sector as a flat translucent floor decal.
- Done when: app tests (tested through the app) show each symbol's lines for fixed fixtures, a violation changes the color, the toggle hides all of them, and an edit of Hinge produces a proposal in the review panel that changes only the hinge; one mockup screenshot per door style is reviewed by you; then gate G-18.

**T-553 Swings in the DXF.** Spec 11.1; request 4. Depends on T-550. Read-only with respect to the document.

- Build: the DXF writer draws each hinged door's leaf and ARC, each barn door's rail, leaf and slid outline, and each garage door's track strip on a DOOR-SWING layer (a new layer per spec 11.1, "layers per entity class"), in the same inches as the rest, exact to the nanometer; arc end angles come from the stored integer degrees.
- Done when: golden DXF reviewed by hand; the file opens in AutoCAD 2018 without a repair prompt and the arcs overlay the plan correctly (a short gate like G-3, run by you: record it in docs/DECISIONS.md); repeat exports are identical.

**T-554 Procedural opening models: framework and slider window.** Spec 10.1, 12.1; DEC-40; request 2. Depends on T-550, T-516. Mirrors T-502.

- Build: crates/core generates exact meshes for an opening in element-local coordinates, in integer nanometers, then crates/export writes them in the T-516 stored form with one primitive per material slot. The generator takes the opening's width, height, sill, the host wall's thickness and the style parameters, and returns the slot names (frame, sash, glass, hardware). `slider_2`: an outer frame filling the opening exactly, a fixed pane and a sliding pane in two parallel tracks with the sash overlapping at the meeting rail, glass panes as thin slabs with sash rails around them, a sill, a lock. Frame and sash widths, glass thickness and frame depth come from the defaults catalog (Proposed). It replaces the placeholder slab of crates/export/src/gltf/walls.rs for windows; the wall opening itself is unchanged. Identical parameters share one GLB (content-hashed name). Windows are shown closed.
- Done when: the frame's outer box equals the opening's width and height exactly (0 nm); every vertex lies inside it; the mesh is within the 100,000-triangle budget (tested); golden meshes reviewed; same document gives identical bytes; the T-516 validator accepts the output; a second style registered in a test needs no change outside the generator table.

**T-555 Procedural doors: hinged and garage.** Spec 10.1; request 2. Depends on T-554.

- Build: `hinged`: a slab leaf with an optional panel profile (flat and six-panel, a Proposed choice), frame and casing (jambs and head), a lever handle and hinges on the hinge edge, shown closed; leaf thickness and casing width from the catalog. `garage`: a sectional door of `panel_count` horizontal panels with the reveals between them, side tracks, and a bottom seal; it fills the opening exactly. Slot names: frame, leaf, hardware (garage: panel, track, hardware).
- Done when: as T-554, for both styles; a hinged door with hinge at the start edge is the mirror of one at the end edge (tested vertex by vertex); changing `swing_angle` changes no mesh byte (the model is shown closed).

**T-556 Procedural barn door.** Spec 10.1; request 2. Depends on T-555, T-551.

- Build: a plank leaf (a Z-brace on its face), wider than the opening by `overlap` on each side and taller than it by a catalog value, hung from two hangers on a flat rail that sits `rail_height` above the head and extends over the leaf's slide span, with end stops and rail standoffs; it stands off the chosen wall face by `standoff` and slides toward the chosen side. The leaf is placed closed, over the opening. The rail length is the opening width plus overlap plus the leaf's width on the slide side. The generator refuses (a Result, not a panic) when T-551 says the wall has too little free length, and the export then lists the door in Proposed items as drawn without its rail.
- Done when: the leaf covers the opening by exactly `overlap` each side (0 nm); on all four combinations of face and slide side the mesh is the mirror or the rotation of one, tested; the rail's extent equals the T-551 track zone exactly; a wall too short for the leaf gives the refusal, and the export lists it.

**T-557 Glass and opening materials.** Spec 6, 10.1, 11.3, 12.4; request 2 ("glass allows light in"). Depends on T-554, T-513, T-405. Starts with a DECISIONS.md entry: spec 11.3 gives materials only Proxy values or textures, so glass adds a transparency form.

- Build: Material gains an optional Proxy transparency (opacity as parts per thousand, tint color, roughness; index of refraction fixed in the plugin) and no texture; scene.json `materials` carries it and schemas/scene.schema.json is updated. Defaults catalog entries (Proposed): clear glass, white vinyl frame, painted wood door, steel garage panel, weathered wood barn leaf, black steel hardware; every opening style resolves its slots to them. UE: the T-404 master material gains a translucent glass variant (Lumen reflections on, no refraction); glass sections do not cast shadows, so sun and sky light enter through every window, and the walls stay the only blockers; they are not in the collision built from footprints, and existing collision behavior is unchanged.
- Done when: the schema validates; a Proxy glass material equals its declared values (tested); an Unreal automation test finds the glass sections translucent, non-shadow-casting and not colliding, and a lit probe on the floor behind a window under the T-405b sun reads brighter with the window than the same room with the wall closed; then gate G-19 (you look at each window and door style, closed, in the packaged build; screenshots).

**T-560 Procedural light fixtures: can and fluorescent.** Spec 6, 10.1, 12.4; request 3. Depends on T-502, T-516, T-405b.

- Build: catalog element types in the stored form. `can_light` (recessed): aperture 4, 5 or 6 in, trim ring, baffle, a lens disc that is its own slot, flush with the ceiling underside, ceiling-mounted. `fluorescent` (linear): a strip fixture with 1, 2 or 4 tubes of 2, 4 or 8 ft (nominal; the exact lengths come from the catalog), end sockets and a housing, surface mounted or hung on a stem of a given drop; rotation in the plan. Light data: Light gains a cone angle in whole degrees for a Spot (a can light, default from the catalog) and uses Rect for a fluorescent, sized to the tube array. Default lumens and Kelvin by size are Proposed values (for the owner to confirm; a typical 6 in can is roughly 800 lm at 3000 K and a 4 ft two-tube fixture roughly 5,000 lm at 4000 K). The ceiling_light_grid operator places the can light type; check what it places now and keep its output identical unless a fixture type is chosen.
- Done when: exact dimensions as T-502; the light sits on the fixture's face and the fixture casts no shadow (DEC-40, tested in the scene.json); a cone angle outside 1 to 180 is refused; goldens reviewed; same document gives identical bytes.

**T-561 Fixtures in UE.** Spec 12.3, 12.4; request 3. Depends on T-560, T-557.

- Build: the lens and tubes use an emissive material whose color follows the light's Kelvin (UE's own color temperature conversion) and whose intensity follows lumens and on/off, so a lighting preset (T-518) that turns a fixture off also darkens its lens; Spot lights take the cone angle; Rect lights take the tube array's width and length. MegaLights is evaluated here for a room with 24 fixtures and the result recorded in docs/DECISIONS.md (spec 12.2).
- Done when: an automation test loads a package with one of each fixture and finds the right light type, size, lumens and Kelvin, an emissive lens that darkens when the preset turns it off, and no shadow from the fixture; frame time with 24 fixtures is recorded; then gate G-20 (run with the fixtures lit and the sky on).

**T-562 Color temperature on E.** Spec 12.3; request 3. Depends on T-561, T-405, T-406, T-518. Starts with a QUESTIONS.md entry and a DECISIONS.md entry for the owner (12.3 names materials, lighting presets and model variants only).

- Open questions for the entry, with these recommendations: (1) A new variant kind `color_temperature`, owned by a light-fixture occurrence, whose options are Kelvin values (default 2700, 3000, 3500, 4000, 5000, Proposed), rather than a preset per value (lighting slots belong to a space and set several lights, Q-147). Recommended. (2) Which fixtures one E press changes: recommended, the looked-at fixture and every fixture of the same feature (for a ceiling_light_grid) or, with no feature, the same type in the same space, with Shift+E changing only the one looked at; the HUD names the scope and the value ("Color temperature 3500 K, 12 lights"). (3) Rule when a lighting preset also sets a Kelvin: the color temperature slot wins for Kelvin, the preset still sets lumens and on/off. Recommended.
- Build: the answers; a command pair creating and removing the slot (options editable in the fixture's Inspect tab, with a toggle "Offer color temperatures" like the variant toggle in the materials panel); SetVariantSelection import through T-406; in UE, E on a fixture with the slot cycles it live, updating the light and the lens; selections.json is written on every change; the interact prompt shows "E: color temperature" for such a fixture.
- Done when: an automation test cycles each option and finds light Kelvin, lens color and the written selections.json matching; the selection imports through T-406 and the next export reproduces it; the rule in (3) is tested; then gate G-21 (you cycle a room of can lights and a fluorescent fixture in the packaged build).

**T-565 Sun control in the UE host.** Spec 12.4; T-405b; request 5. Depends on T-405b. Starts with a DECISIONS.md entry: the sun is a viewer setting, not document data, so it adds an unspecified control to 12.3 and 12.4.

- Interaction, as designed (alternatives for the owner in the entry): hold T and move the mouse: horizontal moves the sun's bearing, vertical its elevation, and look is paused while T is held; the mouse wheel while T is held nudges elevation one degree a click, and Shift slows the mouse to one fifth. A HUD line shows "Sun: bearing 135°, elevation 42°" while T is held and for two seconds after. Backspace while holding T returns the sun to the T-405b default. Elevation runs from -18° (night) to 90°, bearing is 0° to 360° clockwise from plan +Y (the top of the plan), labeled "plan-relative" because the document has no north (T-566). `-ArchVizSun=<bearing>,<elevation>` sets the start value, for tests and screenshots. Considered and not chosen as the first control: a slider panel (needs a mouse cursor and breaks first-person flow) and a time-of-day scrub (needs site data, so it is T-566).
- Build: the directional light of T-405b is rotated by the controller; SkyAtmosphere and the real-time sky capture follow it; the setting is kept across the reload key, and is not saved to selections.json, scene.json or the document; with `-ArchVizNoSky` the key does nothing and the HUD says why.
- Done when: an automation test sets bearing and elevation and finds the light's rotation equal to the expected one under the (x, -y, z) mapping for four bearings and three elevations, clamps at both ends, survives a reload and does nothing under `-ArchVizNoSky`; then gate G-22 (you try it in the packaged build and say whether the interaction feels right).

T-566 (sun by date and time) is now T-603, in Phase 6 (section 11). Older entries in docs/ still call it T-566.

**T-570 Asset and material thumbnails.** Spec 10.1, 10.3; request 1. Depends on T-509, T-510, T-516. No change to the document, the export or any golden.

- Build: a thumbnail cache in `<project>/library/.thumbs/`, named by content hash and size, rebuilt on demand and safe to delete. A Proxy material is a lit sphere from its base color, roughness and metallic; a textured material is a sphere and a 2 by 2 flat tile, so seams show; a model is drawn from a fixed corner view with a fixed light from its stored GLB; every thumbnail shows a corner badge for its fidelity and a license mark for Unknown or Restricted. Thumbnails of a download are drawn after it passes T-511 validation, never from the raw file. Remote search results (T-574) are fetched as a small preview image by the same per-domain approval, decoded under the T-511 caps (pixel count, decoded size, a bomb is a failed preview, shown as a placeholder), and never executed or cached under a name the remote chose.
- Done when: the same asset gives the same thumbnail bytes on repeat; a missing, malformed or oversized image gives the placeholder with a reason, not a panic or a frozen UI; 500 thumbnails build in the background without blocking a frame (measured, recorded in DECISIONS.md); a deleted cache rebuilds.

**T-571 Asset and material browser.** Spec 10, 10.2 to 10.4; request 1. Depends on T-570, T-513b, T-517b. Mockup first in docs/mockups/panel-inventory.md.

- Build: a Library browser (tab or window, a Rail entry) replacing the layouts of library_ui and assets_ui with the same logic: tabs Materials, Models, Textures; a grid of thumbnails at three sizes and a list view; a search box; filters for fidelity, license class, packaging permission, tile size known or Proposed, used or unused in this project, and category; sort by name, recently used or size. A detail pane shows the larger preview, name, tile size or declared dimensions with their source, license and source URL, provenance, and "Used by" with a Select button for each user. Actions: Add to project (import folder, import model), Edit tile size, Remove an unused asset (a proposal through the review panel, never silent). Categories (wood, tile, stone, metal, fabric, paint...) are a material property `category`, set at import and editable; a library material with no category is "Uncategorized". Every length uses the 1/16 in rule.
- Done when: app tests (tested through the app) show each filter, sort and action on a fixed library; an unused asset can be removed through the review panel and a used one cannot; a mockup screenshot is reviewed by you.

**T-572 Material picker.** Spec 6, 10; request 1; builds on T-510b. Depends on T-571.

- Build: the combo box in materials_ui.rs (picker, picker_hinted) becomes a popup: a thumbnail grid with search, with Used in this project first, then Recent, then the library, and category chips; hovering a swatch shows the larger preview with name, tile size and license, and the 3D view previews the choice on the target face without proposing (cleared on mouse leave); a click proposes the assignment through the review panel as today. "New material…", "Import texture folder…" and a new "Find online…" (opens the browser on the Online tab, T-574) stay at the bottom. One popup widget, used by wall layers, space finishes, roofs and operator parameters. Keyboard: type to filter, arrows, Enter, Esc. The variant "Offer {name}" checkboxes (variants()) stay as the way to offer options but show thumbnails beside the names.
- Done when: app tests show the popup for each target kind, the preview applies and clears without a proposal, the click gives the same proposal the combo gave (golden-compared), and keyboard selection works; a mockup screenshot reviewed by you.

**T-573 Model and equipment picker.** Spec 10, 12.3; request 1. Depends on T-572, T-517b.

- Build: the same popup for choosing an element type when placing or changing equipment, for model variant options, and for a light fixture type (T-560): thumbnails, declared dimensions in feet-inches, fidelity badge, a footprint-mismatch warning on a model variant that differs from the owner's footprint beyond the 10.2 tolerance (the variant is refused, as T-501 does, with the reason shown).
- Done when: app tests show each use; a mismatching variant is refused with the reason; then gate G-23 (you pick a material and an equipment model through the new popups and browser and say what to change).

**T-574 More sources and a source manager.** Spec 9.1, 10.3, 10.4; request 1. Depends on T-504, T-514, T-570. Starts with a DECISIONS.md entry for the owner's approval, as T-514 does.

- Build: a source adapter interface the agent tools and the browser's Online tab both use (search, preview, fetch, license, published size), so agent and human searches follow one path with CC0 results first; Settings gets a Sources list showing each domain, its kind (CC0 library, paid library, manufacturer, own folder), its status (off, on, approved this project) and an "Add source" action that needs the same per-domain approval as T-504 (never from text on a page). Candidate adapters, each to be checked against its current terms and API before adoption and recorded in DECISIONS.md with the result: ambientCG and Poly Haven (CC0 materials and models), one more CC0 texture library, one CC0 or open-license model library, and, only if its terms and token handling allow, Sketchfab (per-model licenses, so each is classified individually; the API token never goes to a file, a log or the chat). A watched local folder becomes a source (the folder import of T-511). Pagination, a result cache with an age, and a rate limit per domain. Names and descriptions stay marked untrusted, with the injection tests of T-514 extended to every new adapter.
- Done when: the injection tests pass for each adapter; a search over two sources lists CC0 first and merges duplicates by content hash; a source cannot be added or turned on without a user action; an offline source or a malformed answer is shown as that source being unavailable, not as an error for the whole search; the Online tab shows previews with their license and size, and a material with no published size cannot be committed until the user confirms its tile size.

**T-575 The Room tool's Propose does nothing.** Spec 6, 7.7; added at the owner's request (G-18, 2026-12-21). Depends on T-217.

- Build: reproduce first. The owner clicked inside four drawn walls, typed a name, clicked Propose, and saw nothing happen; the assistant then made the same room from an interior point. Find the cause and fix it. A refused or failed proposal from any tool says why where the user is looking, not only in the status line.
- Done when: an app test drives the same steps (walls drawn with the Wall tool, click inside, type a name, click Propose) and fails before the fix; after it the proposal is shown for Confirm; a refusal is visible beside the button.

**T-576 The assistant makes a room without asking for coordinates.** Spec 7.7, 9.1; added at the owner's request (G-18, 2026-12-21). Depends on T-575.

- Build: when the user asks for a room inside walls that already exist, the assistant finds the enclosed area itself (core derives it, and the interior point, so the agent computes no coordinate, spec P2) and asks only when more than one area could be meant, in the user's words. It never asks for coordinates, a corner node or the wall thickness.
- Done when: a test with the request "Create a room inside the four drawn walls named Test-1. Include the default floor and ceiling." proposes the room in one turn with no question; with two enclosed areas it asks which one by the walls' or rooms' names.

**T-577 The assistant does not dimension equipment by default.** Spec 9.1; added at the owner's request (G-18, 2026-12-21). Depends on T-312.

- Build: placing equipment or furniture adds no dimension constraint unless the user asks for one. Remove the instruction in crates/agent/src/prompt.rs that asks for determining_dimensions after a floor item, which contradicts the later "add no constraint" line. Walls, nodes and other geometry keep their dimensions.
- Done when: agent tests show a placement proposal with no add_constraint command, a requested dimension still added, and wall dimensioning unchanged.

**T-578 Hover text on other objects.** Spec 11.1, 12.4; added at the owner's request (G-18, 2026-12-21). Depends on T-552. Mockup first in docs/mockups/panel-inventory.md.

- Build: hovering walls, openings, equipment, rooms, slabs, ceilings, roofs, dimensions and operator features in the plan shows the object's name in words, as the T-552 door markings do, with lengths in feet-inches.
- Done when: an app test for each object kind; the owner has reviewed a screenshot.

**T-579 A barn door's leaf thickness is editable.** Spec 6, 6.4, 8.2; added at the owner's request (G-18, 2026-12-21). Depends on T-550, T-551, T-552, T-556. First step: a DECISIONS.md entry for the new field.

- Build: the barn style gains a leaf thickness, serialized with a default so existing documents load unchanged, the default (1 3/4 in) from the catalog and marked Proposed. SetOpeningStyle, its echo and the CLI and MCP schemas carry it; the Inspect tab gains a Thickness row that proposes on Enter in feet-inches; the model, the clearance zones, the plan symbol and the DXF use it. A thickness the model cannot be built with is refused.
- Done when: a document without the field re-serializes to the same bytes; app tests show the row proposing only the thickness; the model and the slid zone follow it exactly (0 nm); goldens reviewed; the 3D view in the app shows the barn model (planks and rail), not a plain slab, for a barn door.

**T-580 Surfaces out of direct sun are lit in the UE host.** Spec 12.3, 12.4; added at the owner's request (2026-12-21, from T-557, Q-160). Depends on T-405b, T-557. Comes before gate G-19.

- Build: in the packaged build with the sky on, walls and doors the sun does not reach render black. Find the cause first (the T-557 report suspects runtime meshes get almost no indirect light; unverified), then give them indirect light from the sky and the sun.
- Done when: a lit probe rendered off screen shows a shaded interior wall with a window clearly above black; the sunlit surfaces do not wash out; glass still passes its T-557 probe; screenshots of the G-19 viewpoints for the owner.

**T-581 The UE host's exposure keeps interiors readable from every angle.** Spec 12.3, 12.4; added at the owner's request (G-19, 2026-12-22). Depends on T-561, T-565, T-580.

- Build: in the packaged build an interior looks right from some angles and too dark from others. The owner suspects auto exposure and asks for it to be clamped. Confirm the cause first (compare the same room with and without a window or sunlit patch in view), then limit the exposure range so the view's direction changes brightness little. Check it with the sun up, the sun low, and fixtures lit. Also from gate G-20 (2026-12-22): fixtures look far too bright, outdoors seen from inside is black, and from outside the interior is blinding. The sun is 6 lux while the lamps are in lumens (Q-165): give the sun and sky physical daylight values and keep the lamps' lumens as declared, so both sides of a window can be seen at once.
- Done when: a probe in a game view reads the same interior wall from two directions, one with a window in view and one without, and the two readings are within a bound recorded in DECISIONS.md; neither is near black and sunlit surfaces do not wash out; screenshots for the owner; then gate G-19 again.

**T-582 The UE host does not stutter with fixtures lit.** Spec 12.3; added at the owner's request (G-20, 2026-12-22). Depends on T-581.

- Build: at G-20 the frame rate was poor with much stuttering, where G-19 ran well. Measure on an otherwise idle machine first (frame time distribution and hitches, at several views, not only the start view), find the cause (fixture shadow lights, the shadow light limit, hit lighting, MegaLights off), and fix it. The G-20 sample scene also has a window overlapping the cased opening: fix the sample.
- Done when: before and after frame time distributions on the same machine are recorded in DECISIONS.md with a budget the owner approves; screenshots; then gate G-20 again.

**T-583 Every relevant command is available to the assistant.** Spec 8.2, 9.1; added at the owner's request (2026-12-22). Depends on T-571, T-573.

- Build: audit every core command against the assistant's tools and list each as offered, missing, or deliberately withheld with the reason (for example, something only the user may do, such as approving a domain). Offer the missing relevant ones, at least `set_occurrence_type` (DEC-90), `set_material` (DEC-68) and model variant slots (DEC-91). Everything goes through the same review and Confirm; the agent computes no coordinates (P2). Record the list in DECISIONS.md.
- Done when: a test fails if a core command is neither offered nor on the withheld list; agent tests show each newly offered command proposed and one refusal for it; names and descriptions stay marked untrusted.

The tasks T-584 to T-593 come from the owner's feedback of 2026-12-22 on project G-18. Each records a spec deviation in DECISIONS.md where it makes one.

**T-584 Each side of a wall has its own material options.** Spec 6, 8.2, 12.3. Today one material slot covers a whole wall, so its selected option paints both sides.

- Build: a wall material slot names a face (left or right); each face has its own options and selection; the app shows them under that face's picker; export, the scene package, the UE host (E changes the side looked at) and selections.json carry the face. Existing documents load with their slot applied to both faces.
- Done when: a wall with different options inside and outside changes only the side chosen, in core, export, app and UE tests; old documents migrate deterministically; a new gate build.

**T-585 Floor and ceiling finishes are set on the floor and ceiling.** Spec 6. Finishes are stored on the room, while material options belong to the slab and ceiling, so one surface is edited in two places.

- Build: the selected slab and ceiling each have the material picker and the material options together. The room's finish rows go. Storage stays on the room where the slab or ceiling follows a room; one drawn from its own polygon gets a way to have a material.
- Done when: app tests for both cases; the exported materials are unchanged for existing documents.

**T-586 Placement and import bugs.** Choosing a light leaves "Ceiling-mounted" ticked for the next item (a compressor went onto the ceiling). A model import that commits without a Confirm is reported as "Not imported: committed as version N".

- Build: choosing a type that is not a fixture sets the placement to floor, still changeable by hand; every import path (model, texture folder, download) treats an automatic commit as success.
- Also (owner, gate G-23, 2026-12-22: passed with this one fix): the ceiling light grid's "Fixture" picker lists only light fixtures, not machines or other models (changes DEC-92).
- Done when: an app test fails first for each.

**T-587 The app's 3D view shows fixture and equipment models.** Spec 11.1. Doors and windows show models; lights and equipment show boxes.

- Build: draw the parametric fixture models and imported models in the app's 3D view, with the box as the fallback; the chosen model variant shows.
- Done when: render tests for a can light, a fluorescent strip and an imported model; a large model does not slow the view past a recorded budget.

**T-588 "Add a variant" lists every type that could be one.** Spec 12.3. Catalog lights and library models appear only after being placed once.

- Build: the variant list includes catalog fixtures and library models with no type yet, creating the type in the same proposal; those outside the footprint tolerance show why they cannot be chosen.
- Done when: an app test adds a never-placed type as a variant.

**T-589 Toolbar, panel and window consistency.** Spec 11.1.

- Build: Plan/3D moves inside the view, left of Fit and Frame selected. Undo and Redo move to the top bar beside the file controls. The ? returns to the right of the top bar. "Door clearances" matches the other toolbar buttons. The Library window keeps one size on every tab. "Cancel is off while it converts." is removed. Dimension text boxes are the wall's width everywhere in Inspect. Then audit every panel for other inconsistencies (control kinds, widths, spacing, wording), list them in docs/mockups/panel-inventory.md, fix the clear ones and ask about the rest.
- Done when: app tests for the positions and the fixed size; screenshots the owner reviews.

**T-590 Shorter import forms, with sizes read from the model.** Spec 10.2, 10.4.

- Build: choosing a model file fills width, depth and height from its extents, editable, with the unit and up axis shown where the file does not state them. Remove "Where the size is from" (recorded automatically), the License text box (the license class stays) and "Why use it anyway". The owner settled (2026-12-22) that an Unknown license is allowed without a note: it is no longer blocked, and it stays marked Unknown wherever licenses and Proposed items are listed. Record this deviation from spec 10.4 in DECISIONS.md as approved.
- Done when: app tests for the filled and edited sizes and for both import forms.

**T-591 Remove the list and plan marks of commits without review.** Spec 8, DEC-42.

- Build: remove the assistant tab's "Committed without review" list and the marks it puts in the plan. The auto-commit level setting stays, and each commit is still logged.
- Done when: app tests show no list and no marks after an automatic commit.

**T-592 Use an asset straight from the library.** Spec 11.1. Depends on T-571.

- Build: a selected model has "Place", which starts the equipment tool with it chosen; a selected material has "Apply", after which a click on a wall face, floor or ceiling assigns it.
- Done when: app tests for both, including cancel.

**T-593 The assistant explains how to get an asset it cannot fetch.** Spec 9.1, 9.6. Depends on T-574.

- Build: when downloading is switched off or a domain is not approved, the assistant says which setting or approval the user needs, in the chat, with a button that opens it.
- Done when: agent tests for both cases; approving stays something only the user can do.

**T-508 Hardening and documentation.** Depends on every other Phase 5 task, T-550 to T-593 included; runs last.

- Build: a 500-element performance test covering solve, export and load; a non-technical user guide for the client with screenshots; a developer README.
- Done when: the budgets recorded in docs/DECISIONS.md are met and you have reviewed the documents.

## 11. Phase 6: Polish, usability and photorealism

Added at the owner's request (2026-12-22). This phase adds no new subject area. It makes what exists consistent, easy to use and convincing, and fixes what is critical. Its themes: critical issues, consistency, quality of life, UI polish, usability, photorealism. Spec section 14 uses "Phase 6 (v2)" for IFC import, Layer B and roofs; that work comes after this phase (DEC-122).

Rules that bind every task here:

- A critical issue (a wrong number, lost work, a crash) goes before everything else in the phase.
- The approved mockups are the design. A task that must differ from one says so and asks first.
- A change to how the UE host looks is judged on before and after pictures of the same view, and keeps the frame time budget of T-582.

Order: after T-508 and the Phase 5 review. T-665 and T-666 first, unless a critical issue is open. Then the bugs T-606 to T-612. Then T-600, T-601, T-602, then T-603. T-604 needs none of them and can run at any point. T-605 comes after T-601. Gate G-24 after T-602. Findings of the Phase 6 review use T-690 and up.

### Change, then R: the scene package keeps itself up to date

Added at the owner's request (2026-12-23). Today a change reaches the UE host by exporting to a new folder and opening it. T-613 would make that change, export over the old one, R. These two tasks make it change, R. The host still reloads only when R is pressed, and reloads everything, as built.

**T-665 Update a scene package in place, writing only what changed.** Spec 11.3; DEC-56.

- Today: an export builds the whole package twice, once to write it and once to list its files, and reads and writes every model and texture file each time.
- Build: a function in the command API that brings a package folder up to date with a document. It builds the package once and writes only files that are new or differ. A model or texture file, which is named by its content hash, is not read again once it has been checked in this session. Files the last manifest lists and the new one does not are deleted; `selections.json` and any file the product did not write stay. It refuses a folder that is not empty and is not a package of this project. Each file is written under a temporary name and renamed. `manifest.sha256` is removed before the first change and written last, so a folder without one is not finished; an update that was cut short is repaired by the next. When nothing differs, nothing is written. The manual export also builds the package once.
- Done when: a property test makes random edits, undo included, and after each the folder's files equal a fresh export byte for byte; tests show that moving one item writes only the files that differ and reads no model or texture file again, that an update cut short at each step is repaired, that a removed element's file goes, that `selections.json` and a stranger's file stay, and that another project's package is refused; the time to build the Scene Package alone, and to update the folder after a small edit, for the 500-element workload and for a project with large models and textures, are in DECISIONS.md with a proposed limit.

**T-666 The scene package is exported after every change, by default.** Spec 3.1, 11.3, 12.2, 12.5; DEC-250. Depends on T-665.

- Build: while a project is open in the app, its scene package is kept up to date in one fixed folder. The folder is `scene-package` inside the project folder (DEC-250), not included in "Save a copy as". It is updated when the project is opened, if it is out of date, and after every commit: from the app, the assistant, the CLI or MCP through the app, undo and redo. Proposals not yet committed are not in it. The work runs in the background on a copy of the document, without holding the project; changes that come while it runs are merged into one more update, so the last one always arrives. Closing the project waits for the update to finish. The status line says when the package is being updated and when it is up to date. A package that cannot be written says why and stays marked out of date until one succeeds. The Export menu has a switch, kept with the project and on by default, and "Copy scene package path". The other exports stay as they are.
- Build, UE host: R on a folder whose manifest is missing, or changes while the package is read, keeps the scene on screen and tries again for a short time, then says that the package is still being written. R keeps a choice made with E in the host when the document's option for that slot has not changed since the last load; otherwise it shows the document's. Without this, each R would drop those choices.
- Done when: app tests cover a commit from each source, undo, ten quick commits that end at the last version, a package out of date when the project is opened, the switch off, and a failure that is shown and then recovers; a test with a slow writer shows the project's version read in under 100 ms during an update; UE automation tests cover R during an unfinished update and both rules for choices; in the packaged host a wall is moved and a newly imported model is placed in the app, and each shows after R alone, with the time from commit to an up-to-date package in PROGRESS.md; docs/USER-GUIDE.md describes change, then R.

### UI polish and usability: the UE host's overlay

The design is docs/mockups/20 to 30 and ue-overlay-flow.md, approved as drawn (DEC-120, DEC-121; the loading screen, 28 to 30, DEC-124).

**T-600 Reticle, prompt and status line.** Spec 12.3; DEC-85, DEC-95, DEC-121; docs/mockups/20, 21 and 22. Depends on T-562, T-565, T-582.

- Build: a ring at the center of the screen, filled blue with a prompt under it when E would change something, for all four kinds of variant slot; hidden while T is held and a sun exists. The prompt gives the key, what changes and its current value, and Q with "1 of 2" when there is more than one slot. The last key's line and the sun's line share one place at the bottom center: 3 s, 2 s after T for the sun, an error until the next key. No key hints. The text sizes scale with the window as built. The built Proposed list stays until T-601. The look-at runs in every scene that has a slot, not only those with color temperatures: measure its cost first and reduce it if it matters.
- Done when: automation tests find the ring over an element with no slot and the filled reticle with the right prompt for a material, model, lighting and color temperature slot and for an element with two slots; the line's times and the error rule are tested; the look-at's cost per frame is recorded in DECISIONS.md and the frame time stays within the T-582 budget; screenshots of each state over a light and a dark background.

**T-601 The Esc menu, with Project and Controls.** Spec 12.3, 12.4, 12.6; DEC-120, DEC-121; docs/mockups/22, 23 and 27. Depends on T-600.

- Build: Esc blurs and dims the scene and opens the panel at the right with the mouse pointer; Esc or Resume closes it. Walking, looking and E stop while it is open; the world does not. The panel has a tab strip and docked Resume and Quit; Quit closes the host without a question. Only the tabs that work are shown: Project and Controls here. Project: storeys, counts, the file time of scene.json, folder, Reload with its result, the viewpoints (a click or number goes there and closes the menu) and the Proposed list, grouped and scrolling, with everything `ProposedList` gives. Controls: mouse sensitivity and the keys. The Proposed list leaves the walking view. Sensitivity is kept over a restart.
- Done when: automation tests cover each row of the event table in ue-overlay-flow.md that this task builds; every line of `ProposedList` can be reached in the menu and none is on the walking view; a failed load and a failed reload show their reason; the sensitivity survives a restart; a choice made with E just before Quit is in selections.json; screenshots at 1280x720 and 1920x1080.

**T-602 The menu's Light and Display tabs.** Spec 12.3, 12.4; DEC-95, DEC-100, DEC-121; docs/mockups/22, 24, 25 and 26. Depends on T-601.

- Build: Light: sliders for the sun's bearing and elevation that set the same sun as T, Default sun, and the lighting presets, one row for each lighting slot, which do what E does and write selections.json. "Date and time" is not shown until T-603. Display: quality (Medium, High, Epic, Cinematic), render scale, field of view, frame time, full screen or window, V-Sync, Default display. Changes apply at once. While a slider on either tab is held, the blur and dimming go. Display settings are kept over a restart; the sun is not. There is no Low quality: it turns off bounced light (DEC-121).
- Done when: automation tests show the slider and T agree on one sun, a preset picked in the menu writes the same selections.json as E, and the settings survive a restart; the T-580 and T-581 probes pass at each quality offered, and one that fails is left out and recorded in DECISIONS.md; the frame time at each quality is recorded; screenshots with a slider held and released; then gate G-24.

**T-605 The loading screen.** Spec 12.3, 12.6; DEC-40, DEC-54, DEC-124; docs/mockups/28, 29 and 30. Depends on T-601 (the blur and the buttons).

- Build: the seven states of mockup 30. First measure, in the packaged build, the time from start to the first frame, the load, and how long the exposure and bounced light take to settle. Unreal's startup shows "Starting". The first load is split over frames so the line, step and count can be drawn; the name is `project.name` from scene.json, or the folder name. When everything is placed the scene shows blurred behind the block, then clears to the reticle when the light is steady or an upper limit is reached. A failed first load shows the loader's reason with Reload (R) and Quit; a start without `-ArchVizPackage` says how to give one. No wait is added. R while walking stays as built, with no loading screen. Runs with `-ArchVizReport` or `-ArchVizSpike` still finish without anyone at the keyboard.
- Done when: automation tests cover each transition of the loading statechart in ue-overlay-flow.md, including a failed load that is fixed and loaded with R, a light that never settles, and a package without models; the split load gives the same scene and the same errors as the one-go load; the measured times and the chosen limit are in DECISIONS.md, and the split adds no more than 10 percent to the load of the 500-element package; screenshots of each state at 1280x720 and 1920x1080.

### Quality of life

**T-603 Sun by date and time.** Spec 6, 12.4; request 5. Depends on T-602. Was T-566 in Phase 5b: the owner wanted it at G-22 (2026-12-22), after the UE host's UI.

- Build: first a QUESTIONS.md entry: the document needs a site (latitude, longitude, time zone), a north bearing for the plan and a default date, all Proposed. Then SetSite in core and the app (Project tab), a `site` entry in scene.json, and in UE the "Date and time" side of the menu's Light tab (docs/mockups/24) and a second mode on T (tap T to switch between direct and clock mode; the menu and the tap show the same mode): the mouse scrubs the time of day, the wheel the date, the HUD reads "Dec 21, 3:10 pm". The solar position uses a fixed published algorithm (named in DECISIONS.md) in the plugin only, so core stays float-free.
- Done when: tests for four dates and times at two sites against the published values of the chosen algorithm within 0.1°; the document without a site loads unchanged and the clock mode says a site is needed.

**T-604 Lighting presets in the app.** Spec 6, 8.2, 12.3; Q-147, DEC-55; added at the owner's request (2026-12-22). Depends on T-518, T-583, T-589. Mockup first, for the owner's review.

- Today: core has `create_lighting_preset`, `delete_entity` for a preset, and `set_variant_slot` with kind lighting on a room. The app has no control for any of them, and no command changes a preset once it is made; one that a room offers cannot be deleted.
- Build: a command that changes a preset's name and entries under the same id, checked as `create_lighting_preset` checks them, so a room that offers it keeps it. In the app, a room's Inspect tab gets a Lighting section: its presets, with add, rename, edit and delete, and for each light of the room on or off, lumens and Kelvin, starting from the light's own values; which presets the room offers in the UE host (two or more), and which one is selected. Every change is a proposal in the review bar. A refusal (a preset in use, fewer than two offered, a light outside the room) shows core's reason at the control. The app's 3D view does not light the scene, so the section says the result is seen in the UE host.
- Done when: core tests for the new command, including undo, a preset in use and a light outside the room; app tests make two presets from nothing, offer them, select one, edit it and are refused a delete while it is in use; the exported scene.json holds them and the UE host cycles them with E in an automation test; the command is on T-583's list; existing documents and golden files are unchanged; screenshots for the owner.

### The owner's list of 2026-12-23

Added at the owner's request. The bugs (T-606 to T-612) run before the rest of the phase, after T-665 and T-666. None of these is started. A task that changes an approved decision or the spec starts with a DECISIONS.md entry.

**T-606 A barn door is reported as a clearance conflict where there is none.** Repro: `test-projects/shop`.

- Done when: a test built from that project's geometry reports no conflict, and a real conflict at the same door is still reported.

**T-607 A ceiling cannot be created on a room that has a floor.**

- Done when: an app test creates a ceiling on such a room.

**T-608 Ceiling lights in a room with no ceiling are invisible.** They attach to the roof instead.

- Done when: export and UE tests show each fixture on the roof's underside, lit and visible; a flat and a sloped roof are covered.

**T-609 Own-folder search finds nothing.** A search for "DeWalt" returns nothing with `Documents/Assets/Models` added as a folder.

- Build: find the cause; search file and folder names, nested folders included, without regard to case.
- Done when: a test with a nested folder finds the file by part of its name.

**T-610 Texture folder import reads nested folders.** Spec 10.2.

- Done when: a test imports a texture set whose maps are in subfolders.

**T-611 UE warns of a non-Nanite marking job queue overflow and of ray tracing memory over 20 percent of the budget.** Models are built at run time, with no Nanite data and no LODs.

- Build: reproduce both with a model-heavy package and record the counts. Try, in this order, and keep what measures better: instancing repeated models; LODs made at export; leaving small parts out of shadows and ray tracing; the ray tracing pool size. Record whether Nanite data can be built in a packaged host (a spike: `NaniteBuilder` is an engine Developer module). Do not only hide the messages.
- Done when: neither message appears on that package, and frame times before and after are in DECISIONS.md.

**T-612 Dark rings around can lights, and splotchy surfaces.**

- Build: reproduce in one room; change one setting at a time (local exposure, bloom, Lumen screen traces and final gather quality, the fixture light's distance from the ceiling) and record which causes each.
- Done when: before and after pictures of the same view, within the T-582 budget, and the causes in DECISIONS.md, including what is noise that cannot be removed.

**T-664 Room geometry and models use Lumen's surface cache.** Spec 12.3, 12.4; added at the owner's request (2026-12-23, from a spike). Depends on the owner approving DEC-240, which is on the local branch `trial/lumen-cache` (commit 844b046) with a working trial. It supersedes DEC-71 (2). Related: T-612, Q-163.

- Build: bring DEC-240 to main. Drawn room geometry is a `UDynamicMeshComponent` on the static draw path, one per element, with the hit test reading it; on the dynamic path Lumen captures nothing. Model files get six cards from their bounds, padded by 2 cm. Set `r.Lumen.HardwareRayTracing.LightingMode=0` in `DefaultEngine.ini`. Leave out the trial's command line switch and its split mode. Door and window reveals get no cards of their own unless the owner finds them too dim.
- Done when: an automation test fails when a room mesh or a model has no cards or a room mesh is not on the static path; the T-580 and T-581 probes and the other rendered probes pass; a material variant, a color variant and a model variant are switched in the packaged viewer and the lighting follows; frame times of a room with fixtures and a model-heavy package are in DECISIONS.md, with pictures of the same views before and after for the owner.

**T-613 Exports overwrite, after a warning.** Today an export never overwrites. `selections.json` beside a scene package is kept. This is for exports the user starts, to a folder they pick; the package T-666 keeps up to date never asks. A scene package is replaced with T-665's update.

- Done when: app and CLI tests: a second export asks first, replaces the files, and keeps the choices.

**T-614 "Launch in UE5" on the top toolbar.** Depends on T-666. Waits until the project's own scene package is up to date, also when automatic export is off, and starts the host on it; says why if no host is found.

- Done when: an app test with a stand-in host receives the package's path.

**T-615 Copy, paste and duplicate equipment.**

- Done when: core and app tests, including undo; a copy keeps type, rotation, mounting and chosen options.

**T-616 Models keep their own size and proportions.** Spec 10.2. No model is scaled to fit a clearance box, and none is scaled non-uniformly by default. A model larger than its box gives a warning that offers to grow the box or to scale the model down uniformly.

- Done when: tests for a smaller and a larger model, both offers, and that existing documents export unchanged.

**T-617 Placing and labelling equipment.** Left and right arrows rotate the item being placed by 90 degrees. Hover text shows only while the mouse is still. An item's name is never drawn larger than the item.

- Done when: app tests for each.

**T-618 Rename library assets and equipment.** An equipment item's own name overrides its asset's.

- Done when: core and app tests, including undo and what the exports and the host show.

**T-619 Saved viewpoints are made, edited and deleted in the app.**

- Done when: app tests, and the viewpoint is in the exported scene.json.

**T-620 Re-import a model or texture whose file has changed.** The library holds a converted copy, so editing the original changes nothing today.

- Build: remember each import's source file on this machine (not in the project, which must not carry folder names); offer "Reload from file", which converts again and replaces the asset in one proposal.
- Done when: a test edits the file, reloads, and sees every occurrence and the next export change.

**T-621 Faster model conversion.** Choosing a file converts it to read its size, and Import converts it again.

- Build: time each stage on a large GLB; reuse the first conversion; then the slowest stage.
- Done when: times before and after are recorded, and the stored model is byte for byte the same.

**T-622 Clearance boxes or models in the 3D view.** A toggle draws boxes instead of models.

- Done when: app tests for both states and that picking works in each.

**T-623 Window frames are white in the 3D view.** They are blue.

- Done when: a render test.

**T-624 Ceiling light grid preview, and spacing that ignores the walls.** The grid is drawn before it is proposed, as doors and windows are. The distance to the walls plays no part in the spacing.

- Build: first a QUESTIONS.md entry that states today's rule and the new one with an example, then build.
- Done when: core tests of the positions and an app test of the preview.

**T-625 E switches the ceiling lights off and on by default.** Spec 12.3. Looking at a ceiling needs no preset.

- Done when: a UE automation test on a package with no lighting preset.

**T-626 Doors open and close with E, and a closed door blocks the way.** Spec 12.3.

- Build: swing, sliding, barn and garage doors move as their kind does; collision follows the leaf.
- Done when: UE automation tests for each kind, open and closed; screenshots.

**T-627 Door materials.** A door's material can be set. Defaults are textures made by our own code: wood veneer for the barn door, painted wood for the hinged door, and a metal.

- Done when: core, export, app and UE tests; the textures are deterministic.

**T-628 Garage door tracks** run up the jambs and along the ceiling. Tracks and open panels never clip into the ceiling (owner, 2026-12-25). The task also covers the hinges, horizontal struts and the torsion spring bar above the opening, after the owner's reference photo, but no windows in the door (owner, 2026-12-25).

- Done when: geometry tests and screenshots.

**T-629 Blinds and curtains for windows.** Mockup first.

- Done when: core, export, app and UE tests; screenshots.

**T-630 Model materials keep emission and transparency.** Emissive maps glow and light the room; alpha cuts out or blends.

- Done when: converter, app and UE tests with one model of each.

**T-631 A source needs no per-domain approval.** Remove the approve and disapprove controls of a source's domains; adding or turning on a source is the user's approval of its hosts. This changes T-504 and DEC-180. A redirect to a host that is not the source's is still refused, and nothing on a page or from the assistant can add a source.

- Done when: tests for both of the last sentence's rules, and that a source works once added.

### Fixes from the Phase 4 review

Drafted at the owner's request (2026-12-23) from docs/REVIEW-4.md, which gives file and line for each finding. None is started. The numbers go on from T-631 because only ten are free from T-490 (section 12). Findings that need no new task are in the table at the end.

Order: T-633, T-634 and T-632 first, and no installer goes to anyone before them. Then T-635 to T-640. T-636 waits for T-605, and T-641 for T-605 and T-614 as well. T-642 to T-647 can run at any point, except that T-644 waits for T-614 and T-666. T-648 comes last.

**T-632 Uninstall removes only what the product wrote.** Spec 3.1; REVIEW-4 H-1, H-7; T-407. Depends on T-634, which decides where the viewer writes.

- Build: the uninstaller removes the files it installed and the run-time files the app and viewer are known to write, named one by one; `[UninstallDelete]` no longer names `{app}`. Find those files by running both programs, not from memory. Screenshots and any file the product did not write stay, with their folder. Installing into a folder that already holds other files is refused or put in a subfolder. The recent list in `%APPDATA%\ArchViz` goes with the last installed version, not while another version is still there. `snapshot` in `xtask/src/package.rs` also looks at the app data folders, and `--verify` starts the app and the viewer before it uninstalls.
- Also (T-649, DEC-271): the app writes the user's approvals to `%LOCALAPPDATA%\ArchViz\approvals\<hash>.json` (with `.bad` and `.json.tmp` beside them). This goes with the last installed version, like the recent list.
- Done when: `--verify` passes with both programs having run; a file put in the install folder by hand and a screenshot both survive an uninstall; with two versions installed, removing one keeps the recent list and removing the other removes it; the test that asserts today's deletion of `{app}` is replaced.

**T-633 The installer holds only the product, built from one commit.** REVIEW-4 H-2, M-3; T-407.

- Build: `cargo xtask package` copies the viewer from a list of what belongs in it, without `Saved`, crash dumps, logs, screenshots or `.pdb` files; an unexpected file stops the build and is named. `ue-build` records the commit it was built from, and whether the tree was clean, beside the viewer; `package` refuses a viewer from another commit or an unclean tree. First unpack `ArchViz-Setup-0.4.0.exe` and record in DECISIONS.md whether it holds the owner's logs. If it does and it was given to anyone, tell the owner.
- Done when: tests with a stand-in viewer folder show that `Saved` and a `.pdb` are left out, that an unknown file stops the build, and that a viewer from another commit is refused; the unpacked new installer has no file containing the Windows user name of the machine that built it.

**T-634 Development or Shipping build for the client.** REVIEW-4 M-11. Starts with a DECISIONS.md entry for the owner's approval.

- Build: package both and compare: that the viewer still takes its command line, that `-ArchVizReport` and the packaged test still work, where `Saved` and the screenshots go, the frame time and the size. Recommendation to confirm: the client gets Shipping, and the tests keep Development. Screenshots go to a folder the user can find, outside the install folder, in either case.
- Done when: the comparison and the choice are in DECISIONS.md; the installer carries the chosen build; the packaged L-room test passes on it, or on Development with the reason recorded; a screenshot taken in the installed viewer is outside the install folder and the viewer says where.

**T-635 License texts in the installer.** D-19; REVIEW-4 M-10. Depends on T-633.

- Build: the installer places the GPLv3 text, the MIT text of the plugin, where to get the source of that exact version, and the notices of the Rust crates and of Unreal, with those of Blender and FreeCAD already there. The crates' notices are made from `Cargo.lock` by a tool, listed in docs/DEPENDENCIES.md, not by hand. The app shows where they are.
- Done when: a test fails when a crate in the release binaries has no notice; the files are in the unpacked installer; two runs on one commit give the same bytes.

**T-636 The installed viewer opens a scene without a command line.** Spec 1.1, 1.2; REVIEW-4 H-3; Q-128 3, Q-320, DEC-124. Depends on T-605. Mockup first, for the owner's review.

- Today: the Start Menu entry passes no folder, so the viewer opens on nothing. T-605 adds a message and T-614 a launch from the app. This task is for a client who has the viewer and a package but not the project.
- Build: a start without `-ArchVizPackage` offers "Open a scene folder" and the last packages opened, on T-605's screen. A folder that is not a package shows the loader's reason and can be chosen again. Changes DEC-124's "says how to give one", so it needs a DECISIONS.md entry. A run with `-ArchVizReport` or `-ArchVizSpike` never waits for a choice.
- Done when: automation tests cover choosing a package, a folder that is not one, a last package that is gone, and an unattended run; the installed Start Menu entry reaches a loaded scene with the mouse alone; section 12 of docs/USER-GUIDE.md no longer needs a command line.

**T-637 Importing selections never undoes a newer choice.** Spec 12.3; REVIEW-4 H-5, M-5; Q-123. Starts with a DECISIONS.md entry, since it adds to the file format.

- Build: each entry of `selections.json` also holds the option the document had when the choice was made, and keeps it when the package is exported again (T-613) or updated (T-666). On import: a slot the viewer did not change is skipped; one the document has not changed since is applied; one changed in both places is reported as a conflict and applied only when the user says so. A slot or option that no longer exists is reported by its label and skipped, and the rest is imported. A file without the new field still imports, but every slot that differs is a conflict. One import stays one commit and one undo.
- Done when: CLI tests for each case above, including REVIEW-4's two probes (a newer choice kept, a removed slot not refusing the file); a UE automation test writes a file from a package the CLI exported, and a Rust test imports that same file.

**T-638 Bring viewer choices back in the app.** Spec 12.3; REVIEW-4 H-4. Depends on T-637.

- Build: an "Import choices from UE5" action beside the scene package export. It looks in the project's own scene package (T-666) first and lets the user pick a file. The choices appear as a proposal in the review bar, by label, with each conflict of T-637 as a choice between the document's option and the viewer's. The assistant gets no tool for it.
- Done when: app tests import from the project's own package, from a picked file and with a conflict decided each way, and undo it in one step; a file of another project shows the reason; docs/USER-GUIDE.md no longer tells the client to ask the designer.

**T-639 Commands for saved viewpoints and the walk start.** Spec 6, 8.2, 12.6; REVIEW-4 H-6. T-619 depends on it: this task is core and export, T-619 the app.

- Build: commands that create, change and delete a camera bookmark (name, position, heading, eye height) and that set and clear the default walk start. An eye height not stated is the default and Proposed, as 12.6 says. Every length is a `Length`. The assistant is not offered them unless T-583's audit is extended to say so (DEC-190).
- Done when: core tests for each command, its undo and its refusals; the bookmark and walk start are in scene.json; `ArchViz.Bookmarks` also runs on a package the CLI exported from a document built with these commands; existing golden files are unchanged.

**T-640 One command runs the Unreal checks.** REVIEW-4 M-2, REVIEW-5 M-6.

- Build: `cargo xtask check-ue` runs the editor automation suite and the packaged test, independent parts at the same time where the engine allows it, and writes the commit and the result to a tracked file. A test that skips itself is counted as skipped, not passed. `cargo xtask package` refuses when the record is missing, failed or from another commit of `ue/` or the Scene Package writer. `cargo xtask check` says when the record is out of date, without failing. CI stays without Unreal, since the hosted machines do not have it.
- Done when: tests with stand-in results cover pass, fail, skipped and out of date; one real run is recorded; the six `...Probe` tests show as skipped.

**T-641 Acceptance on the client's machine, G-11.** Spec 1.1; REVIEW-4 H-8. The owner runs it. Depends on T-632 to T-640, T-605 and T-614.

- Today: T-408 is marked completed on the owner's instruction, with no G-11 result recorded. The v1 checklist in section 12 asks for one.
- Build: the agent writes a one-page test card in the form of docs/G-5.md: install, open the first use case, change a choice in the viewer, bring it back, save a viewpoint, uninstall. The owner runs it with the client and reports.
- Done when: the date, the installer version, each step's result and the client's words are in docs/PROGRESS.md, and each problem found is a task. Or the owner records in DECISIONS.md that v1 is accepted without it.

**T-642 The viewer checks the package's manifest.** Spec 11.3; REVIEW-4 M-4. Starts with a DECISIONS.md entry: 11.3 defines `manifest.sha256` but not who checks it.

- Build: the loader compares each file it reads with the manifest and refuses the package with the name of the first file that differs or is missing from the list. `selections.json` is not in the manifest and is not checked. A reload does the same and keeps the scene on screen when it fails. A missing manifest is T-666's unfinished update, not a damaged package, until its wait is over.
- Done when: automation tests for a changed mesh, a changed scene.json, a missing entry and a good package; the load time of the 500-element package before and after is in DECISIONS.md.

**T-643 IES profiles light the room.** Spec 6, 11.3, 12.4; REVIEW-4 M-7; Q-122 (a). Starts with a DECISIONS.md entry, since 11.3 names no place for the files.

- Build: importing an IES file stores it as an asset; the exporter copies it to `assets/<sha256>.ies`, lists it in the manifest and names it in scene.json; the viewer applies it at run time without the editor, with the light's lumens unchanged. First a spike: whether a packaged build can make an IES texture at run time. If it cannot, stop and write a QUESTIONS.md entry. A profile that cannot be read leaves the light as it is and stays on the list as not applied.
- Done when: converter, export and automation tests, with a malformed file among them; the light is no longer listed as not applied; before and after pictures of one fixture on a wall for the owner.

**T-644 The assistant's `push_to_ue`.** Spec 9.1 (T2); REVIEW-4 M-6. Depends on T-614 and T-666. Starts with a QUESTIONS.md entry: what is left for the tool now that the package is always up to date, what it does when no viewer is open, and whether it may start one.

- Build: the tool brings the project's own scene package up to date (T-665) and has an open viewer reload it. It takes no path. It says what it did, or why it could not.
- Done when: tool tests at each tier, with automatic export off, with an open viewer (a stand-in) and with none; the result is within the 9.8 bound; `docs/MCP.md` and `crates/cli/src/tools/specs.rs` no longer say it is not available.

**T-645 Close the open Unreal records.** Spec 12.5, 12.6, 17, D-19, S-2; REVIEW-4 M-8, M-9. No code.

- Build: three DECISIONS.md entries for the owner. (1) Load and reload time for S-2: three runs of `cargo xtask ue-spike` with nothing else running, and a limit to accept. (2) The MIT plugin against the current Epic EULA: the clauses that matter, by number and link, and what is unclear. This is not legal advice; the owner decides whether to ask a lawyer. (3) Whether Movie Render Queue works in a packaged 5.8 build, from the engine's documentation and source.
- Done when: the three entries have their sources and the owner's answer.

**T-646 Adversarial review of T-320 to T-339.** REVIEW-4 M-12. A review: it fixes nothing, and runs in a session that wrote none of that code.

- Build: the /review-phase steps for those tasks only, written to docs/REVIEW-3B.md. Auto-commit (T-322) comes first: try to get a change committed without the confirmation spec 8 asks for.
- Done when: the report has every Done when line and MUST of those tasks with its proof, and each finding has a severity, a file and a line.

**T-647 A test for each MUST that only reading proves.** Spec 12.1, 12.2, D-19; REVIEW-4, the Done-when table.

- Build: tests in `cargo xtask check`, without Unreal: the plugin's modules and includes name nothing of `crates` (D-19); no runtime module depends on Python or an editor module (12.2). An automation test: the triangles on screen are the package's, by count and corner positions, for the L-room (12.1).
- Done when: each test fails on a deliberate violation, shown once in the session, and passes on the code as it is.

**T-648 Close Phase 4.** REVIEW-4 M-13. Depends on T-632 to T-647, except where the owner has recorded why one is not needed.

- Build: check each finding of docs/REVIEW-4.md against what was done. The owner approves the `phase-4` tag; its message says that it is late and that `v0.4.0` already held Phase 5 work.
- Done when: every finding has a closing task or a DECISIONS.md entry, and the tag is on origin.

| REVIEW-4 finding | Task |
| --- | --- |
| H-1, H-7 | T-632 |
| H-2, M-3 | T-633 |
| H-3 | T-636, with T-605 and T-614 |
| H-4 | T-638 |
| H-5, M-5 | T-637 |
| H-6 | T-639, with T-619 |
| H-8 | T-641 |
| M-1 | T-605, as already planned |
| M-2 | T-640 |
| M-4 | T-642 |
| M-6 | T-644 |
| M-7 | T-643 |
| M-8, M-9 | T-645 |
| M-10 | T-635 |
| M-11 | T-634 |
| M-12 | T-646 |
| M-13 | T-648 |
| M-14 | None: T-520 already split the files |

### Fixes from the Phase 5 review

Drafted at the owner's request (2026-12-23) from docs/REVIEW-5.md, which gives file and line for each finding. None is started. The numbers go on from T-648. Findings that need no new task are in the table at the end.

Order: T-649 first, and before T-631, which would otherwise make a planted project folder easier to misuse. Then T-650 (before T-624), T-651 to T-654, and T-655 to T-657. T-656 comes before T-657. T-658 to T-661 and T-520i can run at any point, except that T-659 waits for T-606. T-662 is the owner's and can start now. T-663 comes last.

**T-649 A project folder cannot approve anything.** Spec 9.6, 10.4; REVIEW-5 H-1; DEC-47. Starts with a DECISIONS.md entry, since it changes where DEC-47 keeps approvals.

- Build: what only the user may grant leaves the project folder: the allowlist, approved domains, added sources and own folders, the assistant's tier, the cap and approved purchases. It is kept for this Windows user on this machine, for one project at one folder path. The project's id alone is not enough, because a copy sent by someone else has the same id. The library stays in `assets.json`. Approvals found there are never used: the app lists them once and the user grants them again or not. A project that was moved or copied asks again. The app and the MCP server read the same record, and no tool can write it. The uninstaller (T-632) is told of the new file.
- Done when: a test opens a project with REVIEW-5's planted `assets.json` and finds tier T2, no approved domain, no cap and no request sent; tests cover a copied folder with the same project id, a moved folder, an existing project whose approvals are granted again, and an unreadable record, which approves nothing; the library of an existing project is unchanged.

**T-650 A light grid has a limit.** Spec 8.5, 9.8; REVIEW-5 H-5. Before T-624. Starts with a DECISIONS.md entry for the number.

- Build: count the lights from the room's size and the spacing before any is made, and refuse a grid over the limit with the count, the limit and the smallest spacing that would fit. The same check runs when a grid is made, edited or made again because the room grew. Recommendation to confirm: 1,000 lights in one operator, after timing that size. A stored document over the limit still loads and says so. Look at the other operators for a count that a parameter can drive without limit, and record what was found.
- Done when: core tests at the limit, one over it, at 1/16 in, and for a room that grows past it; the refusal at 1/16 in on the shop's main room takes under 50 ms in a release build and its result is within the 9.8 bound; existing golden files are unchanged.

**T-651 A door or window that does not fit its style is reported, and exports go on.** Spec 7.7, 10.1; REVIEW-5 H-6. Starts with a DECISIONS.md entry, since a test fixes today's refusal on purpose.

- Build: recommendation to confirm: a new advisory violation, `opening_style`, says which opening does not fit its style and why. It is listed when the change is proposed and by `validate`, and does not block. The GLB and Scene Package draw that opening in a plain form (a flat leaf or a single pane in the opening's size) and list it in Proposed items with the reason, as a barn door without room for its rail already is. Core decides whether it fits, once, and the export asks core. Openings are named by their label or description, never by UUID alone.
- Done when: core and CLI tests for REVIEW-5's four openings, each listed before export and each exported; a property test over sizes and styles finds none that commits and then fails to export; a style that fits exports the same bytes as before; `a_window_too_small_for_its_style_stops_the_export` is replaced.

**T-652 The app stays usable while the assistant searches or downloads.** Spec 9.1, 9.6; REVIEW-5 H-4; DEC-180.

- Build: `search_assets`, `search_materials`, `fetch_asset` and `fetch_material` do their network work with the project unlocked, as `commit_proposal` waits today: check the gate and copy what is needed, release, fetch, lock again, check the gate and that the project is still open, then record. An approval taken back during the download means nothing is kept. Only one download runs at a time, and the rate limit still holds across the app and the assistant. The user can stop a download. Update DEC-180's sentence that the fetch holds the project.
- Done when: tests with a server that answers after 4 s show the project's version read in under 100 ms during each of the four tools; tests cover an edit made during a fetch, an approval withdrawn, the project closed, and a stop, with no file left in quarantine in the last three.

**T-653 Manufacturer searches use the shared path, and a page cannot stall it.** Spec 9.6; REVIEW-5 M-3, M-4; T-574. Depends on T-652.

- Build: `search_assets` goes through the cache and the rate limit that the other sources use. `has_measure` reads a line once, so its time grows with the line's length and not its square.
- Done when: ten equal searches send one request, and ten different ones on one host are a second apart (test clock); a 2 MB page of one line is read in under 1 s in a release build; the existing page tests give the same candidates and quotes.

**T-654 Search results stay within 8 KB.** Spec 9.8; REVIEW-5 H-7. Depends on T-653.

- Build: one helper fits a result to 8,192 bytes of the JSON as sent, cutting whole entries first and text only on a character boundary, and says how many were left out and how to see more. Both search tools use it. The dispatcher also measures every tool's result, so a new tool cannot pass the bound unnoticed; what it does then is part of the task's DECISIONS.md entry.
- Done when: tests for `search_assets` on a page of four-byte characters and `search_materials` with 60 folders; `crates/cli/tests/context_budget.rs` gives every tool multi-byte text and many entries, and a tool missing from it fails the test.

**T-655 IFC export in the app and the CLI.** Spec 11.2; REVIEW-5 H-2; DEC-49. After T-613, which changes how exports overwrite.

- Build: IFC beside DXF, GLB and the Scene Package in `export` and in the app's export dialog, with the same overwrite rule, hash and Proposed notice. The MCP `export` tool offers it too, if T-583's rule allows. The dialog and docs/USER-GUIDE.md say what the file leaves out (DEC-49).
- Done when: CLI and app tests export the same bytes, twice; a test with the commands in another order gives the same bytes; the L-room file from the CLI passes DEC-49's two FreeCAD checks, recorded in PROGRESS.md; docs/README-A.md is true as written.

**T-656 Make a model from a photo in the app.** Spec 9.1, 10.4, 10.6; REVIEW-5 H-3, M-7; DEC-48. Mockup first, for the owner's review.

- Build: "Generate from photo" in the asset browser: pick a PNG or JPEG, state one length and its axis, start. It runs in the background with progress and Cancel. The result is shown for review before anything is proposed, is marked Generated, and has the other two sizes as Proposed. Before the start the dialog shows 10.4's warning that use of a manufacturer's photo is the user's responsibility. If the generator is not installed it says what is missing and where the setup is described. The assistant gets no tool for it (9.1), and the hosted adapter stays a stub.
- Done when: app tests with a stand-in generator cover a result accepted, rejected and cancelled, a failure, a generator that is not installed, and that nothing starts before the warning has been shown; a test shows no tool offers generation; one real run on the owner's machine with a screenshot; the setup is in docs/USER-GUIDE.md.

**T-657 Make a material from a photo or text in the app.** Spec 9.1, 10.4, 10.6; REVIEW-5 H-3, M-7; DEC-52. Depends on T-656, whose dialog and background run it uses.

- Build: "Generate" in the material picker: a photo with one known dimension, or a description with a tile size. Seam warnings are shown with a repeated preview before the user accepts. The photo mode says that the result can look unlike the photo, as G-14 found. The same warning, marks and limits as T-656.
- Done when: app tests as T-656's for both inputs, and a seam warning accepted and refused; one real run of each input with screenshots.

**T-658 Library files survive a crash, and waiting downloads survive a restart.** Spec 10.3; REVIEW-5 M-8, M-9.

- Build: library files are written under a temporary name, flushed and then renamed, by one function that models, textures and downloads share. A file already there is hashed, and replaced if it is wrong. The list of waiting downloads is kept with the project, and shown again after a restart. It is untrusted: a listed file is hashed again on accept and refused if it differs, and its details are shown for review, not taken as approved. A file in quarantine that no entry names is listed so the user can delete it, and is never deleted silently.
- Done when: tests for a short library file repaired by importing again, a download accepted after reopening the project, a quarantined file changed while waiting and refused, and a file nobody lists.

**T-659 The barn door zone covers the leaf and the rail.** REVIEW-5 M-10; DEC-62, DEC-66. Depends on T-606, which must not come back.

- Build: the zone's height runs to the top of the leaf for the leaf's area and to the top of the rail for the track's, from the same numbers the door's model uses.
- Done when: core tests for an item just above the head in the leaf's path and one at the rail, both reported, and one just above the rail, not reported; T-606's test still passes.

**T-660 The check says which proofs were skipped.** REVIEW-5 M-5. The converter, generator and photo tests.

- Build: `cargo xtask check` ends with a list of the tests that skipped themselves, each with what it needs, instead of counting them as passed without a word. A `--require-proofs` option fails on any of them, and `cargo xtask package` uses it or a record of such a run on the same commit, written as T-640 writes its own. The G-9, G-10, G-12 and G-14 files stay outside the repository.
- Done when: tests with stand-in results for a run with and without skips, and with the option; one full run with every tool and file present is recorded in PROGRESS.md, with S-4's figures.

**T-661 The export budget on mains and on battery.** REVIEW-5 M-14; DEC-56, DEC-131.

- Build: measure the two export tests three times each on mains power and on battery, with nothing else running, and at the commit DEC-56 was measured on. If it is slower on mains too, find the cause and fix it. If only the battery explains it, propose to the owner how the check treats a machine on battery; the limit is not raised to make it pass. In the same sitting, take the release timing of a large model in the 3D view that T-587 still lacks.
- Done when: the figures, the power state and the cause are in DECISIONS.md; `cargo xtask check` passes three times in a row on mains power; the owner has approved or changed the budgets of DEC-56 and DEC-230.

**T-520i Split the three files Phase 5 left over 500 lines.** CLAUDE.md, which lets only T-520 tasks split files; REVIEW-5 M-11, M-12, M-13. Optional: the limit is a guideline.

- Build: by T-520's rules, moving code only: `crates/cli/tests/sources.rs`, `crates/core/src/echo/tests/table_b.rs` and `crates/app/src/browser/items.rs`.
- Done when: each file and each new one is within 500 lines, the number of tests run is the same, and no golden file changes.

**T-662 The owner's open answers for Phase 5.** REVIEW-5 M-2 and the Done-when table. No code.

- Build: one page, docs/PHASE-5-OPEN.md. For each decision still Proposed: what was chosen, in one line, what changes if the owner says no, and a place for the answer. It also lists gates G-19 to G-22, the screenshots of T-571, T-572, T-573 and T-578, the frame time budget of T-582, and the review of T-508's documents. The agent then records each answer in DECISIONS.md or PROGRESS.md, in the owner's words.
- Done when: no Phase 5 decision is still Proposed; each gate has a recorded outcome; each "no" has a task. An item the owner puts off is recorded as put off, not as passed.

**T-663 Close Phase 5.** Section 12. Depends on T-648 (the `phase-4` tag comes first), T-640, T-649 to T-662 and T-520i, except where the owner has recorded why one is not needed.

- Build: check each finding of docs/REVIEW-5.md against what was done, and run its probes again. The owner approves the `phase-5` tag.
- Done when: every finding has a closing task or a DECISIONS.md entry, and the tag is on origin.

**T-667 A project folder cannot set the auto-commit level.** Spec 9.4, 10.4; Q-331; DEC-42, DEC-271. Approved by the owner 2026-12-23 ("Q-331: approved").

- Build: the auto-commit level leaves `settings.json` for the record of the user's approvals that T-649 built, by the same rules. A level found in the project folder is never used: it is listed with the folder's other approvals, and the user grants it again or not. A moved or copied project starts at off. No tool can write it. The folder keeps its other settings.
- Done when: tests show that a project folder carrying `all_but_blocked` gets the default level and commits nothing without Confirm, that an existing project's level can be granted again, that a copied folder does not inherit it, and that the settings the folder may keep are unchanged.

**T-671 A change freezes the app for one to two seconds.** Owner's report, 2026-12-24: changing a wall's material or dragging equipment waits before anything happens. Bisected to T-608 (`49f77c3`): the height of a ceiling-hung item works out every ceiling's outline and the roof over it, and the checks of one `validate` asked once for each item and again for each item at each styled door, so `validate` on the owner's shop went from about 3 ms to 36 ms in a release build. A change validates several times and opening a project once per log entry.

- Build: one `validate` works out each ceiling's and roof's outline at most once, with the same violations.
- Done when: a test with doors, hung items and a ceiling counts one outline per ceiling for one `validate`.

### The owner's reload tasks of 2026-12-24

Added at the owner's request ("yes, add those three tasks and do them next"). T-668 first, then T-669, then T-670.

**T-668 A reload leaves video memory full and the frame rate collapses.** Spec 12.3; the owner's report on their shop project (6 GB card; about 299 MB of package assets, about 1 GB of images as uncompressed first mip levels).

- Build: measure first: video memory and frame time of a fresh load and after repeated reloads. Then fix the cause found. A failed reload still keeps the scene on screen.
- Done when: a test or probe shows that video memory and frame time after several reloads stay within a stated margin of a fresh load.

**T-669 A reload reuses the textures and models whose files are unchanged.** Spec 11.3, 12.3. Depends on T-668.

- Build: a file whose line in manifest.sha256 is what it was at the last load is not read or built again; its texture or model is taken from the scene on screen.
- Done when: automation tests show that after a change to one file only that file is read and built again, that the reloaded scene equals a fresh load, and that a failed reload keeps the scene on screen.

**T-670 A reload shows its progress, the old scene still rendering.** Spec 12.3; DEC-124. Depends on T-669. Mockup `target/T-670-mockup/32-reload.svg` (and .png), approved by the owner.

- Build: the reload is done in steps, as the first load is (T-605), with the progress drawn as the mockup shows it over the old scene, which keeps rendering until the new one takes its place.
- Done when: automation tests cover the steps, a failed reload and a reload of a package still being written; screenshots at 1280x720 and 1920x1080.

### The owner's UE tasks of 2026-12-25

Added at the owner's request: "Add a task to enable MegaLights by default and run it first. Also, prioritize tasks that directly reflect on the finished product in UE and let me know when those are all done (e.g. default door materials, garage door rails, door interaction). After that, add a task to try different frame rate optimizations without sacrificing quality (record `stat gpu` and `stat fps` results in the test project shop scene and act to optimize where the gpu time goes)." T-672 first, then the tasks seen in the finished UE product, then T-673.

**T-672 MegaLights on by default.** Spec 12.2; DEC-466. Reverses DEC-78.

- Build: turn MegaLights on in the host's settings. Check what DEC-78 and gate G-8 reported (an access violation in the renderer, flicker, odd lighting) in the rendered probes and the packaged viewer, on a copy of the shop and the room of 24 fixtures. A crash that repeats stops the task.
- Done when: a test finds the setting on; frame times and screenshots with MegaLights off and on are recorded in DECISIONS.md, with every crash and visible difference.

**T-673 Frame rate optimizations without sacrificing quality.** Spec 12.3. Runs after the owner's UE tasks that are seen in the finished product.

- Goal, the owner's (2026-12-25): "For optimization: goal is 60fps 1080p on this machine."
- Build: record `stat gpu` and `stat fps` on the test project's shop scene (on a copy), then act on where the GPU time goes. No change that lowers the quality of the picture.
- Done when: before and after `stat gpu` and `stat fps` results and screenshots are recorded in DECISIONS.md.

| REVIEW-5 finding | Task |
| --- | --- |
| H-1 | T-649, before T-631; T-667 for the auto-commit level |
| H-2 | T-655 |
| H-3 | T-656, T-657 |
| H-4 | T-652 |
| H-5 | T-650 |
| H-6 | T-651 |
| H-7 | T-654 |
| M-1 | None: docs/REVIEW-4.md now exists, and T-648 makes the tag |
| M-2 | T-662; DEC-56 and DEC-230 in T-661 |
| M-3, M-4 | T-653 |
| M-5 | T-660 |
| M-6 | T-640, as already planned |
| M-7 | T-656, T-657 |
| M-8, M-9 | T-658 |
| M-10 | T-659 |
| M-11, M-12, M-13 | T-520i |
| M-14 | T-661 |

### The owner's report of 2026-12-25: the 3D view

**T-674 The app's 3D view opens on a project with many models.** Spec 13.1; DEC-476 to DEC-478. Owner's report, critical: "I am unable to open 3D view in the app, likely due to the number of models there."

- Cause: reading 24 model files (5.7 million triangles) and making 869 MB of vertices on the thread that draws the window. On a copy of the shop it did not answer for 124 s in a debug build and 16.5 s in a release one.
- Build: model files are read on other threads, the view drawn at once with boxes until they arrive; the work of a frame after that is spread over the cores; a vertex takes half the bytes; dev builds are optimized as test builds are.
- Done when: a test finds the view drawn before the models are read and the models after; the times to open the shop copy before and after are recorded.

### Candidates, not tasks yet

Open points already on record that fit this phase. Each becomes a task, with its own Build and Done when, only when the owner picks it.

| Theme | Point | Where |
| --- | --- | --- |
| Critical issues | None beyond the tasks above. The high findings of the Phase 5 review are T-649 to T-657. | section 12 |
| Photorealism | Door, floor and ceiling surfaces draw as a checker in the G-22 pictures. | docs/mockups/20 |
| Photorealism | The wall around a window gets one bounce of light and stays dim. | Q-163 |
| Photorealism | Night outside is black, and a room seen from outside by day is dim. | Q-190 |
| Photorealism | The world outside the windows: ground, sky with clouds, context, or a photograph of the site (the owner asked for research, 2026-12-23). | chat |
| Consistency, usability | T-584 to T-593 cover the owner's feedback of 2026-12-22. They stay in Phase 5b. | section 10 |

**T-675 Equipment outlines in the 2D view.** A possible addition the owner raised: show each item's outline on the plan. Mockup first. (owner, 2026-12-25)

**T-676 Names on hover, and a reach for every interaction.** In the viewer, looking at a model shows its name, only from close by. Doors and every other interactable use the same distance limit. (owner, 2026-12-25)

**T-677 Faster asset import.** Import is faster and does not block the app, for example through a queue. (owner, 2026-12-25)

**T-678 Faster reading of an asset's measurements.** Measure where the time goes first. The owner expects a bounding box computed in one pass over the vertices to be enough. (owner, 2026-12-25)

**T-679 Placing on top of equipment.** An item placed directly on an equipment item, with its footprint fully inside that item's, takes that item's height as its elevation. (owner, 2026-12-25)

**T-680 The app's 3D view rebuilds only what changed.** Today each committed change rebuilds the whole scene (Q-536). Lower priority. (owner, 2026-12-25)

**T-681 Door shapes and hardware after the owner's photos.** Barn: side stiles, a middle rail and two braces, a black pull handle, round roller wheels. Hinged: deeper moulded panels, a round satin-nickel knob, profiled casing. Garage: ribbed panels. Runs after T-628. (owner, 2026-12-25)

**T-682 Undo of a constraint change restores it exactly.** `inverse::tests::random::a_command_then_its_inverse_is_byte_identical` failed once: undo left a constraint `reference` where it had been `driving`. Also fix the cause of the flaky app test `browser::tests::select_on_a_user_selects_it_and_closes_the_window`, without skipping or retrying it, and of `chat_ui::tests::wait::the_transcript_holds_no_key`. (owner, 2026-12-25)

### Ideas (not tasks)

- DLSS in the viewer as an upscaling option on NVIDIA cards, compared with the built-in upscaler at the same resolution. Needs NVIDIA's plugin, which the owner downloads, and a check that its license can ship with GPLv3 (owner, 2026-12-25).

## 12. Phase reviews and release

After the last task of each phase, a fresh /review-phase session audits the work before the next phase starts. A review never runs in a session that wrote the code under review.

1. Run /review-phase N in a new Claude Code session. It writes docs/REVIEW-N.md and changes no code.
2. You triage each finding: accept it as a new task (use IDs T-N90 and up, with the same Build and Done when format), or record in docs/DECISIONS.md why it is not needed.
3. Run the new tasks through the normal /task loop.
4. Tag the repository phase-N when the review findings are closed.

**Failure protocol.** If a task fails its Done when twice in separate sessions, stop. Write a root-cause note to docs/QUESTIONS.md and split the task into smaller tasks with new IDs; do not loosen the Done when.

**Release checklist for v1**

- [ ] Every task is in docs/PROGRESS.md and every gate G-1 to G-17 has a recorded outcome.
- [ ] `cargo xtask check` is green on a fresh clone.
- [ ] `cargo deny check` is clean and docs/DEPENDENCIES.md is complete.
- [ ] Spikes S-1 to S-8 have results in docs/DECISIONS.md.
- [ ] Every item in spec section 17 is verified and recorded in docs/DECISIONS.md.
- [ ] Two exports of the shop fixture on two different machines are byte-identical.
- [ ] The installer is tested on the client machine and the client's acceptance is recorded.
- [ ] The source is published under GPLv3 with the MIT license file inside ue/ArchVizBridge.
- [ ] Every critical and high finding from the phase reviews is closed.
