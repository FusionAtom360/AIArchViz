# REVIEW-4: Phase 4 (Unreal)

- Date: 2026-12-23
- Reviewed: T-401 to T-408 and T-405b, as the code stands at `3f89a77`, against spec 3.1, 5.4, 9.1, 11.3, 12.1 to 12.6, 17, D-15, D-19, S-2, S-3. The diff read is `phase-3..HEAD`, limited to those tasks. Plugin features added by Phase 5 (glass, fixtures, sun, exposure, models) are in REVIEW-5's range.
- Nothing was fixed. This file is the only change to the repository.
- Another session was editing `crates/app/src/gpu.rs` during the review. That change was not reviewed.

## Summary

| Severity | Count |
| --- | --- |
| Critical | 0 |
| High | 8 |
| Medium | 14 |

The loader is sound: positions, dimensions, collision and reload hold up, and no determinism break was found. The problems are around it. The installed product cannot be used from end to end by the client, the installer can delete or disclose files, and the phase was closed without its acceptance gate.

"Probe" means a throwaway script outside the repository that drove a copy of the debug `archviz` binary built the same day. "By reading" means no probe was run.

## High

### H-1 Uninstall deletes everything in the folder the user installed to

- `xtask/src/package.rs:117` (`[UninstallDelete] filesandordirs {app}`) with `:98` (`DisableDirPage=auto`, so a first install lets the user pick the folder).
- A user who types an existing folder, such as `D:\Work`, loses all of it on uninstall, not only what the installer wrote.
- With the default folder it still deletes the user's pictures without a word: `P` saves to `Saved\Screenshots` inside the install folder (`ArchVizPawn.cpp:246`, `docs/USER-GUIDE.md:244`).
- The test at `package.rs:439` asserts this behavior. By reading; no destructive uninstall was run.

### H-2 The installer packs the developer's logs, crash dumps and screenshots

- `xtask/src/package.rs:111` copies `target/ue/Windows/*` with no exclusions. The two bundled tools do have an `Excludes` list.
- That folder now holds 34 MB in `ArchVizHost/Saved`: 3 crash folders with minidumps, 11 logs, profiling files and 3 screenshots. 21 of the files contain the owner's Windows user name. It also holds the 370 MB `ArchVizHost.pdb`.
- `target/package/archviz.iss`, which made `ArchViz-Setup-0.4.0.exe` on 2026-12-19, has the same line, and 14 of the files in `Saved` are older than that build. So the installer very likely contains them. It was not unpacked.
- Two packages of one commit also differ with whatever was run in between.

### H-3 The installed viewer opens on nothing

- `xtask/src/package.rs:115` makes a Start Menu shortcut with no arguments. `ArchVizHostGameMode.cpp:96` returns without a message when there is no `-ArchVizPackage=`.
- The client must type a command line (`docs/USER-GUIDE.md:227`). Spec 1.1 and 1.2 promise a visualization without operating UE.
- Q-128 3 (a) knowingly left a launch button out. It did not say the shortcut would be useless. T-605 will show a message saying how to pass a folder (DEC-124), so the client will be told but will still need the command line.

### H-4 Selections made in the installed viewer cannot come back

- 12.3 says selections are imported by C1 so the document stays authoritative. The only importer is `archviz import-selections` (`crates/cli/src/selections.rs`).
- The installer does not ship `archviz.exe` (`xtask/src/package.rs`, `[Files]`), the app has no import, and no agent tool offers it. The user guide says to ask the designer.
- T-406 passes only for someone with the source tree.

### H-5 Importing selections silently undoes newer choices

- `ArchVizViewer.cpp:135` writes every slot, changed or not. `crates/cli/src/selections.rs:100` (`plan`) applies every slot that differs from the document. The file carries no document version, so an old one cannot be recognized.
- Probe: export; change slot B in the document; change only slot A in the viewer's file; import. The import succeeded and slot B went back to its old option. The result lists it among `changed`, with nothing to mark it as a revert.
- One slot removed since the export refuses the whole file, with `no entity <uuid>` (probe).

### H-6 Camera bookmarks and the walk start cannot be created

- 12.6: the document stores named camera bookmarks and a default walk start. The viewer reads them and binds 1 to 9.
- No command creates either. Outside tests, nothing inserts into `camera_bookmarks` (`crates/core/src/document.rs:139`) or sets `default_walk_start`; core can only delete them. No task in the plan adds a command.
- The bookmark half of T-405 therefore works only on hand-made packages.

### H-7 Uninstall leaves residue, and the check cannot see it

- T-407 Done when: install and uninstall leave no residue.
- The app writes `%APPDATA%\ArchViz\recent.json` (`crates/app/src/recent.rs:81`), which holds the user's project paths. The uninstaller does not remove it.
- `package.rs:246` (`snapshot`) looks only at the install folder's parent, the Start Menu and the Uninstall keys, and `--verify` never starts the app or the viewer. Its "uninstall left no residue" is true only of a program that was never run.
- The owner's clean-machine pass (PROGRESS, T-519, 2026-12-19) has no details, so it does not show whether the app was run first.

### H-8 The phase was closed without its acceptance

- The Phase 4 exit needs gate G-11: install on the client machine and have the client reproduce the first use case.
- PROGRESS records T-408 as completed on the owner's instruction, and says itself that no G-11 notes, issues or results were reported. G-11 has no line of its own.
- The v1 checklist (`docs/PLAN.md`, section 12) requires a recorded outcome for each gate and a recorded client acceptance. H-3 and H-4 are what a client run would be expected to find.

## Medium

### M-1 A package that fails to load gives no message on screen

- `ArchVizHostGameMode.cpp:111` sends the reason to the log only. By reading, the player gets an empty world with no sky and no text. `R` does show the reason.
- No test covers a failed first load. T-605 plans a fix.

### M-2 No automated check runs the Unreal side

- The two tests that prove T-401, T-404, T-405 and T-405b are `#[ignore]` (`xtask/src/ue_build/tests.rs`). Neither `cargo xtask check` nor CI runs them. Same finding as REVIEW-5 M-6.

### M-3 `cargo xtask package` can ship an old viewer under a new version

- `xtask/src/package.rs:152` checks only that `ArchVizHost.exe` exists. The app is rebuilt and the viewer is not, so the two halves of one version can come from different commits.

### M-4 The viewer never checks `manifest.sha256`

- No plugin source reads it. A package with a missing file is refused, but one with a replaced or mixed-up mesh loads as if correct. 11.3 defines the file without saying who must check it.

### M-5 No test crosses the UE to CLI boundary

- The CLI tests write their own `selections.json`, and the UE tests compare text with ids such as `s1` that the CLI would refuse. T-406's "a selection made in UE" is proved in two halves only, as PROGRESS says.

### M-6 `push_to_ue` does not exist and no task builds it

- 9.1 lists it at T2. `crates/cli/src/tools/specs.rs:170` says "Not available yet." `docs/MCP.md:19` leaves it to Phase 4, which has no task for it.

### M-7 IES profiles are never applied, and no task will do it

- `ArchVizScenePackage.cpp:477` lists them as "not applied". Q-122 (a) deferred them to "a task you name (Phase 5)". None was named.

### M-8 S-2 has no accepted reload time

- S-2 asks for a reload "within a measured, accepted time", and 12.5 says targets and limits are set in S-2. DEC-40 records measurements, but no target, limit or acceptance of the time.
- Today, headless: load 648 ms, reload 841 ms. DEC-40 had 422 and 476 ms. A compile was running at the same time, so this does not show a slowdown.

### M-9 Two checks spec 17 requires are not recorded

- The MIT plugin against the Epic EULA (D-19), and whether Movie Render Queue works in a packaged build (12.6). A search of `docs/` finds no result for either.
- The first was to be settled before the dependent work, which has already been packaged for delivery.

### M-10 The installer carries no license for ArchViz itself

- `package.rs` ships GPLv3 binaries without the `LICENSE` text, an offer of source, or the notices of the Rust crates. Blender and FreeCAD do get notices.

### M-11 The client receives a Development build

- `xtask/src/ue_build.rs:51`. It carries the engine's console and debug output, and it is why user files land inside the install folder (H-1). No decision records the choice.

### M-12 T-320 to T-339 have had no adversarial review

- They landed after `phase-3` and before `v0.4.0`, so they are in this phase's diff but not among its tasks. REVIEW-3 came before them and REVIEW-5 excluded them.
- Only the searches below were applied to them here. They include auto-commit (T-322), which decides when a user's confirmation is skipped.

### M-13 There is no `phase-4` tag

- `docs/PLAN.md:16` asks for one after the review. `v0.4.0` (`6df946a`) already includes much of Phase 5, so it does not mark the phase.

### M-14 Source files created or grown past 500 lines

All were split later by T-520 and are under 500 lines today, so no action is needed. The 500-line rule was added on 2026-12-16, after these commits.

| File | Task | Lines before and after | Now |
| --- | --- | --- | --- |
| `ue/ArchVizBridge/Source/ArchVizBridge/Private/Tests/ArchVizInteractionTests.cpp` | T-405b | 499 to 566 | 196 |
| `xtask/src/ue_build.rs` | T-404 | 422 to 545 | 152 |
| `crates/cli/src/lib.rs` | T-406 | 658 to 678 | 463 |
| `xtask/src/main.rs` | T-407 | 492 to 505 | 473 |

## Done-when lines and MUSTs

"UE" means the test exists but runs only by hand (M-2).

| Item | Proof |
| --- | --- |
| T-401: L-room loads packaged, fiducials match (S-3) | UE: `ue_packaged_l_room_loads_with_fiducials_in_place`. Run today, passed |
| T-401: one command builds it | **No test** of the build itself; its arguments are tested |
| T-402: result table, G-8 | DEC-40; manual |
| T-403: owner approves | DEC-41; `only_the_chosen_ingest_path_is_built` |
| T-404: fiducials and a dimension within 1 mm | UE: `ArchViz.LRoom` |
| T-405: each slot type cycles, `selections.json` matches | UE: `ArchViz.CycleSlots` |
| T-405: reload finds a change on disk | UE: `ArchViz.Reload` |
| T-405b: five sky actors, and none with the switch | UE: `ArchViz.Sky` |
| T-405b: the room is lit | Manual; owner accepted |
| T-406: selection appears, next export reproduces it | `crates/cli/tests/selections.rs`; not with a file UE wrote (M-5) |
| T-407: no residue on a clean machine | **Not proved**; fails once the app has run (H-7) |
| T-408: owner signs off v1 | **No evidence of G-11** (H-8) |
| 12.1 MUST NOT re-derive geometry | **No test**. By reading, it holds: meshes come from the GLB buffers and collision from the footprints |
| 12.2 MUST be C++ or Blueprint at run time | **No test**. By reading, it holds: Python is only in `Scripts/` |
| 12.3 MUST share the owner's footprint | Tested in core and export (Phase 5) |
| 5.4 MUST pass the conformance fixture in UE | UE, as T-401 and T-404 |
| D-19 MUST NOT link against C1 | **No test**. By reading, it holds |
| S-2: 500 elements, collision, lights, swap, reload | `cargo xtask ue-spike`. Run today, passed; accepted time missing (M-8) |
| 12.4: HUD lists Generated and Proxy items | UE: `ArchViz.ProposedList` covers Proposed, Generated and IES |
| 12.6: bookmarks | UE: `ArchViz.Bookmarks`, on a hand-made package only (H-6) |

## Determinism

No difference found.

- Shop and L-room, exported twice each as DXF, GLB and Scene Package: identical (40 and 16 files).
- Each rebuilt three times with neighboring log lines of one kind shuffled (nodes, materials, element types, datums, openings, constraints): identical. Walls and occurrences were not reordered, because their labels follow creation order by design.
- Shop with eight variant slots, importing the same selections listed in four different orders: every import gave the same Scene Package, with the selections asked for.
- The installer is not deterministic (H-2). Spec does not require it to be.

## Searches

- `crates/core`, outside tests: no f32 or f64, unsafe, clock, file, environment or random access, HashMap or HashSet, unwrap, expect or panic.
- The Rust code of this phase (`selections.rs`, `export.rs`, `scene/`, and the `package`, `ue_build`, `spike` and `synth` files in xtask): no unwrap, expect or panic outside tests, and no hash map.
- Unchecked arithmetic: this phase added none to core. The T-320 to T-339 placement code adds in i128. Release builds keep `overflow-checks` on.
- Unsorted output: the plugin sorts slots and bookmarks, and look-at ties go to the lower id. The `-ArchVizReport` file lists items in map order; only tests read it, by name.
- Unbounded output: this phase added no agent tool. `import-selections` returns one row per changed slot, on the CLI only.

## Tests run

- `ue_automation_tests_pass_on_the_l_room` (editor build, then every `ArchViz` automation test): 46 reported Success, but the 6 named `...Probe` skip themselves in this run and return success, so 40 proved something. The skipped ones are Phase 5 lighting checks.
- `ue_packaged_l_room_loads_with_fiducials_in_place`, on the packaged build of 2026-12-23 04:40: passed.
- `xtask ue-spike`, headless, 500 elements: no error; 560 of 560 solid points, 40 of 40 openings, 48 of 48 lights, 26 of 26 swaps, 386 elements moved by the reload.
- The Rust tests for selections, the Scene Package and xtask: 204 passed.

## Not checked

- The installer was not built, installed or unpacked, and `--verify` was not run.
- The viewer window was not looked at, and no key was pressed in it.
- `cargo xtask check` was not run in full.
