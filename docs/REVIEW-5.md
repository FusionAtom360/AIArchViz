# REVIEW-5: Phase 5 and 5b (Assets, exports, openings, fixtures, browser)

- Date: 2026-12-23
- Reviewed: `phase-3..b3b2033`, limited to T-501 to T-521 and T-550 to T-593, against spec 3.1, 4.1, 6, 6.3, 6.4, 7.1, 7.7, 8 to 8.8, 9.1, 9.6, 9.8, 10 to 10.6, 11.1 to 11.3, 12.1 to 12.4, D-10, D-15, D-18, S-4, S-6, S-8.
- The base is `phase-3` because there is no `phase-4` tag (M-1).
- Nothing was fixed. This file is the only change to the repository.
- Line numbers are as of `b3b2033`.

## Summary

| Severity | Count |
| --- | --- |
| Critical | 0 |
| High | 7 |
| Medium | 14 |

No determinism break was found, and crates/core is clean of floats, panics, clocks and hash maps. The main gaps are two features no user can reach, an approval record that a project folder can bring with it, inputs that commit and then block or overwhelm the program, and tool results over the 9.8 bound.

"Probe" below means a throwaway program or script outside the repository. CLI probes used a debug `archviz` built the same day, before T-508's last commit; library probes linked the libraries the check built from `b3b2033`. "By reading" means no probe was run.

## High

### H-1 A project folder can bring its own approvals

- `crates/cli/src/acquire/library.rs:75` (`load`), `crates/cli/src/gate.rs:306` (`from_stored`).
- `assets.json` in the project folder holds the allowlist, the approved domains, the spending cap and the assistant's tier. Opening a project trusts all of it.
- 9.6 and the T-504 and T-574 Done-when lines require a user action before a domain is used or a source is turned on. A folder received from someone else needs none.
- Probe: `search_assets` on `evil.example` was refused at tier T2. After writing an `assets.json` with that domain approved, `agent_tier` 4 and a cap of 100,000,000 cents, reopening the project gave tier T4 and that cap, and the same call sent one request carrying the query text.
- Together with an instruction hidden in the same project's strings, this is a way to send project text out. A purchase still cannot complete. DEC-47 keeps approvals in this file but does not discuss a folder from someone else.

### H-2 IFC export cannot be reached

- `crates/export/src/lib.rs:14` exports `write_ifc`. Its only callers are tests and `crates/timing/src/perf.rs:18`. `ExportFormat` (`crates/cli/src/export.rs:25`) has DXF, GLB and Scene Package only, and the app has no IFC entry.
- Spec 11.2 is a phase deliverable. `docs/README-A.md:5` says the document exports to IFC. The T-507 line in PROGRESS says it was not wired in.

### H-3 The mesh and material generators cannot be reached

- `crates/converters/src/generator.rs:158` (`generate_model`) and `crates/converters/src/material_gen.rs:207` (`generate_material`) are called only from the converters' own tests.
- Spec 9.1 says generation is "started from the app". T-505 and T-515 pass only through tests.

### H-4 An assistant search or download freezes the app

- `crates/agent/src/host_tools.rs:29` locks the project for every tool except `commit_proposal`. `search_assets` (`crates/cli/src/acquire/calls.rs:65`) and `fetch_from` (`crates/cli/src/acquire/register.rs:102`) use the network under that lock.
- The UI thread takes the same lock each frame through `Session::version` (`crates/app/src/session.rs:167`; for example `crates/app/src/agent_overlay.rs:123`).
- Probe: with a server that answered after 4 s, reading the version from another thread waited 3.7 s. The timeout is 60 s a request (`crates/cli/src/acquire.rs:62`), and one model may be up to 32 files. The window itself was not driven; the freeze follows from the lock.
- DEC-180 (Proposed) says the fetch holds the project. It does not say the window stops.

### H-5 A light grid has no limit on the number of lights

- `crates/core/src/operator/check.rs:14` accepts any spacing above zero; `crates/core/src/operator/plan.rs:288` allocates a position for each step.
- Probe, `ceiling_light_grid` on the shop's main room with a debug build:

| Spacing | Time | Output |
| --- | --- | --- |
| 12 in | 2.3 s | 0.9 MB, committed |
| 6 in | 9.1 s | 4.8 MB, refused |
| 4 in | 17.1 s | 11.2 MB, refused |
| 3 in | 13.2 s | 28.9 MB, refused |

- The three refusals came after all the work was done. At 1/16 in, the smallest grid value, the same room gives about 16 million positions, so the process would be expected to hang or run out of memory. That size was not run.

### H-6 An opening that commits cleanly can stop every GLB and Scene Package export

- `crates/export/src/gltf/openings.rs:104` turns any model error except `NoRoomForRail` into a failed export.
- Probe: each of these committed, and GLB and Scene Package then wrote nothing. DXF still worked.

| Opening | `validate` | Reason given at export |
| --- | --- | --- |
| Hinged door 12 x 80 in | nothing | the door is too small for six panels |
| Hinged door 32 x 30 in | nothing | the door is too small for six panels |
| Slider window 4 x 4 in | nothing | the window is too narrow for its frame and two sashes |
| Barn door, rail height 1/16 in | `barn_slide` only | the rail is below the top of the leaf |

- The message names the opening by UUID, which the user never sees in the app.
- A test makes the refusal deliberate (`a_window_too_small_for_its_style_stops_the_export`), but 10.1 says every occurrence and slot always resolves, and nothing warns at commit.

### H-7 Two tools return more than 8 KB

- 9.8 bounds every tool result at 8 KB.
- `search_assets` (`crates/cli/src/acquire/calls.rs:65`): limits count characters, not bytes. Probe: a page of four-byte characters gave 12,115 bytes.
- `search_materials` (`crates/cli/src/acquire/materials.rs:172`): five results a source, with no limit on own folders. Probe: 60 folders gave 18,597 bytes.
- `crates/cli/tests/context_budget.rs` covers both tools, but only with one-byte characters and few sources.

## Medium

### M-1 Phase 4 was never reviewed or tagged

- `docs/PLAN.md:16` requires a review and a `phase-N` tag after each phase. There is no `docs/REVIEW-4.md` and no `phase-4` tag. T-401 to T-408 have had no adversarial review, and they were not reviewed here. Update: `docs/REVIEW-4.md` was added in `4c6cf28`, after the commit reviewed here. The tag is still missing.

### M-2 Phase 5b rests on many decisions the owner has not approved

- CLAUDE.md requires approval of a deviation. These entries in `docs/DECISIONS.md` are Proposed in whole or part: DEC-56, 64, 67, 68, 71 to 78, 80 to 82, 85, 90 to 92, 95, 100, 101, 103, 123, 130, 150, 170, 180, 190, 210, 220, 230.
- DEC-56 and DEC-230 are the budgets T-508's Done-when line depends on.

### M-3 A web page can hold the project for about a minute

- `crates/cli/src/acquire/page.rs:140` (`has_measure`) lower-cases the rest of the line at every number, so its time grows with the square of the line's length.
- Probe, optimized: 100 KB took 0.16 s, 200 KB 0.79 s, 400 KB 2.5 s. A page may be 2 MB, which extrapolates to about 65 s, under the lock of H-4.

### M-4 Manufacturer searches skip the cache and the rate limit

- `crates/cli/src/acquire/calls.rs:65` calls `fetch_confined` directly. T-574 asks for one path and a rate limit for each domain.
- Probe: ten equal searches sent ten requests in 0.43 s.

### M-5 Proof tests pass when their tool or file is missing

- These print SKIPPED and return, so the check counts them as passed: `crates/converters/src/convert/tests.rs:176` (S-4, T-503), `crates/converters/src/generator/tests.rs:319` (T-505), `crates/converters/tests/material_gen.rs:342` (T-515), `crates/converters/tests/texture/folder.rs:160` (T-511), `crates/converters/tests/model.rs:21` (T-516) and `crates/cli/tests/models.rs` (T-517b).
- `.github/workflows/ci.yml` does not mention Blender or FreeCAD, so CI likely proves none of them.

### M-6 No automated check runs the Unreal tests

- The automation tests under `ue/` and the lit probes in `xtask/src/ue_build/` are ignored or need Unreal. Neither `cargo xtask check` nor CI runs them. A plugin regression is found only when someone runs them by hand.

### M-7 The copyright warning of 10.4 does not exist

- 10.4 says the System "warns that use is the user's responsibility" when generating from manufacturer photos. No source file contains such a warning. It matters once H-3 is fixed.

### M-8 An interrupted model import leaves a bad library file for good

- `crates/cli/src/models.rs:166` writes in place and skips a file that exists. A crash during the write leaves a short file under the right hash name; importing again keeps it, and exports then report a hash mismatch. By reading.

### M-9 Downloads in quarantine are lost on restart

- `crates/cli/src/acquire/library.rs` keeps the waiting list in memory only, so after a restart the files stay on disk with nothing in the app to accept or delete them.
- `finish_accept` moves the quarantined file into the library without hashing it again, so a file changed while waiting is stored under the old hash. By reading.

### M-10 The barn door zone is lower than the door

- `crates/core/src/door_zone.rs:200` ends the zone at the head. The leaf is 1 in taller than the opening and the rail is above that, so an item there is not reported. The zone is advisory (DEC-62). By reading.

### M-11 `crates/cli/tests/sources.rs` is 690 lines

- Created in this phase, over the 500-line guideline.

### M-12 `crates/core/src/echo/tests/table_b.rs` is 543 lines

- Created in this phase, over the 500-line guideline.

### M-13 `crates/app/src/browser/items.rs` is 504 lines

- Created in this phase, over the 500-line guideline. No file that was already over the limit grew.

### M-14 The export budget failed on this machine today

- `crates/timing/src/perf.rs:73` and `:102` fail when the slowest of ten runs passes 1.1 s.
- Four runs of each. The mixed project's slowest export was 0.98 to 1.14 s, and one run failed. With styled openings it was 1.12 to 1.19 s, and all four failed. Medians were mostly about 1.0 s, against 0.39 to 0.48 s in DEC-56.
- The laptop was running on battery with the CPU otherwise about 10% busy, so reduced power is the likely cause. It was not repeated on mains power, so a real slowdown is not ruled out.
- Either way, T-508's "budgets are met" does not hold in every condition, and the check can fail with no code change.

## Done-when lines and MUSTs without a test

Matched by test name, and by reading the test where the name left doubt. Lines not listed have a matching test.

| Item | What is missing |
| --- | --- |
| T-503, S-4: the real STEP file within 0.5% | Runs only with `ARCHVIZ_G9_STEP` set (M-5) |
| T-505: mesh within 0.5% | Holds for the one declared axis only, as PROGRESS records; the real photo test needs local files (M-5) |
| T-507, 11.2: opens in a free viewer | Manual; recorded in DEC-49 |
| T-511: the G-12 material | Needs a local file (M-5) |
| T-513, 517, 518, 557, 561, 562, 565, 580, 581, 584 in Unreal | Tests exist, no automated run (M-6) |
| T-519: clean-machine install | Manual; the owner reported a pass on 2026-12-19 |
| T-553, 11.1 MUST: opens in AutoCAD 2018 | Manual; DEC-70 records the pass |
| T-557, 561, 562, 565: gates G-19 to G-22 | No pass recorded. G-19, G-20 and G-22 produced feedback; T-581 and T-582 ask for G-19 and G-20 again |
| T-571, 572, 573, 578: owner's review of a screenshot | PROGRESS says pending |
| T-574: approval and unavailable sources | Tested; H-1 and M-4 are the untested cases |
| T-582: a frame time budget the owner approves | No number approved (DEC-103) |
| T-587: a large model stays within the view budget | Tested, but PROGRESS says no release timing was taken after the triangle limit was removed (DEC-131) |
| T-508: the recorded budgets are met | Tested, but the export test failed today (M-14) |
| T-508: the owner has reviewed the documents | No record |
| 9.1: generation starts from the app | No test and no code (H-3) |
| 9.8: results of 8 KB or less | Test misses two cases (H-7) |
| 10.1: every occurrence resolves | The test asserts the opposite for openings (H-6) |
| 10.4: the copyright warning | No test and no code (M-7) |

## Determinism

No difference was found that the input does not explain.

- The shop and L-room fixtures, exported twice each as DXF, GLB and Scene Package: identical bytes.
- The shop with styled doors and windows, three finish operators, a light grid, wall-face material slots, an imported texture set and an imported model, exported twice: identical bytes.
- The same project without the imports, built with materials, nodes, constraints, openings, spaces, element types, styles, operators and slots each shuffled within their group, under two seeds: all three formats identical to the original order.
- Rebuilding with the imports gave different GLB and Scene Package bytes, because `import-material` and `import-model` give new entities random ids. Repeat exports of one project do not change.
- IFC cannot be exported by a user (H-2), so it was not run separately. Its repeat test (`crates/export/src/ifc/tests.rs:292`) is in the check. Reordering was not tried for IFC.

## Searches

- crates/core, outside tests: no f32 or f64, no unsafe, no clock, file, environment or random access, no HashMap or HashSet, no unwrap, expect or panic.
- Unchecked integer arithmetic in `opening_model/` and `edit/graph.rs:251` works on values already held within the coordinate limit. No overflow was found.
- No HashMap or HashSet in the production code of export, cli, agent, mcp, app or converters.
- Two `unreachable!()` in converters (`generator.rs:123`, `material_runner.rs:62`) guard constant values.
- Unbounded output: H-5 and H-7.

## `cargo xtask check`

Not a clean pass. The float lint, fmt, deny, clippy and test steps passed: 2,382 tests passed and 23 were skipped by the runner. The run then reached this review's own 30-minute limit during the export timing test, so the remaining steps were run one at a time:

- Solver timing passed in the check: max 6.0 ms of 50. Load passed: max 24 ms of 100.
- Export timing failed in some runs (M-14).
- The release overflow test and the wasm32 build of core passed.

## Not checked

- The packaged Unreal build, the installer and the app window were not run.
- No real network source, paid model or generator was called.
- The moved code of T-520b to T-520h was not compared line by line.
- Phase 4 (M-1).
