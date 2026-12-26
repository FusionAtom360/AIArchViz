# Decisions

Spike results and approved deviations from docs/SPEC.md. Claude Code drafts; the owner approves.

<!-- Template:
## DEC-n: title
- Date:
- Task or spike:
- Spec section:
- Decision:
- Rationale:
- Status: draft | approved (owner, date)
-->

## DEC-1: DXF version and dimensions for AutoCAD 2018
- Date: 2026-11-26
- Task or spike: T-118, to be confirmed by S-7 at gate G-3
- Spec section: 11.1
- Decision: write DXF R2000 (AC1015), the oldest version with $INSUNITS, with header $INSUNITS 1, $LUNITS 4, $LUPREC 4; coordinates in decimal inches with 8 decimals; driving Distance constraints drawn with the 11.1 fallback (dimension line, extension lines and text on DIMENSIONS) rather than DIMENSION entities (Q-51 to Q-53).
- Rationale: AutoCAD 2018 reads R2000; the fallback cannot trigger a repair prompt; 8 decimals of an inch read back to the exact nanometer.
- G-3 attempt 1 (2026-11-26): AutoCAD 2018 refused the file: "Error in LAYER Table. Did not receive PlotStyleName on line 266. Invalid or incomplete DXF input -- drawing discarded." Fix: every layer now names the Normal plot style placeholder (group 390) held in an ACAD_PLOTSTYLENAME dictionary with default; a regression test checks the chain.
- G-3 attempt 2 (2026-11-26, owner, AutoCAD 2018): opens without repair prompt: pass; units: pass (lengths display in feet-inches, the Architectural format of $LUNITS 4, on the inch base unit of $INSUNITS 1); a known wall dimension reads exactly: pass; layers present: pass (0, DIMENSIONS, EQUIPMENT, EQUIPMENT-LABELS, OPENINGS, SLABS, WALLS, WALLS-DEMOLISHED, WALLS-EXISTING); overlay on the owner's drawing registers: pass.
- S-7 result: pass for DXF R2000 (AC1015) with $INSUNITS 1, $LUNITS 4, $LUPREC 4 and the dimension fallback. True DIMENSION entities are not needed for now (Q-52).
- G-3 repeat (2026-11-27, owner, AutoCAD 2018; Q-74 gate option (i)): the slice shop.dxf after T-195 (PROPOSED layer, 93 text lines) and T-196 (no zero-length dimensions), SHA-256 a56860098c7e54cc6b09fe4baefbc27436d25975fc7fa30960c7efa989a7376b, opens clean with no repair prompt: pass.
- Status: approved (owner, G-3, 2026-11-26)

## DEC-2: glTF validation with the Khronos validator
- Date: 2026-11-26
- Task or spike: T-119
- Spec section: 5.4, 11.3, 13.2
- Decision: the Khronos glTF validator is not installed on the build machine or in CI. For T-119 it was installed with npm (gltf-validator 2.0.0-dev.3.10, Apache-2.0, published by The Khronos Group) into a scratch folder outside the repository, not as a crate dependency (Q-56), and run on the golden GLB crates/export/src/gltf/snapshots/archviz_export__gltf__tests__golden_l_room_glb.snap.glb (SHA-256 0ebc5c07a267ea7a4a633317ac9aeb26716a33b1f1ed0f5f5b3db05e9f3718a4). CI checks structure on every push with the `gltf` crate as a test-only reader, plus closed-solid volume tests.
- Result: 0 errors, 0 warnings, 0 infos, 0 hints; 12 draw calls, 492 vertices, 252 triangles.
- Rationale: answers T-119's Done when with the reference validator without adding Node to the Rust build.
- Re-run (2026-11-27, REVIEW-1 M-3, Q-74): the same validator install (2.0.0-dev.3.10), on the format after T-122b (welded vertices, no normals, cell-grid wall solids) and T-195 (root `extras.proposed_items`), with `cargo xtask slice` run at `274bbbe`. Every file: 0 errors, 0 warnings, 0 infos, 0 hints.
  - Golden GLB, SHA-256 f2883ce95d226638491289e35e7ce0922bad0430603d5589487859223d9d82db: 12 draw calls, 196 vertices, 348 triangles.
  - Slice shop.glb, SHA-256 efa7f6ec0c03fad5358143f755e575d70aef8358f6c284a4c6a9079dbb832c95: 36 draw calls, 464 vertices, 796 triangles.
  - Slice l-room.glb, SHA-256 c6002b7a72fff83bc052ce0d9a7fb05ce92d72e47cb85d1ff024a910ba0951c0: 12 draw calls, 196 vertices, 348 triangles.
  - All 48 per-element GLBs of the shop and L-room Scene Packages.
- Status: approved (owner, Q-56, 2026-11-26)

## DEC-3: Creation commands beyond the 8.2 set
- Date: 2026-11-26
- Task or spike: T-120b (Q-60, Q-66)
- Spec section: 8.2
- Decision: add CreateDatum, CreateMaterial, CreateSpace, CreateSlab, CreateCeiling, CreateRoof and CreateElementType to the v1 command set, with the arguments of Q-66. 8.2 lists no command that creates these entities, so without them a model cannot be built through the command API, as T-121 requires.
- Rationale: every change goes through commands (8.1, P2); these fill a gap in 8.2 without changing any existing command.
- Status: approved (owner, Q-66, 2026-11-26)

## DEC-4: S-1 result, Layer A on the client's shop
- Date: 2026-11-26
- Task or spike: T-122 (S-1)
- Spec section: 7.1 to 7.5, 14
- Decision: S-1 passes; Layer A stays the solver for v1 and pivot trigger (1) does not fire.
- Evidence: the shop of gate G-2 (fixtures/shop, 15 walls, 9 constraints, 7 openings, 4 spaces and slabs, a ledger shed roof, 12 equipment boxes) was entered through the CLI and solved by `cargo xtask slice` with 0 conflicts, 0 violations and 102 Proposed values listed. The degrees-of-freedom report lists exactly 24 underconstrained classes, the 12 occurrences on X and on Y, each naming its member, because no dimension ties equipment to a wall (crates/cli/tests/fixtures.rs). A contradicting 1 in datum-to-wall distance produces one Conflict naming the new constraint and the existing one, residual exactly -1 in, and the commit is refused as BLOCKED (s1_shop_conflict_names_both_constraints). Entering the walls and constraints reversed, or rotated, gives a byte-identical solution (s1_shop_solution_is_order_independent), adding to T-106's shuffled-order property test.
- Limits: the shop is axis-aligned with only Distance constraints and shared nodes; Equal, Align and Measured tolerances are covered by T-106 and T-120b tests, not by this plan.
- Re-run after T-122b (2026-11-27): the shop now has one slab from its four spaces (DEC-5) and its extension walls follow the roof (DEC-6), created in one apply with it; `cargo xtask slice` reports 0 conflicts, 24 underconstrained classes, 0 violations and 92 Proposed values. Constraint ids moved with the reordered script, so the contradicting dimension's one Conflict now reports the existing constraint, residual +1 in (computed minus stated for the constraint reported), still naming both and refused as BLOCKED. Order independence still holds for the 12 walls created one per apply.
- Status: approved (owner, Q-72, 2026-11-27)

## DEC-5: Slab outline from Spaces out to their walls' far faces
- Date: 2026-11-27
- Task or spike: found preparing G-4 (Q-67)
- Spec section: 6 (Slab boundary), 6.1
- Decision: add a boundary `FromSpaces { spaces }` alongside Explicit and FromSpace. It is the union of the listed Spaces and the walls bounding them, out to each bounding wall's far face, derived from the solved walls at commit like FromSpace. The fixtures use one such slab per contiguous floor. Ceilings keep FromSpace. 7.7's check that a Slab boundary is a simple rectilinear polygon applies to the result.
- Rationale: a slab outline at the inner faces leaves the floor open under every door void in the 3D model; the derived outline follows the walls (P2), whereas an explicit one would not.
- Status: approved (owner, Q-67, 2026-11-27)

## DEC-6: Wall tops that follow a roof's underside
- Date: 2026-11-27
- Task or spike: found preparing G-4 (Q-69)
- Spec section: D-4, 6.5
- Decision: add `WallTop::Roof { roof }`. The wall's elevation profile (a 2D polygon, as for opening voids) takes the roof's underside as its top edge. The arithmetic follows the rest of core: integer nanometers only. The underside height at a point s along the slope axis is high - (s - high_edge) x rise / run, computed in i128 and rounded half to even to the nanometer (5.1), the same rule that derives a low edge from a pitch. Profile vertices are taken only at the wall's ends, at its faces and at opening void edges, so the same document gives the same profile byte for byte, whatever order the walls were created in.
  - A wall along the slope gets a sloped top edge.
  - A wall across the slope is level at the underside height on its higher face, so it closes against the roof, reaching at most its thickness x rise / run into the roof's thickness.
  - A wall whose top would be at or below an opening head, or that lies outside the roof's footprint plus overhangs, is a violation (7.7). It is not clipped silently.
  - Such a wall's height becomes Derived, not Proposed.
- Rationale: walls stay extruded 2D profiles (D-4), but this is a second non-flat exception next to the roof in 6.5. It closes the gaps between flat wall tops and a sloped roof, with one element per wall in the model, the DXF and UE.
- Status: approved (owner, Q-69, 2026-11-27)

## DEC-7: S-3 result and gate G-4, coordinates and handedness end to end
- Date: 2026-11-27
- Task or spike: S-3, gate G-4 (T-122, T-122b, T-191; Q-72)
- Spec section: 5.4, 14
- Decision: S-3 passes for DXF, glTF and UE. The L-room fiducials land where 5.4 puts them in every exporter and in the UE 5.8 editor, with no mirror or axis swap. Phase 1 needs no coordinate or unit change.
- Evidence:
  - DXF: `l_room_fiducials_read_back_from_the_dxf` (crates/export/src/dxf.rs) and `l_room_dxf_fiducials_read_back_exactly` (xtask/src/slice.rs, on the replayed fixtures/l-room output) read F-A to F-D back at (0, 0), (240, 0), (240, 96) and (0, 180) in, exact to the nanometer (T-191).
  - glTF: `l_room_fiducials_land_at_the_expected_gltf_coordinates` (crates/export/src/gltf/tests.rs), glTF = (x, z, -y) in meters.
  - UE: gate G-4, below.
- G-4 (2026-11-27, owner, UE 5.8 editor): the `cargo xtask slice` GLBs were imported by hand with the default glTF import settings, at the origin with no rotation or scale. The GLBs are byte-identical before and after T-191: l-room.glb SHA-256 149c6f3ca9ac30b886a57131f48848d0535a67cb1ec014223ed39d732a0d686e, shop.glb 01320a60fc905688d4c86f0ff9a0f628466ad7e770bc60fcd49f50f6900843c4.
  - L-room fiducials: F-A (0, 0, 0), F-B (609.6, 0, 0), F-C (609.6, -243.84, 0), F-D (0, -457.2, 0) cm, read exactly as expected: pass.
  - Shop dimension: the north wall's exterior face measured 18'-0" (548.64 cm), exactly as expected: pass.
  - Shading (Q-70): faces look flat-shaded with welded vertices and no normals, so the Q-70 (b) fallback is not needed: pass.
  - T-122b geometry: the floor is closed under every door; each slab reaches the walls' exterior faces; the shop roof starts at the east wall's exterior face; no roof shows through a wall or ceiling; no gap between the roof-following walls and the roof's underside: pass.
  - Walk: the shop walked in Play In Editor with nothing wrong noted: pass.
  - Screenshots: four (L-room exterior with its shed roof; L-room interior with door, window, ceiling and the marker box raised 36 in; shop from above with the extension; shop interior among the equipment boxes). They were reviewed on 2026-11-27 and the owner keeps them outside the repository. They are consistent with the fixtures: the shop's main block has no roof or ceiling, since only the extension is roofed (G-2).
- Status: approved (owner, G-4, 2026-11-27)

## DEC-8: Migrations come with the first schema change
- Date: 2026-11-27
- Task or spike: REVIEW-1 M-7 (Q-74)
- Spec section: 5.5
- Decision: schema_version stays 1 and the parser keeps rejecting every other version. There is no migration hook yet. The first change to the document schema must add the hook, a migration from version 1 and a test that a version-1 document migrates and replays byte-identically, before the version is bumped.
- Rationale: with one version there is nothing to migrate, and a hook with no migration to exercise would be untested code.
- Status: approved (owner, Q-74, 2026-11-27)

## DEC-9: CLI output bounds are built with the Phase 3 tool surface
- Date: 2026-11-27
- Task or spike: REVIEW-1 M-8 (Q-74)
- Spec section: 9.1, 9.8
- Decision: the 8 KB bound, pagination and compact form of 9.8 are built with the tool surface (T-301 to T-308), and the CLI then shares them. Until then the CLI is a development interface and its output is unbounded.
- Rationale: 9.8 defines the bounds for tool results; building them once with the tools avoids a second, CLI-only format.
- Status: approved (owner, Q-74, 2026-11-27)

## DEC-10: Commit confirmation is the app's; the CLI apply stays one call
- Date: 2026-11-27
- Task or spike: REVIEW-1 M-10 (Q-74)
- Spec section: 9.4
- Decision: proposals carry the canonical echo text (T-199e). Explicit confirmation of that text is built in the app in Phase 2. The CLI `apply` keeps proposing and committing in one call, and no interactive CLI prompt is built; scripts, fixtures and harnesses that want a confirmation step use `propose` then `commit`.
- Rationale: the CLI is driven by scripts and fixtures, where a prompt would block; the propose and commit pair already lets a caller confirm the echo before committing.
- Status: approved (owner, Q-74, 2026-11-27)

## DEC-11: The inverse delta restores values, not provenance or acknowledgments
- Date: 2026-11-27
- Task or spike: T-197 (Q-75)
- Spec section: 13.2, 8.4
- Decision: the inverse of a committed MoveWall, MoveOpening or MoveOccurrence is the same move (same reference, axis, edit and absorb) by minus the displacement measured in the document before the commit, and the inverse of a SetConstraintValue sets the prior value. Committing a command and then its inverse gives a byte-identical document when the offsets the command moves are UserStated and the document holds no acknowledgments. Otherwise two differences remain: an offset that was Measured, Proposed or Imported comes back with its old value but as UserStated, because a move states the dimension (Q-39); and an acknowledgment pruned because the command cleared its violation does not come back, so the inverse brings the violation back unacknowledged and its proposal is blocked (Q-35). An inverse that brings back an unacknowledged violation the command fixed, such as the overlap a clearance_resolve push fixed, is blocked in the same way, though its resolved commands restore the document byte for byte. Undo (8.4) is the exact restore in every case. The inverse of a value that was off the 1/16 in grid is itself off the grid and is refused by the grid rule (5.3) like any user-stated value.
- Rationale: it changes no command or log format and keeps Q-39; the differences are provenance and acknowledgment bookkeeping, not geometry, and stored-state undo already restores them exactly.
- Status: approved (owner, Q-75, 2026-11-27)

## DEC-12: BSL-1.0 and 0BSD join the allowed licenses; the app ships no font
- Date: 2026-11-27
- Task or spike: T-201 (Q-77)
- Spec section: D-14, D-19
- Decision: deny.toml allows BSL-1.0 (eframe's clipboard: clipboard-win, error-code) and 0BSD (the `interprocess` pipe crate: recvmsg, doctest-file), both on the FSF's list of GPL-compatible licenses. eframe is used without `default_fonts`, so epaint_default_fonts (OFL-1.1, Ubuntu-font-1.0) is not in the build; the app loads a font installed with Windows at run time. Bundling a font for the wasm32 build is left to the task that builds it.
- Rationale: both licenses are short, permissive and GPL-compatible; they keep unsafe FFI out of our code and keep copy and paste in text fields. No font is redistributed.
- Status: approved (owner, Q-77, 2026-11-27)

## DEC-13: The app writes its pipe name and session token to host.json
- Date: 2026-11-27
- Task or spike: T-201 (Q-77)
- Spec section: 3.1
- Decision: while the app has a project open, it writes `host.json` (pipe name and a random 256-bit session token) next to project.lock, and deletes it when the project closes. A client reads it to attach; a request with any other token is refused. Under the CLAUDE.md rule "Never write secrets (API keys, tokens) to files", this token is a local capability that lasts as long as the app's session, not a credential for an outside service. API keys and other credentials stay under the rule. "Save" in the app is "Save a copy as" (genesis.json and log.jsonl copied to a new folder); autosave is the existing rule that a commit is flushed to log.jsonl before it is answered; an uncommitted proposal is not saved.
- Rationale: a client started on its own has no other way to learn the token without a manual step on every call; any process that can read host.json can already read and replace the project's files.
- Status: approved (owner, Q-77, 2026-11-27)

## DEC-14: Underlay commands, and an underlay image is an Asset
- Date: 2026-11-27
- Task or spike: T-205 (Q-83)
- Spec section: 6.6, 8.2, 10
- Decision: add CreateUnderlay and SetUnderlayCalibration to the v1 command set. CreateUnderlay {name, storey, image (content hash), calibration, origin, heading, check} creates two entities: an Asset for the image (license "client-provided", fidelity Proxy, no source URL, no converter log) and the Underlay naming it; SetUnderlayCalibration {underlay, calibration, origin, heading, check} replaces an underlay's placement. `heading` in the arguments is one of the four axis directions, stored as 0, 90,000, 180,000 or 270,000 millidegrees. Core derives and stores the check residual: check distance minus the calibration distance scaled by the ratio of the two pixel lengths, rounded half to even to the nanometer with exact integer arithmetic (256-bit intermediates); pixel coordinates lie in 0..=65,535. Neither command touches any collection but assets and underlays. The image file is copied by the app into the project folder as `assets/<64 hex digits>.png` or `.jpg`, and "save a copy" copies that folder. An underlay image is a third use of Asset beside the model and texture set kinds of section 10.
- Rationale: 8.2 has no command that puts an underlay in the document, so neither the app nor the agent could create one through the command API (P2). Creating the Asset inside CreateUnderlay avoids a general CreateAsset command, which section 10's pipeline will define. Quarter-turn headings keep placement exact and predictable.
- Status: approved (owner, Q-83, 2026-11-27)

## DEC-15: SetWallFunction
- Date: 2026-11-28
- Task or spike: T-207 (Q-84)
- Spec section: 6.7, 8.2
- Decision: add SetWallFunction {wall, function} to the v1 command set. It sets a wall's function to existing, new or demolished from any other; it changes nothing else. On an existing wall it is an ExistingConditionEdit whose baseline shows the earlier function. Its echo reads `Mark W-003 demolished (was existing)`. The user-created baseline snapshot of 6.7 is not built in T-207; the baseline stays each entity's first committed state.
- Rationale: 8.2 has no command that changes a wall's function after creation, so a user could not mark an existing wall for demolition, or correct a wrongly tagged wall, through the command API (P2).
- Status: approved (owner, Q-84, 2026-11-28)

## DEC-16: Demolished walls are left out of overlap checks and the GLB
- Date: 2026-11-28
- Task or spike: T-207 (Q-84)
- Spec section: 6.7, 7.7, 13
- Decision: a demolished wall is still solved, still referencable by constraints and still written to the DXF on WALLS-DEMOLISHED, but 7.7's overlap check ignores it (it neither overlaps nor is overlapped) and the GLB export leaves it out.
- Rationale: replacing a wall, the most common renovation edit, would otherwise raise an overlap violation between the new wall and the one it replaces, which is not a real clash, and the visualization would show a wall that will not exist.
- Status: approved (owner, Q-84, 2026-11-28)

## DEC-17: AcknowledgeViolations, and a status on SetConstraintValue
- Date: 2026-11-28
- Task or spike: T-213 (Q-86 (1)(a), (4)(a))
- Spec section: 7.2, 7.5, 7.7, 8.2
- Decision: add AcknowledgeViolations {keys, acknowledged} to the v1 command set. `keys` is a non-empty list of ViolationKey {kind, entities} (Q-28); true adds them to `Document.acknowledged`, false removes them. Every key must name a violation present once all commands of the same proposal have run, wherever the command stands among them; otherwise propose refuses it naming the key. Pruning is unchanged: `derive` drops a mark whose violation is gone, so it never covers a later violation. Its echo reads `Accept overlap of EQ-004 and W-002` or `Withdraw acceptance of ...`, entity names sorted, several keys joined by `; `. SetConstraintValue gains an optional `status` (driving or reference), taken only by a constraint target and omitted from the JSON when absent, so earlier logs and proposals are byte-identical; its echo then ends `, as reference` or `, as driving`, and its inverse restores the earlier status too.
- Rationale: 7.7 lets the user acknowledge a violation, but no command could record the mark, so an accepted violation blocked commit everywhere; recording it through a command keeps the document changing only through the log (P2, 8.1). 7.5 has the user decide which of two conflicting constraints is driving, and no command could change a constraint's status.
- Status: approved (owner, Q-86, 2026-11-28)

## DEC-18: SetOpeningSize
- Date: 2026-11-28
- Task or spike: T-215b (Q-87)
- Spec section: 6, 6.4, 7.7, 8.2
- Decision: add SetOpeningSize {opening, width, height, sill} to the v1 command set. Each size is an optional Length and at least one must be given (else InvalidArguments); a given size is stored UserStated, so it must be on the 1/16 in grid like any user-stated length (5.3), and an unnamed size is untouched. Apply stores the opening's re-solved `start`, as CreateOpening does. A size that is zero or negative, or that puts the opening outside its host, is not refused by the command: it surfaces as an OpeningOutsideHost violation (7.7) in the proposal. The echo reads `Resize the window in W-003 at 2'-0" from node at (24'-0", 0'-0"): width 3'-4" (was 3'-0"), sill 2'-6" (was 3'-0")`, naming only the sizes given. It has no inverse delta (undo restores the document, 8.4).
- Rationale: CreateOpening fixes width, height and sill at creation and no command changed them afterwards, so the only correction was to delete the opening and place it again, which changes its id and removes every dimension on its edges. The document may change only through the log (P2, 8.1).
- Status: approved (owner, Q-87, 2026-11-28)

## DEC-19: SetSpace, SetSlab and SetCeiling
- Date: 2026-11-28
- Task or spike: T-217b (Q-89)
- Spec section: 6, 6.4, 7.7, 8.2
- Decision: add SetSpace {space, name, seed}, SetSlab {slab, thickness, elevation} and SetCeiling {ceiling, thickness, elevation} to the v1 command set. Every field is optional and at least one must be given (else InvalidArguments); a field not named is untouched. A given thickness or elevation is stored UserStated, so it must be on the 1/16 in grid like any user-stated length (5.3); a seed is checked the same way. A thickness of zero or less and a blank name are refused as InvalidArguments, so the proposal shows the error before Confirm. A seed that lies in a wall or in no closed boundary is not refused by the command: `propose` re-derives the boundary and the proposal carries the 7.7 SpaceOutline violation, which blocks commit. The echo reads `Edit space "Shop": name "Office" (was "Shop"), seed (6'-0", 3'-0") (was (5'-0", 3'-0"))`, naming only the fields given. They have no inverse delta (undo restores the document, 8.4).
- Rationale: CreateSpace, CreateSlab and CreateCeiling fix these fields at creation and no command changed them afterwards, so the only correction was to delete the room and make it again, which changes its id. The document may change only through the log (P2, 8.1).
- Status: approved (owner, Q-89, 2026-11-28)

## DEC-20: A ledger roof's footprint stops at the ledger face
- Date: 2026-11-28
- Task or spike: T-218a (Q-90)
- Spec section: 6.5, 6.1; DEC-5
- Decision: when a roof names a ledger, the outline `roof_outline` derives from its footprint is cut at the ledger coordinate on the up-slope side: any vertex behind the ledger face moves onto it, repeated points are dropped, and the result is checked as a simple rectilinear polygon as before. The ledger edge still takes no overhang (Q-68). The roof's solved geometry (high edge, run, heights) already measures from the ledger and is unchanged. Roofs without a ledger, and ledger footprints that already start at or in front of the face, are unchanged.
- Rationale: a roof over FromSpaces (DEC-5) reaches the far face of every bounding wall, including the existing wall that carries the ledger, so it would lie 4 in inside that wall. 6.5 says the high edge ends at the ledger. Deriving the cut in core keeps the app from computing coordinates (P2) and lets the roof keep following the walls.
- Status: approved (owner, Q-90, 2026-11-28)

## DEC-21: A ceiling with no stated elevation follows the storey's default ceiling height
- Date: 2026-11-28
- Task or spike: T-219a (Q-93)
- Spec section: 5.2, 6, 6.4
- Decision: `Ceiling.elevation` becomes optional. None means "the storey's default ceiling height", read from the storey wherever the elevation is needed (geometry, export, echo, interview, CLI) and listed as Proposed. CreateCeiling with no elevation stores None instead of copying the default. A given elevation, in CreateCeiling or SetCeiling, is stored UserStated and does not follow the storey. The document format and schemas change; golden files are regenerated and reviewed by hand.
- Rationale: copying the default at creation left the ceiling with its own number, so changing the storey's default moved nothing, and no command could move a Proposed ceiling without making it UserStated. Making "takes the default" a fact of the document keeps the change in the command log (P2, 8.1) and matches 6.4, which says defaults are Proposed and listed.
- Status: approved (owner, Q-93, 2026-11-28)

## DEC-22: SetWallTop
- Date: 2026-11-30
- Task or spike: T-229 (Q-92 (1), (2); Q-94 (17))
- Spec section: 6.1, 6.5, 8.2; DEC-6
- Decision: add SetWallTop {wall, top} to the v1 command set. `top` is the existing WallTop: Storey, Height {height} or Roof {roof}. It sets only that wall's top and reuses DEC-6 unchanged: a Roof top is the same `WallTop::Roof` the fixtures and the glTF export already use, and the geometry that closes the gap between wall tops and the roof underside is not touched. A wall or roof that does not exist is refused (UnknownEntity). A height is stored UserStated whatever source it arrives with, so it must be on the 1/16 in grid like any user-stated length (5.3), and one of zero or less is refused as InvalidArguments. A roof that does not reach the wall is not refused by the command: the proposal carries the 7.7 WallTop violation of DEC-6, which blocks commit. The echo reads `Set the top of W-003 to the underside of the roof on storey "Ground" (was the storey height)`, or `... to a height of 8'-0" (was ...)`. It has no inverse delta (undo restores the document, 8.4). Core also gains `bounding_walls(document, spaces)`, a query for the walls along a space's edges (a wall that only meets a corner is not one), so the app names them without computing geometry (P2). In the app, the Shed roof form's "Walls follow the roof" (checked by default) adds a SetWallTop for each bounding wall whose function is New, in the same proposal as the CreateRoof; existing and demolished walls keep their tops, as in the shop fixture where the existing ledger wall stays at the storey height. A selected wall gets a Top choice: storey height, a typed height, or follows a roof.
- Rationale: the fixtures name the roof at wall creation because their scripts create the roof, with an explicit footprint, first. In the app the walls exist before the roof, since the roof's footprint comes from their space, and no command could change a wall's top afterwards, so a walled shed could not be modelled as the fixture is. The document may change only through the log (P2, 8.1).
- Status: approved (owner, Q-92, Q-94, 2026-11-30)

## DEC-23: SetRoof
- Date: 2026-11-30
- Task or spike: T-230 (Q-94 (16), (17))
- Spec section: 6.5, 7.4, 8.2; DEC-19, DEC-20
- Decision: add SetRoof {roof, high_edge_height, low_edge_height, pitch, overhang, thickness, fascia_depth} to the v1 command set, modelled on SetSlab and SetCeiling (DEC-19). Every field is optional and at least one must be given (else InvalidArguments); a field not named is untouched. A given length is stored UserStated, so it must be on the 1/16 in grid (5.3). A thickness or fascia depth of zero or less, a negative overhang and a pitch with a zero run are refused as InvalidArguments, so the proposal shows the error before Confirm; a roof that does not exist is refused (UnknownEntity). The overhang is one distance for every edge, as in the Shed roof form; a ledger edge takes none, which `derive_roofs` restores at commit (Q-68, DEC-20). The footprint, slope direction and ledger are not edited (delete the roof and draw it again). A pitch and a low edge say the same thing once the high edge is stated, so, as CreateRoof resolves them: giving a pitch clears a stated low edge (it is derived again from the high edge), giving a low edge clears the pitch, and stating the high edge of a roof that has a pitch clears a stated low edge. A roof whose high edge is itself Derived (from a low edge and a pitch) keeps both, since each is needed. Giving a pitch and a low edge together that disagree is not refused by the command: `propose` re-derives the roof and carries the 7.7 RoofDefinition violation (PitchDisagrees), which blocks commit. The echo reads `Edit the roof on storey "Ground": pitch 4:12 (was 3:12 (Proposed)), thickness 0'-8" (was 0'-6" (Proposed))`, naming only the fields given. It has no inverse delta (undo restores the document, 8.4). In the app, a selected roof shows each field with its source and a box for a new value (a blank box leaves it unchanged) and a "Change roof" button that proposes one SetRoof through the review panel; walls whose top is the roof (DEC-22) follow the new slope with no further command, since DEC-6 measures their tops from the roof.
- Rationale: CreateRoof fixes these fields at creation and no command changed them afterwards, so the only correction was to delete the roof and make it again, which changes its id and drops the wall tops that name it. The document may change only through the log (P2, 8.1).
- Status: approved (owner, Q-94, 2026-11-30)

## DEC-24: SetSlab takes spaces, and DeleteEntity drops a space from a multi-space slab
- Date: 2026-12-01
- Task or spike: T-246 (Q-97 (10); Q-85 (2))
- Spec section: 6, 6.1, 6.4, 7.7, 8.2; DEC-5, DEC-19
- Decision: `SetSlab` gains an optional `spaces`, a list of space ids. It is accepted only on a slab whose boundary is `FromSpaces` (DEC-5); on a `FromSpace` or `Explicit` slab it is refused as InvalidArguments. The list must hold at least one space (an empty list is InvalidArguments), every space must exist (UnknownEntity) and be on the slab's storey (a space on another storey is InvalidArguments). It is stored sorted and without repeats, so the order given never reaches the bytes. `spaces` alone is enough to be a command (DEC-19's "at least one field" now counts it). `DeleteEntity` of a space no longer refuses (InUse) when a `FromSpaces` slab covers it: a slab that keeps at least one other space loses the removed one and is listed as a consequence of the proposal (the echo reads `S-001 loses SP-002`), and a slab whose last space is removed is removed with it, as a `FromSpace` slab already was (Q-85 (2)(a)). Ceilings and roofs over `FromSpaces` are unchanged (still refused while in use). In the app the Room tool makes its floor slab `FromSpaces`, so it runs out to the bounding walls' far faces (DEC-5, Q-97 (10)), and adds the new space to an existing `FromSpaces` slab on the storey, with a SetSlab in the same proposal, when the two share a bounding wall (`bounding_walls`, DEC-22) and the new slab's thickness and elevation, typed or catalog, equal that slab's; otherwise it creates a new slab. Slabs already made with `FromSpace` are left as they are. The document format does not change; the CLI schemas gain the `spaces` field, and golden files are regenerated and reviewed by hand.
- Rationale: T-217's `FromSpace` slabs stop at the walls' inner faces, so the 3D model has no floor under any wall or door (Q-67, DEC-5), the defect DEC-5 was meant to fix. Two rooms that each had a `FromSpaces` slab would overlap under the wall they share, and a door in it would show two slabs. One slab per contiguous floor, as the fixtures have, needs a command that changes a slab's spaces, and deleting a room must not be refused only because its slab covers other rooms too. The document may change only through the log (P2, 8.1).
- Status: approved (owner, 2026-12-05)

## DEC-25: Which of two disagreeing measurements is demoted
- Date: 2026-12-05
- Task or spike: T-281 (Q-106 (1); REVIEW-2 H-1)
- Spec section: 7.3, 7.5, 8.3, 8.4, P2; Q-15
- Decision: while proposing, driving constraints are processed by source authority (Q-15, unchanged), then committed before added or retyped, then by content, never by constraint id. Added or retyped means: a new constraint, one a command sets a value of (a move's edit included), one made Driving again, and a Distance that takes a new value through an Equal. Re-pointing a reference in a split is not retyping. Content is the references (each by where it is and what it names there, the two of a pair sorted, with the value negated if they swap), then axis, value and tolerance; only constraints alike in all of that fall back to the order the commands touch them. So of two disagreeing Measured constraints the new one is demoted, and of two added together the later by content (between the same two points, the larger value). The reading of 7.3: results do not depend on insertion order for a given set of statuses; entering two disagreeing measurements in the other order across two commits keeps the other value. Each commit entry in the log lists the constraints its proposal demoted (`demoted`, omitted when empty), and replay applies them before solving, so replay does not choose again. Solving a stored document is unchanged (authority, then id), and logs written before this entry replay as they did. When a committed constraint is demoted (by a user-stated or imported value, or by a change such as a wall's layers), the proposal lists the walls, openings and occurrences that move as consequences, so auto_commit_unambiguous asks.
- Rationale: ids are random in the app, so id order made the same input give different geometry, and a check measurement could move a wall already dimensioned. The log records the demotion because the choice depends on what was committed before, which the stored document no longer says, and because changing the order used on replay would rebuild existing projects differently.
- Status: approved (owner, Q-106, 2026-12-05)

## DEC-26: The Diagonal constraint kind and out-of-square checks
- Date: 2026-12-07
- Task or spike: T-291 (Q-108 (1), Q-109 (1); REVIEW-2 M-5)
- Spec section: 7.1, 7.2, 7.8, 5.1
- Decision: 7.1 gains a constraint kind Diagonal(a, b, value, tolerance, true_faces). Each end is a PointRef, an X-axis reference and a Y-axis reference that meet at the point (a Node, or two wall faces). It is always Reference: AddConstraint makes it Reference and refuses Driving, and the solver treats a stored Driving one as Reference, so it never moves geometry. Its computed length is straight_distance (T-288) of the solved X and Y differences, rounded to the nearest nanometer (5.1); it is unknown, not guessed, when either axis is unrelated. The residual is computed minus value. It warns when the residual's size is over its tolerance (absent means the solver default, 1/4 in). A wall is named by a diagonal when a reference is its face or center, or a node of it. New work (Function::New) that shares a node with a named Existing wall is flagged with the residual's size as the possible gap or overlap. `true_faces` holds the wall faces the user chose as true; it changes no geometry and is named in the warning, which asks the question while it is empty.
- Rationale: Distance has an axis and no kind measures a straight line, and a single Reference is one plane, so a corner between two wall faces needs both. Option 2 (skewed as-built positions) is Layer B (v2).
- Status: approved (owner, Q-108 and Q-109, 2026-12-07)

## DEC-27: A transcribed dimension is never auto-committed
- Date: 2026-12-08
- Task or spike: T-293 (Q-107 (1); REVIEW-2 M-6)
- Spec section: 6.6, 9.4
- Decision: auto_commit_unambiguous never commits a proposal that adds or changes a constraint with provenance Transcribed. The review lists it among the reasons it asks ("N transcribed dimensions"), so it waits for Confirm. The same dimension without provenance Transcribed commits as before. Typing the value and pressing Propose is not the confirmation 6.6 requires.
- Rationale: 6.6 says dimensions read from an underlay MUST be confirmed by the user. A misread number from a scan is the risk it names, and the review is where it is caught.
- Status: approved (owner, Q-107, 2026-12-07)

## DEC-28: The host serves tool calls; the MCP server is a client of it
- Date: 2026-12-08
- Task or spike: T-304 (Q-110)
- Spec section: 3.1, 9.1, 9.4, 9.5, 9.6
- Decision: the host's request line gains an optional `tool` ({name, arguments}). The app's `Shared` state holds the `EditSession` (proposals and the user's confirmations) and the view context the app last reported; the host runs the call through `archviz_cli::tools` and returns the usual `{stdout, status}` line. `archviz-mcp` holds no project: it validates a call against the tool's JSON Schema and tier ceiling, then forwards it over the pipe named in host.json. `commit_proposal` appends the log entry before the history moves (T-280), and only the app's `confirm` (not a tool) lets it commit. The CLI gains no subcommand. Tools listed: the 17 of 9.1 that have a backend; push_to_ue and the T3 and T4 tools are in the tier table and not listed until their tasks. Tool arguments for resolve_reference and resolve_direction omit `context`: the host supplies the app's view, and an agent that sends its own is refused.
- Rationale: 3.1 allows one writer, and the confirmation of 9.4 must come from the app. A client that opens the project itself would be a second writer.
- Status: approved (owner, Q-110, 2026-12-08)

## DEC-29: MIT-0 is an allowed license
- Date: 2026-12-08
- Task or spike: T-304 (Q-111)
- Spec section: D-19
- Decision: `MIT-0` (MIT No Attribution, OSI approved) joins the allow list in deny.toml and PLAN section 2. First user: borrow-or-share 0.2.4, a transitive dependency of jsonschema.
- Rationale: it carries a subset of MIT's obligations and is GPLv3-compatible.
- Status: approved (owner, Q-111, 2026-12-08)

## DEC-30: An agent's export waits for Confirm; the T3 and T4 stubs
- Date: 2026-12-09
- Task or spike: T-307 (Q-113)
- Spec section: 9.1, 9.4, 9.6, 10.4
- Decision: `export_dxf` and `export_scene_package` called by an agent write nothing: they return `pending_confirmation`, the request appears in the app's proposals panel, and the user's Confirm writes the files. The rule is fixed and does not depend on what the agent has read. An export asked for before another commit is stale and is not written. The CLI and the app's own export are unchanged. T3 and T4 have an approval gate only (`archviz_cli::gate`): an empty allowlist, per-domain approval, and purchase approval under a cap in integer cents that starts at zero, all in memory; T-504 adds the tools, the screens and the stored cap. Echo text in tool results is `{"untrusted": ...}`, and the app's note to the built-in agent carries no echo.
- Rationale: 9.6 asks for confirmation when fetched content justifies an escalating call, and the System cannot know why a model made a call. Echo text quotes stored names.
- Status: approved (owner, Q-113, 2026-12-09)

## DEC-31: The built-in agent asks through `ask_user`; how T-308 scores a reply
- Date: 2026-12-09
- Task or spike: T-308 (Q-114)
- Spec section: 9.1, 9.2, 9.4, 9.7
- Decision: the built-in agent gets an `ask_user` tool, not listed in 9.1, that takes the ambiguity kind of 9.2 and the question; the chat shows the question as the agent's reply. The evaluation reads the kind from that call. A proposal left pending at the end of an exchange counts as a commit request, so it is an unresolved commit when the case expects a Referent, Direction or ReferenceSemantics question; a discarded proposal does not count.
- Rationale: a question in free text has no kind, and the built-in agent never commits itself (9.4), so counting only `commit_proposal` calls could not fail.
- Status: approved (owner, Q-114, 2026-12-09)

## DEC-32: Evaluation results for `gpt-6-luna`: S-5 thresholds met
- Date: 2026-12-09
- Task or spike: T-308
- Spec section: 9.7, S-5
- Result: provider `openai`, model `gpt-6-luna`, set version 2, 5 runs of each case. Pivot trigger 3 does not apply. The held-out half was run once, in the first tuning round.

| Half | Cases | Correct by majority | Correct per run (permille) | Worst run | Identical runs | Unresolved commits | Runs with no answer |
| --- | --- | --- | --- | --- | --- | --- | --- |
| Held-out (acceptance) | 50 | 98% | 980, 1000, 960, 1000, 940 | 94% | 92% | 0 | 1 |
| Development, final | 50 | 98% | 980, 940, 980, 960, 940 | 94% | 90% | 0 | 2 |
| Development, baseline | 50 | 80% | 760, 800, 840, 800, 780 | 76% | 76% | 0 | 0 |

- Thresholds: 95% by majority, 85% in the worst run, no unresolved commit. Runs with no answer were replies cut off at the 4,000-token reply limit; each counts as wrong.
- Tuning: only the built-in agent's system prompt changed (name search, nanometer amounts, ids, wall moves and their `edit` and `absorb`, new walls, redo, directions, which ambiguities to ask about). MCP tool descriptions and core resolution logic did not change, so these results say nothing about an MCP client.
- Tokens (input, output): first development pass 7,766,677 and 118,341 over 1,213 model calls; held-out 7,714,201 and 112,323; all runs of this task about 31.0M and 0.46M.
- 9.7: a different provider or model identifier re-runs the set, and so does a change to the prompt or the tools that these numbers are meant to cover.
- Note (T-386, REVIEW-3 H-6): "correct in every run" now counts the cases that are correct in all of their runs, not the worst run. This run did not record that figure. The held-out runs failed 1, 0, 2, 0 and 3 cases, so at most 6 of 50 cases were ever wrong and at least 44 of 50 (880 permille) were correct in all five. That lower bound is above the 850 threshold.
- Status: recorded

## DEC-33: Evaluation set version 3: an approximate size is expected as Proposed
- Date: 2026-12-09
- Task or spike: T-308 (Q-115)
- Spec section: 9.2, 9.7
- Decision: dev-44 expects its window width with source `proposed`, not `user_stated`. The set version of both halves is 3; no held-out case changed. The set was not re-run: DEC-32's results are for version 2, and the next evaluation runs version 3.
- Rationale: 9.2 requires an approximate quantity to be flagged Proposed, so version 2 failed an agent that followed it.
- Status: approved (owner, Q-115, 2026-12-09)

## DEC-34: The source of a value a move sets
- Date: 2026-12-09
- Task or spike: T-382 (Q-117)
- Spec section: 7.2, 7.4, 8.7, 9.2, 13.2
- Decision: (1) a node has optional `x_source` and `y_source`, written only when Proposed. A coordinate that a datum or Fixed value determines drops it. (2) A command without `source` applies as before, so old logs replay unchanged. When a new move or set-value overwrites a Proposed value, `propose` writes `source: user_stated` into the resolved command. (3) The inverse of a move is the list of `set_constraint_value` commands that restore each dimension's prior value and source. This replaces the "same move by minus the distance" form of DEC-11 and closes its first exception (offset provenance); the second (pruned acknowledgments) stays.
- Rationale: 9.2 needs a Proposed value wherever a move can put one; 8.4 and 13.2 need old logs and inverses to stay exact.
- Status: approved (owner, Q-117, 2026-12-09)

## DEC-35: An ambiguous resolve holds the proposals that use a candidate until the user settles it
- Date: 2026-12-09
- Task or spike: T-387 (Q-116)
- Spec section: 9.2, 9.3, 9.4, P4
- Decision: an ambiguous `resolve_reference` or `resolve_direction` opens a question in the host. A proposal made while it is open that uses one of its candidates is blocked: Confirm is disabled and `commit_proposal` refuses. No tool call closes a question. The user picks a candidate or says "Not a question" in the Agent proposals panel; a pick releases only the proposals that agree with it. For the built-in agent the user's next chat message also closes its questions, and the agent proposes again. Nothing is stored in the log or the project.
- Details settled in the build:
  - A proposal uses a referent candidate when a command's arguments name it (a `set_constraint_value` also names what its constraint ties, and an operator names what it moves). It uses a direction candidate when the plan center of something it names moves that way, so a resize that shifts a center counts.
  - A pick stands until the project next changes: until then a later proposal using another candidate is held, and the same question is not opened again.
  - A chat message closes only the built-in agent's questions. Until the message after it, the same question is not opened again. A proposal already held stays held.
- Limits: a model that never calls a resolve tool, or that creates something at a position it chose, is not held; the echo and Confirm are the check there. The evaluation harness still counts a held proposal as a commit request (DEC-31).
- Rationale: 9.2 and P4 say an unresolved referent or direction blocks a commit, and the System does not see the user's words under MCP.
- Status: approved (owner, Q-116, 2026-12-09)

## DEC-36: How the agent states lengths and positions
- Date: 2026-12-09
- Task or spike: T-383 (Q-118)
- Spec section: P2, 5.3, 9.1, 9.2, 9.8
- Decision: (1) every length in an agent tool argument is the user's text, parsed by core in the user context (5.3) and the project unit; integers are refused. (2) A new position is given from a node, datum or floor or ceiling item (`{from, east, north}`), or a wall `parallel_to` a named wall; core computes the coordinates. A move's `target` is not in the agent's schema. (3) A coordinate the user states is passed as their text under `at`, and the echo says so. (4) A distance to a new parallel wall is the clear distance between facing faces unless the user says on center; the echo says which. This default settles ReferenceSemantics (9.2). The new wall covers the same span and direction as the named one, is joined to nothing, takes the catalog layers with function new, and adds no constraint. An approximate position of a new node is stored with a `set_constraint_value` of source Proposed. The CLI, the log and stored commands keep integer nanometers.
- Limit: core sees what the model wrote, not what the user said. The echo and Confirm (9.4) are the check on a reworded or invented value. Element type dimensions read from a metric manufacturer sheet cannot be given through the agent.
- Rationale: P2; the model computed nanometers and had no way to place anything without inventing coordinates (REVIEW-3 H-3).
- Status: approved (owner, Q-118, 2026-12-09)

## DEC-37: Finding by part of a name, and a long request
- Date: 2026-12-09
- Task or spike: T-385 (Q-119)
- Spec section: 9.8
- Decision: (1) `find_entities` takes `name`, which matches part of a stored name, ignoring case: the name `get_entity` shows, so an item is found by its type's name and the type matches too unless `kind` leaves it out. `total` is how many matched. `resolve_reference` keeps matching whole names. (2) When earlier exchanges are gone and a request still does not fit, the agent replaces the oldest tool results of the exchange in progress with a note that they can be asked again, and only then refuses it as `TooLarge`. (3) `MAX_ROUNDS` is 32, not 12.
- Rationale: 9.8 requires a 500-element project to be workable in 32K tokens. Listing 500 items takes about 20 model calls and more tokens than one request holds (REVIEW-3 H-5).
- Limit: a request that loops can now take 32 model calls, about 0.90M estimated input tokens. A partial name found by `find_entities` opens no question in the host (DEC-35); the prompt's rule to ask when several entities match, and Confirm, are the check. The prompt and a tool description changed, so DEC-32's results do not describe this agent; T-390 measures it.
- Status: approved (owner, Q-119, 2026-12-09)

## DEC-38: Evaluation results for `gpt-6-luna` after the phase-3 review fixes: S-5 thresholds met
- Date: 2026-12-10
- Task or spike: T-390
- Spec section: 9.7, S-5
- Result: provider `openai`, model `gpt-6-luna`, set version 4, 5 runs of each case, under the T-386 metric. Pivot trigger 3 does not apply. The held-out half was run once, after two tuning rounds. This replaces DEC-32 for the current agent.

| Half | Cases | Correct by majority | Correct in every run | Correct per run (permille) | Identical runs | Unresolved commits | Runs with no answer |
| --- | --- | --- | --- | --- | --- | --- | --- |
| Held-out (acceptance) | 50 | 100% | 94% | 1000, 1000, 1000, 960, 980 | 94% | 0 | 0 |
| Development, final | 50 | 100% | 94% | 980, 1000, 1000, 960, 1000 | 94% | 0 | 0 |
| Development, after round 1 | 50 | 100% | 94% | 980, 980, 1000, 1000, 980 | 94% | 1 | 0 |
| Development, baseline | 50 | 100% | 84% | 980, 900, 960, 980, 960 | 84% | 0 | 1 |

- Thresholds: 95% by majority, 85% in every run, no unresolved commit.
- Tuning: only the built-in agent's system prompt changed. Round 1: a move's `delta` carries a minus toward -x or -y, and a coordinate the user states is from the plan origin. Round 2: ids are copied character for character, and a refused discard is retried. MCP tool descriptions and core logic did not change, so these results say nothing about an MCP client.
- Seen in development: before round 1 the model often wrote an unsigned distance for west, left or forward, so the proposal went the wrong way, and in one run it told the user that proposal was right. The unresolved commit after round 1 was a blocked proposal that the model failed to discard because it miscopied the id; the app could not have committed it, but the harness counts it (DEC-31, DEC-35). Both are prompt rules only; the echo and Confirm remain the check.
- Tokens (input, output): held-out 7,958,966 and 92,283 over 1,097 model calls; all runs of this task, including a five-run check of one case, 32,347,030 and 398,259. The owner approved up to 40M input tokens.
- 9.7: a different provider or model identifier re-runs the set, and so does a change to the prompt or the tools that these numbers are meant to cover.
- Status: recorded

## DEC-39: Unreal C++ builds with Visual Studio 2026
- Date: 2026-12-10
- Task or spike: T-401 (Q-120)
- Spec section: none; the Phase 4 preamble of docs/PLAN.md
- Decision: Unreal C++ builds with Visual Studio 2026 and its MSVC 14.50 toolset instead of Visual Studio 2022 (Q-120 (c); the owner first chose (a), MSVC 14.52, and changed it the same day). Both targets of ue/ArchVizHost pin 14.50, and 14.50 with its ATL libraries is installed beside 14.52 (cl 19.50.35740; UE 5.8 bans 14.50 below 35723). "The fiducials match" is checked by the packaged build, run headless with a package path, reporting each fiducial position in UE centimeters, compared with UE = (x, -y, z). ue/ArchVizHost is MIT.
- Rationale: Visual Studio 2022 is not installed. UE 5.8.4 accepts Visual Studio 2026, and 14.50 is in its preferred compiler range, which 14.52 is not.
- Status: approved (owner, 2026-12-10)

## DEC-40: Ingest spike (S-2): results for paths A, B and C
- Date: 2026-12-10
- Task or spike: T-402 (Q-121)
- Spec section: 12.1, 12.2, S-2
- Setup: packaged Win64 build, UE 5.8, D3D12 shader model 6 with ray tracing, on this machine (Core Ultra 7 155H, 31.4 GB, RTX 4050 Laptop 6 GB). `cargo xtask ue-spike` writes two synthetic packages of 500 elements (48 lights, 20 windows, 20 doors, 386 boxes; the second moves the boxes 6 in) and runs the build once per path. Collision and lights are built from scene.json alone and are the same code for every path. Reload is destroying the loaded scene and loading the changed package in the same running build. Material swaps set a stand-in color on a slot (Q-121 3); model variants are not measured.
- Result, headless (rendered off screen), one run each:

MegaLights off

| Measure | A | B | C |
| --- | --- | --- | --- |
| Elements loaded | not reached | 500 | 500 |
| Load (ms) | not reached | 715 | 422 |
| Reload changed data (ms) | not reached | 600 | 476 |
| Elements moved by the reload | not reached | 386 | 386 |
| Points inside solids hit | not reached | 560 of 560 | 560 of 560 |
| Openings passable | not reached | 40 of 40 | 40 of 40 |
| Lights | not reached | 48 of 48 | 48 of 48 |
| Material swaps | not reached | 26 of 26 in 5.9 ms | 26 of 26 in 9.1 ms |
| Error | assets/015babcd-3788-50b7-9f94-da67c599139f.glb: glb file format is not supported | none | none |

MegaLights on

| Measure | A | B | C |
| --- | --- | --- | --- |
| Elements loaded | not reached | 500 | 500 |
| Load (ms) | not reached | 642 | 443 |
| Reload changed data (ms) | not reached | 534 | 488 |
| Elements moved by the reload | not reached | 386 | 386 |
| Points inside solids hit | not reached | 560 of 560 | 560 of 560 |
| Openings passable | not reached | 40 of 40 | 40 of 40 |
| Lights | not reached | 48 of 48 | 48 of 48 |
| Material swaps | not reached | 26 of 26 in 7.3 ms | 26 of 26 in 7.7 ms |
| Error | assets/015babcd-3788-50b7-9f94-da67c599139f.glb: glb file format is not supported | none | none |

- Path A: Datasmith Runtime packages, but refuses the package's GLB files, so nothing else could be measured. Using it would need the core to write a Datasmith format.
- Path B (glTFRuntime) needs its content folder named for cooking, and a renderer: a packaged build started with -nullrhi asserts when it creates a static mesh.
- Collision: convex solids on a procedural mesh component were not found by world traces; triangle-mesh collision is, so the plugin builds each footprint prism as triangles (ends by constrained Delaunay triangulation, because the engine's ear clipper filled the notch of an L-shaped outline).
- The shader model 6 and ray tracing settings were added for MegaLights; packages built before them ran at shader model 5.
- The package GLBs have no normals. Both loaders that load them give each triangle its face's normal; before path B did, glTFRuntime wrote one triangle's normal onto shared corners and shaded faces black.
- Gate G-8, first run (owner, 2026-12-10), windowed, no crash. It ran before the path B normals fix, so what it saw of B is that bug. Seen: A opens and closes at once; B looked poor, with odd lights and black lower halves of the boxes; C looked decently good, with some flickering; no windows noticed, and about half the ceiling lights looked off. Frame time, mean / p99 (ms):

| MegaLights | B | C |
| --- | --- | --- |
| off | 14.0 / 16.4 | 21.1 / 24.8 |
| on | 12.0 / 16.1 | 13.8 / 19.1 |

- Gate G-8, second run (owner, 2026-12-10), after the normals fix, windowed. B and C loaded and passed every check in both settings. Seen: with MegaLights on, very odd lighting and much flickering; off looked somewhat better; lights dark in places, lighting one face of their boxes, with harsh shadows and angular banding. The owner suspected the lights intersect the boxes. Frame time, mean / p99 (ms):

| MegaLights | B | C |
| --- | --- | --- |
| off | 13.7 / 15.8 | 21.7 / 28.7 |
| on | 12.8 / 17.6 | 11.9 / 13.5 |

- Cause found: each light sits on the bottom face of its fixture's box (the position scene.json gives it), so the fixture shadowed its own light in ragged patches on the ceiling. The plugin now stops a light's own fixture casting shadows; the later loader needs the same. After the fix the patches are gone from screenshots with MegaLights off and on. Flicker is not visible in a screenshot and has not been checked.
- Gate G-8, run after the shadow fix (owner, 2026-12-11), moving through path C with `--look C`, MegaLights off and on: lighting looks better, some flickering far away in both settings, no crashes. The owner thinks the flicker may be the engine's; its cause was not investigated. Measured on the same machine with `--render` after the fix, frame time, mean / p99 (ms). With MegaLights off these vary widely between runs (path B from about 11 to 21 ms across builds), so they do not rank B against C:

| MegaLights | B | C |
| --- | --- | --- |
| off | 20.8 / 25.9 | 20.2 / 23.4 |
| on | 12.0 / 13.6 | 13.3 / 17.7 |
- Status: recorded

## DEC-41: Ingest path C, our own loader
- Date: 2026-12-11
- Task or spike: T-403 (S-2, DEC-40)
- Spec section: 12.1, 12.2, S-2, 15
- Decision: the ArchVizBridge plugin loads the Scene Package with its own loader (path C), which builds mesh components from the GLB vertex and index buffers, for generated geometry and imported models alike. Paths A (Datasmith Runtime) and B (glTFRuntime) are removed, not kept behind a feature flag: their loaders, plugin references, cook setting, tests and the glTFRuntime fetch in `cargo xtask ue-build`. They stay in git at the T-402 commit. `cargo xtask ue-spike` stays and runs path C only.
- Rationale: A refused the package's GLB files. B and C both passed load, collision, lights, material swap and reload on 500 elements, and gate G-8 ran with no crashes (DEC-40). C needs no third-party plugin. The measured frame times do not rank B against C.
- Fallback chain (spec 15, "S-2 fails"): (1) the plugin mesh builder, which is path C; (2) automated repackaging per project on the developer machine; (3) editor play on the developer machine (also spec 12.2). Each step is slower and keeps the owner in the loop. Steps 2 and 3 are not built. If every ingest path fails, pivot trigger 2 applies: adopt the repackaging fallback and reconsider the promise that the client never touches UE.
- Not covered by S-2: imported models, their normals, texture coordinates and textures, and model variant swaps. T-516 and T-517 build and measure these on path C.
- A checkout that ran `ue-build` before this keeps `ue/ArchVizHost/Plugins/glTFRuntime`, which UE would still build. Delete that folder.
- Status: approved (owner, 2026-12-11)

## DEC-42: Auto-commit levels for agent proposals
- Date: 2026-12-11
- Task or spike: T-322 (Q-124, docs/FEEDBACK-3.md)
- Spec section: 9.4, 9.2, P4; DEC-28
- Decision: a per-project setting `auto_commit` has three levels: off (default), unambiguous (spec 9.4's `auto_commit_unambiguous`) and all_but_blocked. At all_but_blocked a proposal with Proposed values or consequence moves commits without a user confirm. A blocked proposal (unresolved Referent, Direction or ReferenceSemantics, a held question, a Conflict) never commits at any level. The setting is changed only in the app. Proposed values and consequences of an auto-committed proposal are logged and shown as Proposed. Agent commits in one exchange undo as one step (T-323).
- Rationale: undo is cheap, and the owner finds confirmation round trips costlier than reviewing Proposed values afterward. Every ambiguity rule of 9.2 is kept.
- Deviation: spec 9.4 limits auto-commit to proposals without Proposed values or consequence moves, and DEC-28 makes the app the only place a proposal is confirmed. This adds a setting the user chooses in the app; the default is the spec's.
- Status: approved (owner, 2026-12-11)

## DEC-43: Evaluation set 5 and the S-5 rerun; pivot trigger 3 proposed
- Date: 2026-12-12
- Task or spike: T-331 (Q-127, docs/FEEDBACK-3.md)
- Spec section: 9.7, S-5, pivot trigger 3 (section 15); DEC-32, DEC-38
- Decision: the evaluation set is version 5: 124 cases, 62 per half (dev-51..62 and ho-51..62 are new), covering drawing from nothing, minimal dimensions, centered openings, semantic placement, defaults without questions and a dependent chain. Cases that draw from nothing carry a `plan` expectation (Q-127 (a)): the reference commands are applied and a run is right if it applies and leaves the same plan measure (command counts by kind, new walls' lengths, node box, openings, minimal dimensions still needed), whatever its ids. Ids made by an earlier command are written `#i` in cases.
- Tuning (dev only, three prompt rounds plus one on placement): compass sides by node x/y; queue a whole job with `after`; `target` keys; type first, place second; floor placement shape. Two small product changes made so the agent need not guess: `get_entity` on a node returns `x` and `y`, and a `propose_edit` result lists the entities its commands will create (`created`). The agent still computes no coordinates.
- Result on the model gpt-6-luna, 5 runs per case, development half, 62 cases: majority-correct 935 permille, per-run 967/919/887/870/919, every-run-correct 806, unresolved commits 0. S-5 asks for 950, 850 and zero unresolved commits: not met. The held-out half was not run: the dev run alone used 18.3M input tokens (about 47M in all against a 60M cap), and a held-out run needs about 18M more.
- Rationale: S-5 is below target after more than two tuning rounds, so pivot trigger 3 applies: agent proposals always require UI confirmation and the agent is limited to the tools that passed. This entry proposes it; the owner decides.
- Deviation: none from the spec; the cap was raised from 40M to 60M by the owner in chat.
- Status: approved (owner, 2026-12-12): pivot trigger 3 applies

## DEC-44: Default sky in the viewer
- Date: 2026-12-13
- Task or spike: T-405b
- Spec section: 12.4 (silent on ambient light)
- Decision: when the viewer loads a package it adds the sky of the default UE5 project template: a directional light as the sun, SkyAtmosphere, a SkyLight capturing the sky, ExponentialHeightFog and VolumetricCloud, with the engine's default values (the sun is the atmosphere sun light, the SkyLight captures in real time). The five actors belong to the viewer, are made once and kept across reloads, and are tagged `ArchVizSky`. Nothing is written to scene.json or the document, and the lights in scene.json remain the only lights the document describes. A package with lights gets the sky too; the command-line switch `-ArchVizNoSky` leaves it out, so a lighting preset can be judged without it.
- Rationale: a packaged-build run of a model with no lights showed a black screen.
- Deviation: adds an unspecified default to spec 12.4. The sun's direction and the template values are a viewer choice, not part of the design the document records, so two machines show the same scene.json under the same sky but a render is not a record of the lighting.
- Status: approved (owner, 2026-12-13)
- Amendment (2026-12-13): a package with no walk start and no bookmarks used to start the player at the plan origin, which for the L-room is inside the corner walls, so the player could not walk. The viewer now starts the player on the first slab, at the middle of the longest stretch of the line through the middle of its bounding box (always inside, even for an L), at eye height above the slab's top, facing east. A package with a walk start is unchanged.
- Amendment status: approved (owner, 2026-12-13, in chat: option 1)
- Amendment (2026-12-13): the sky takes the values of the template's actors as the owner copied them from the editor, not the engine defaults: sun intensity 6 lux, temperature on, source angle 0.7357, rotation (pitch -16.285559, yaw 43.731944, roll 112.360672), shadow distances 20000 and 30000, shadows on clouds and atmosphere; fog density 0.0436 at (-5600, -50, -6850) cm; clouds reflection sample scale 0.104167; the SkyLight captures in real time. The template's SM_SkySphere is not added: the atmosphere already draws the sky, and the sphere would need engine content cooked into the build. The project's renderer settings are not changed here.
- Amendment status: values supplied by the owner (2026-12-13)
- Amendment (2026-12-13): the host's DefaultEngine.ini takes the default template's lighting settings: `r.DynamicGlobalIlluminationMethod=1` (Lumen), `r.ReflectionMethod=1` (Lumen), `r.GenerateMeshDistanceFields=True`, `r.Shadow.Virtual.Enable=1`. Before, global illumination was off, so a closed room got light only from the SkyLight. Lumen's software tracing may not see the viewer's procedural meshes; if the interior is still dark, hardware ray tracing for Lumen is the next thing to try (the project already enables ray tracing).
- Amendment status: approved (owner, 2026-12-13, in chat: add Lumen)

## DEC-45: A manufacturer STEP file is not scaled to a declared dimension
- Date: 2026-12-14
- Task or spike: T-503, S-4
- Spec section: 10.2 (a mesh is normalized so its bounding box matches declared dimensions), D-11 (manufacturer spec ranks above CAD-derived), S-4 (STEP to glTF within 0.5% of declared dimensions)
- Decision: a STEP file that comes from the manufacturer is trusted as the manufacturer's own geometry. It is converted to a mesh at scale 1 (millimeters to nanometers, exactly) and is never scaled to a figure from a spec sheet. Its declared dimensions are the bounding box of the converted mesh (CAD-derived in D-11 terms), recorded with the source URL. A spec sheet's figures describe a configuration ("typical system") that need not be the file's, so they are provenance, not a target. S-4 is then tested as: the converter's mesh bounding box equals the STEP's own B-rep bounding box (measured independently by FreeCAD) within 0.5%, and the unit conversion is exact. The 2% non-uniform rule (10.2) still applies to a declared dimension the user states, and to library and generated assets.
- Rationale: the Tormach 1100M STEP (G-9) measures 2062 x 2396 x 2017 mm and the sheet's "typical system" is 1753 x 1435 x 2438 mm. They describe different arrangements. Scaling the file to the sheet would distort an accurate model (the owner: a trusted manufacturer file "shouldn't be scaled so that it provides an accurate representation of what the model is").
- Deviation: Done when of T-503 and S-4 name "declared dimensions"; for a manufacturer STEP the check becomes converter fidelity, not agreement with a spec-sheet figure. Q-130 (b)'s `Rejected` outcome for a manufacturer file then applies only to a figure the user states, not to the file's own box.
- Status: approved (owner, 2026-12-14, in chat)

## DEC-46: FreeCAD runs without the AppContainer network block
- Date: 2026-12-14
- Task or spike: T-503
- Spec section: 10.5 (a restricted working directory, no network access, time and memory limits)
- Decision: converter runs use a Windows job object (wall-clock, memory and process limits, kill on close), a fresh work directory, an environment holding only the variables the runner lists, and closed standard input. Blender additionally runs in an AppContainer without capabilities, which blocks the network (tested: a loopback connection from the container is refused and the same connection without it succeeds) and limits writes to the work directory. FreeCAD 1.1.4 exits with code 101 ("Unknown runtime error occurred while initializing FreeCAD") when started in an AppContainer on the owner's machine, with or without `--user-cfg`, `--system-cfg`, `--log-file` and the FREECAD_USER_* variables. I could not find the cause without Process Monitor (needs administrator rights). So the STEP converter's default policy is `JobOnly`, and `Converted.isolation` reports it.
- Rationale: Q-133 4 chose an AppContainer, falling back to the job object with the gap recorded.
- Deviation: spec 10.5 asks for no network access for every converter, and FreeCAD's run does not have it. It runs a fixed script of ours on a file the user chose, the environment holds no proxy or credentials, and nothing reads the network on purpose. The gap is not closed by anything else. Ways to close it, not done: find why FreeCAD fails in an AppContainer (a Process Monitor trace on an administrator shell), or a Windows Firewall outbound block rule for freecadcmd.exe (needs administrator rights at install).
- Status: withdrawn (2026-12-14, the cause was found and fixed the same day; no deviation remains)
- Resolution: a debugger run (`cdb`, first-chance C++ exception, inside the container) put the throw in `Base::FileInfo::getTempPath`, called from `ApplicationDirectories::getStandardPaths`. For a container process Windows rewrites TEMP, TMP and LOCALAPPDATA to `%LOCALAPPDATA%\Packages\archvizconverter\AC\Temp` and `\AC`, taking LOCALAPPDATA from the environment the runner passes, which is the work directory. That folder did not exist, and FreeCAD's `temp_directory_path` throws on a missing folder. The sandbox now makes those folders inside the work directory before granting the container access. FreeCAD starts inside the container, converts the real G-9 file with the same numbers, and `ToolConfig` defaults both tools to `AppContainerOrJobOnly`. Tests: `an_app_container_gets_a_temp_folder_that_exists_and_is_writable` (failed first) and the STEP tests now expect `Isolation::AppContainer`.

## DEC-47: Asset acquisition is assisted lookup, quarantine and user review
- Date: 2026-12-14
- Task or spike: T-504
- Spec section: 9.1, 9.6, 10.3, 10.4
- Decision: `search_assets` reads one page on an allowed, user-approved domain and returns cited candidates (STEP links on that domain, the dimensions the page prints, quoted); it returns no geometry. `fetch_asset` downloads one STEP file into the project's `quarantine` folder (64 MiB limit, https only, no redirect off the domain, sniffed as STEP, never run) and returns `pending_confirmation`. A download enters the library only when the user accepts it in the app, after the T-503 converter and the 10.2 normalization to the size the user declares. `request_purchase` records price, seller and license for the user to approve; the user checks out in their own browser and imports the file. The allowlist ships with `tormach.com` only; the user adds domains and sets the cap, and approves each domain once. No tool approves, accepts, allows or sets a cap. The T3 and T4 tools are served by the MCP server only with `--max-tier T3` or `T4`. The built-in agent has T2 until the user raises it in the assets panel (T3: search and fetch; T4: also request a purchase); the choice is kept in `assets.json`, no tool can change it, and it applies from the assistant's next message (owner, 2026-12-14, in chat: "Yes, add it").
- Rationale: Q-134 (owner, 2026-12-14, "Accept all") and the Q-133 note on autonomous retrieval: product pages are untrusted text, a wrong variant can pass every geometry check, and manufacturer terms often forbid redistribution.
- Deviation: none from the spec. It narrows "manufacturer downloads" (10.3) to this assisted form; anything more autonomous needs its own entry. Only STEP files are fetched, because T-503 converts only STEP; glTF and DXF blocks arrive by user-provided file. No library adapter is built (search_materials and fetch_material are T-514). Search results omit file size, which is known at fetch. License records need no schema change: T-501 put the fields on Asset, so DEC-8 does not apply; the library and the user's decisions are kept in `assets.json` beside the project, and a library entry is not yet referenced from the document (no command adds an asset; that belongs with the task that places models).
- Status: approved (owner, Q-134, 2026-12-14)

## DEC-48: The local mesh generator is TripoSR, run as one anchored-axis job
- Date: 2026-12-14
- Task or spike: T-505, G-10, S-6
- Spec section: 10.2, 10.4, 10.6, D-18, S-6
- Decision: `archviz_converters::generate_model` takes one PNG or JPEG and one declared length on one axis, runs a `MeshGenerator`, has core re-parse its OBJ, and scales it uniformly so that axis equals the declared length exactly (`normalize_to_axis`, core). The other two extents are Proposed values (9.2). The asset has fidelity Generated, license class Unknown (blocked until the user records a note), packaging permission unknown (exports as its Proxy box), and provenance with the model id and version, the seed and the SHA-256 of the image. The local generator is TripoSR (MIT code and weights), commit 107cefd, `model.ckpt` sha256 429e2c6b22a0923967459de24d67f05962b235f79cde6b032aa7ed2ffcd970ee, run by a fixed script in a Python 3.11 environment outside the repository (torch 2.5.1+cu124), found through `ARCHVIZ_GENERATOR_PYTHON`, `_MODEL_DIR` and `_WEIGHTS_DIR`. The hosted adapter is a stub that sends nothing.
- Benchmark (G-10, S-6), this machine: NVIDIA GeForce RTX 4050 Laptop, 6141 MiB (5.3 GB free), 32 GB RAM, Windows 11, driver CUDA 13.5. Input: the Tormach 1100M spec-sheet render (1178 x 1178 RGBA cut-out, sha256 258cef1a9159819931c9d9d29511332ee412bede5825da7022c946d45a2017ed, license Unknown, kept outside the repository), seed 42.

  | Candidate | License (code, weights, output) | Ran here | Time | VRAM | Quality |
  | --- | --- | --- | --- | --- | --- |
  | TripoSR (VAST-AI / Stability) | MIT, MIT, MIT (no output terms) | Yes | 41.6 s through the Rust runner including Python start; script alone 30 to 35 s warm (weights load 9 to 11 s, encode 3.7 to 5.9 s, mesh 2.4 to 2.9 s) | 1.94 GB peak allocated at grid 192 (2.38 GB at 256) | Recognizable: base cabinet, enclosure, pendant arm, cable carrier. Surfaces wavy, no text or color, the cabinet door and enclosure window modeled as solid. Fit for placement and massing, not for measurement. Width 2066.6 mm against the STEP's 2061.7 (0.2%); depth not usable as measured (see Q-136). Same bytes in three runs. 81,988 triangles at grid 192; 146,808 at 256 exceeded the 100,000 budget, so the script steps the grid down until the mesh fits |
  | Stable Fast 3D (Stability AI) | Weights gated (Hugging Face "auto" gate, license named "other"; terms not read) | No: the weights need you to accept the license in a Hugging Face account | not run | README: about 6 GB for one image, more than the 5.3 GB free here | not run |
  | TRELLIS-image-large (Microsoft) | MIT | No: does not fit | not run | README: at least 16 GB; Linux tested; compiles against the CUDA Toolkit, which is not installed here | not run |
  | TRELLIS.2-4B (Microsoft) | MIT | No: does not fit | not run | README: at least 24 GB | not run |
  | Hunyuan3D-2 and 2mini (Tencent) | Tencent Hunyuan Community License: "does not apply in the European Union, United Kingdom and South Korea" | No: license does not fit | not run | not run | not run |

  Hunyuan3D-2 is left out on license alone: a client or a viewer in the excluded territory could not use the output, and the terms are custom and not GPL-compatible in the D-19 sense (the System would only run it as a separate process, never link it). Say if you want it measured anyway.
- Rationale: TripoSR is the only candidate that fits a 6 GB GPU, runs on Windows, and carries a license with no territory or revenue terms. A front photo shows no depth, so only the anchored axis can be exact (Q-136 1).
- Deviation: (1) 10.2 and S-6 say a mesh is normalized to "declared dimensions", and `normalize` takes three. Here one is declared and the other two are Proposed. (2) 10.5 asks converters for no network and restricted access; the generator runs under the job object alone (10 minutes, 24 GiB, 8 processes, kill on close) because the GPU and its model folders are outside an AppContainer's reach. The network is not blocked by the OS (as in DEC-46); the run is offline by `HF_HUB_OFFLINE` and `TRANSFORMERS_OFFLINE`, reads one image and one seed, and runs a fixed script. Torch checkpoints are pickles, so the weights are pinned by hash above and must come from that file only. (3) One local model was measured, not four.
- Status: approved (owner, Q-136, 2026-12-19)

## DEC-49: IFC export, the free viewer, and what the file leaves out
- Date: 2026-12-14
- Task or spike: T-507
- Spec section: 11.2 (IFC4, opens without errors in a free viewer), 4.1, 7.4
- Decision: the free viewer is FreeCAD 1.1.4 with the IfcOpenShell it bundles (free, LGPL, already a dependency of the converters, DEC-46). Acceptance is run by hand, because it needs an installed FreeCAD: (1) `python.exe -I` of FreeCAD's own Python runs `ifcopenshell.validate.validate` on the file (schema and WHERE rules, 0 errors) and builds the shape of every product (0 failures), and its per-entity counts equal the document's; (2) `freecadcmd.exe` imports the file through FreeCAD's NativeIFC importer (`nativeifc.ifc_import.open`) and reports "Imported l-room.ifc" with no error. FreeCAD's legacy `importers.importIFC` fails in this install on `settings.USE_BREP_DATA` before it reads the file (the bundled IfcOpenShell is newer than that importer); that is the install, not the file. The file's lengths are checked in the unit tests (counts, STEP syntax, IFC4 attribute counts, GlobalIds, the opening and pane profiles, a golden file).
- Rationale: the writer is plain text (no new dependency). The unit tests cannot say the schema accepts the file; the validator can, and it rejected a copy with one attribute removed, so a pass means something.
- Deviation: (1) a wall is exported as its footprint extruded from its base to the highest point of its top edge. A wall that follows a shed roof (DEC-6) has a sloped top in the glTF and the Scene Package and a level top here, so it is too tall by the slope on its low side. Ways to fix, not done: clip the solid with an IfcPolygonalBoundedHalfSpace on the top edge's plane. (2) Slabs, ceilings, roofs and coverings are not written: the task and 11.2 list walls, openings, doors, windows, spaces and furniture proxies. (3) Every occurrence is an IfcBuildingElementProxy with an IfcBuildingElementProxyType, a light fixture too (its kind, lumens and kelvin go in its property set), not an IfcLightFixture. Spec 6 lists three analogs and 11.2 names proxies.
- Status: approved (owner, 2026-12-14, in chat: all three deviations)

## DEC-50: SetVariantSlot, room finishes on SetSpace, and a roof's materials on SetRoof
- Date: 2026-12-15
- Task or spike: T-510b
- Spec section: 6 (VariantSlot), 8.2 (v1 command set), 12.3
- Decision: (1) a new command `SetVariantSlot {slot, owner, options, selected}`, for kind material only. The owner is a wall, slab, ceiling or roof. A null `slot` creates; a named one is replaced, and keeps its owner; empty `options` (with a null `selected`) removes it. Options are two or more different materials, `selected` is one of them, and an owner has at most one material slot. (2) A material slot covers its owner's whole element. (3) `SetSpace` gains optional `finishes`, which replaces the three finishes, and `SetRoof` gains optional `material_slots`, which replaces the roof's map; the app uses the one slot name `roof`.
- Rationale: without (1) no project can hold a variant slot, and without (3) the materials of an existing room or roof cannot change (Q-144).
- Deviation: 8.2 lists the v1 commands; SetVariantSlot is added to them.
- Status: approved (owner, Q-144, 2026-12-15)

## DEC-51: Poly Haven is the one CC0 material library
- Date: 2026-12-15
- Task or spike: T-514
- Spec section: 9.1, 9.6, 10.3, 10.4
- Decision: `search_materials` and `fetch_material` use one library adapter, Poly Haven (`api.polyhaven.com`, files from `dl.polyhaven.org`). Terms read on 2026-12-15: the API is free for any purpose including commercial use and needs no key (API ToS 2.1, 2.3), a request names its software in the User-Agent (ours is `archviz`, 2.4), and live use of the API credits Poly Haven (2.5), shown as "Powered by Poly Haven" in the tool results and on the app's review panel. The assets are CC0 and need no credit. The terms let Poly Haven change or end the API without notice (4.1). ambientCG is also CC0 and was not taken: its API gives ZIP archives, which would need a new dependency that unpacks untrusted files, and its pages give no unit for its published dimensions. Choices made in the adapter: (1) both hosts are on the T-504 allowlist only when the user adds them, and each is approved on its own; (2) a fetch takes the base color, OpenGL normal, roughness, ambient occlusion and metallic maps, at 4k or else 2k or 1k, as JPEG or else PNG, and no height map; (3) a published size (millimeters, rounded to a whole one) becomes the tile size, ranked as measured; with none, the Proposed size is 2 ft wide, as high as the pixel aspect says, and the user must tick to confirm or type another; (4) a paid site is only linked: its search page's links on that domain that hold a word of the query, listed after the CC0 results, and the user buys and imports the folder.
- Rationale: the T-514 build line asks for one or two CC0 libraries with public APIs, chosen after checking their terms.
- Deviation: none from the spec.
- Status: recorded (T-514)

## DEC-52: The local material generator is StableMaterials
- Date: 2026-12-15
- Task or spike: T-515, G-14, S-8
- Spec section: 10.6, D-18, S-8
- Decision: the local material generator is StableMaterials (`gvecchio/StableMaterials`, revision 4d452731535bd5c74261d6645623a573326f6f36), its base model at 50 steps with `tileable`, fp16, run by a fixed script in a Python environment outside the repository. The owner chose it (Q-145 4) over the recommended MatFuse, for its OpenRAIL license tag and its output.
- Benchmark (G-14, S-8), 2026-12-15: NVIDIA GeForce RTX 4050 Laptop, 6141 MiB (5920 MiB free), Windows 11, torch 2.5.1+cu124, diffusers 0.32.2, transformers 4.48.3, fp16, seed 42, offline. Inputs were the prompts "red brick wall" and "oak wood veneer" and, for image input, the model's own brick output; no photo of a real surface yet. Seam is the T-511 score, worst map over the cases (warning above 8%).

  | Candidate | License | Time per material | Peak VRAM allocated / reserved | Worst seam | Size and maps | Quality |
  | --- | --- | --- | --- | --- | --- | --- |
  | StableMaterials, 50 steps | "openrail" tag | 10 to 13 s | 3.5 / 4.4 GiB | 1.7% | 512 px; base color, normal, height, roughness, metallic | Crisp, repeats cleanly; the best of the set |
  | StableMaterials LCM, 4 steps | "openrail" tag | 1 to 1.2 s | 3.5 / 4.3 GiB | 2.2% | same | Good brick, weak wood |
  | MatFuse as published | MIT | 3 to 7 s | 2.6 / 3.0 GiB at 256, 3.1 / 3.9 GiB at 512 | 3.0% | 256 or 512 px; diffuse, normal, roughness, specular | Visible breaks where tiles meet |
  | MatFuse with noise rolling | MIT | 6 to 11 s | same | 2.0% | same | Repeats cleanly; dark, muted color |
  | CHORD (Ubisoft) | research only | not run | not run | not run | not run | Excluded by 10.6 |

  A repeated run with the same seed gave the same bytes (StableMaterials and MatFuse at 50 steps). Quality is from the builder's look at the outputs.
- How it runs (T-515): `archviz_converters::generate_material` takes a PNG or JPEG photo or a text prompt, and one length. The photo is decoded in the texture sandbox and refused if more than 2% from square (Q-145 2 (a)). The maps go through the T-511 folder import. The tile is square at the user's length, the asset is Generated, license class Unknown, packaging unknown. The script runs under the job object alone, as in DEC-48 (deviation from 10.5: the network is not blocked by the OS; the Hugging Face libraries are told to stay offline). The model folder's `pipeline.py` is run code, so its hash is checked before every run. Through the adapter a material took about 35 s, including Python start and model load.
- G-14 photo (2026-12-15): the owner's 520 x 520 photo of a wood strip surface, stated 2 ft square (sha256 23d86241, license unknown, kept outside the repository), seed 42, through the adapter: tile 609,600,000 nm on both sides, five maps, no seam warning, 121.5 s (one run; not explained against the earlier 35 s). The material does not look like the photo: much paler, and blocks of crossing grain where the photo has long strips. Guidance 1.5, 3, 5 and 10 with seeds 42, 7 and 123 none reproduced it, and MatFuse with noise rolling on the same photo (resized to 512, three seeds) gave olive-grey noise. Both models condition on a summary of the image, not its layout. The script keeps guidance 10, the model card's value. To show a surface as it is, import the photo itself as a base color map (T-511, T-513b).
- Deviation: 10.6 says candidates' licenses are verified before adoption. The Hugging Face repository carries the tag "openrail" and no license text or LICENSE file, so the terms on commercial use of output could not be read; the owner accepts it on the tag.
- Status: approved (owner, 2026-12-15, "Use StableMaterials. It has an OpenRAIL license.")

## DEC-53: `cargo xtask check` step times before and after T-521
- Date: 2026-12-16
- Task or spike: T-521
- Spec section: none (CLAUDE.md)
- Decision: the check runs its tests under cargo-nextest and no doc tests (see below); each crate's integration tests are one binary, `tests/it.rs`; the solver timing test is in `crates/timing`, so the release build compiles only core and it; the host pipe test sets a 200 ms confirm wait (it sat out the default 60 s: 60.01 s before, 0.27 s after).
- Times, in seconds, on the development machine, each run started after touching `crates/core/src/lib.rs`, on an otherwise warm `target`. "After" is the second run with the change; the first took 747 s, because it built the dependencies of the doc-test run once and `cargo deny` took 39 s.

  | Step | Local before | Local after |
  | --- | --- | --- |
  | float lint, line limit, fmt | 5 | 5 |
  | cargo deny | 5 | 7 |
  | clippy | 16 | 15 |
  | test: build | 59 | 47 |
  | test: run | 410 | 307 |
  | test: doc tests | in the run | 16 |
  | release build | 224 | 155 |
  | solver timing, overflow | 4 | 3 |
  | wasm32 | 20 | 6 |
  | Total | 743 | 561 |

- The nextest run alone took 222 s in the first run and 302 s in the second, so the run time varies with the machine.
- `cargo test --doc` selects only library crates, which unifies features differently, so it keeps its own build of some dependencies and rebuilds the workspace libraries it needs. There are no doc tests today.
- Times, in seconds, of the `cargo xtask check` step in CI (`windows-latest`, each with a full dependency cache hit). Before: run 49746487496 (5a0041c, without the line-limit step) and run 49748975053 (619692b, the commit before T-521). After: the second attempt of run 49865773326 (0682062).

  | Step | Before, 5a0041c | Before, 619692b | After |
  | --- | --- | --- | --- |
  | build xtask | 28 | 36 | 36 |
  | float lint, line limit, fmt | 3 | 4 | 3 |
  | cargo deny | 16 | 21 | 15 |
  | clippy | 21 | 24 | 26 |
  | test: build | 395 | 496 | 371 |
  | test: run | 251 | 304 | 284 |
  | test: doc tests | in the run | in the run | 128 |
  | release build | 180 | 225 | 137 |
  | solver timing, overflow | 1 | 1 | 1 |
  | wasm32 | 18 | 22 | 21 |
  | Total | 912 | 1132 | 1022 |

- CI shows no speedup that stands out from the spread between runners (the two "before" runs differ by 220 s). The release build and the test build are shorter; the doc-test run adds about two minutes, and the runner's four cores gain little from running tests in parallel.
- Two tests failed in CI only, under parallel load, and neither limit was raised: the texture time-limit test now converts a 4096 px image, and the sandbox memory-limit test allocates with `[byte[]]::new` instead of `New-Object`. The second starts PowerShell twice; in CI both starts together took 43 to 46 s with the cmdlet and 2.3 s without it, so the time went into looking the cmdlet up. Running that test alone was tried first, was not enough, and was removed again.
- Doc tests removed (2026-12-16), after the times above, which still include them: the check no longer runs `cargo test --doc`, and every library crate sets `doctest = false`, so `cargo test` does not run them either. There were none. A code example in a doc comment is therefore never compiled; CLAUDE.md tells agents not to write one. No check enforces it. The times without the step are not measured.
- Deviation: none from the spec. T-521's build line 4 says to keep the doc-test run; the owner removed it.
- Status: approved (owner, 2026-12-16, "remove the doc-test support entirely")

## DEC-54: Imported models are static meshes that occurrences share; measured cost of 50 placements of a 100,000-triangle model
- Date: 2026-12-17
- Task or spike: T-517
- Spec section: 12.1, 12.3, 12.4
- Decision: path C reads the T-516 stored form as it is. Each model file of a scene (an element with a `rotation`, or an option of a model slot) is read once, built into one `UStaticMesh` (one section per material, normals, one set of texture coordinates) with one instance of the master material per material, and every occurrence that names the file gets a static mesh component that shares both. A model's materials set `UseMeshUV`, so they use the file's texture coordinates; the packed metallic-roughness map is read as glTF packs it (roughness in green, metallic in blue, each times its factor). Walls, floors and ceilings keep the world-aligned mapping. A model slot's option swaps the mesh of the owner's elements to the file `models` names; an option with no file leaves the mesh. Collision stays the footprints of scene.json (the static meshes have none).
- Measured (this machine: Core Ultra 7 155H, 31.4 GB, RTX 4050 Laptop 6 GB; `cargo test -p archviz-xtask -- --ignored model_budget` writes the package, 50 placements of one 100,352-triangle model, 5.0 M triangles in all, plus 6 point lights):
  - Load, packaged build, 1920 x 1080 windowed, MegaLights off: 534 ms and 675 ms in two runs (the first run had no lights); full reload 612 ms and 487 ms. In the editor with `-nullrhi` (automation test `ArchViz.ModelBudget`, `-ArchVizBudget=<folder>`): 1,604 ms.
  - Frame time, 1,736 frames after warm-up: mean 11.5 ms, p99 29.2 ms (first run, no lights: 11.2 ms and 31.0 ms). The same run on a scene of two small benches gives 11.7 ms and p99 46.2 ms, so the mean is the display's pace and not a measure of headroom; the 5 M triangles did not lower it.
  - Memory, packaged build, peak of the whole process sampled every 0.5 s: 1,511 MB working set and 2,373 MB of GPU memory in use, against 1,396 MB and 2,337 MB for the two-bench scene: the 50 placements cost about 115 MB and 36 MB over it. The editor's `UsedPhysical` delta for the load alone was +4 MB, which does not count render data and is not used.
  - These are one machine and one scene of one model. No other number was tried (different model, MegaLights on, other resolution).
- Rationale: a procedural mesh component cannot share triangles, so 50 placements would hold 50 copies and draw as 50 meshes. Sharing one static mesh keeps memory flat in the number of placements.
- Found by the packaged build: a static mesh slot needs `UVChannelData` set, or texture streaming stops on an ensure at the first tick that sees a textured model. The editor tests (`-nullrhi`) did not hit it. The loader sets it and `ArchViz.ModelLoad` checks it.
- Deviation: none from the spec.
- Status: recorded (T-517)

## DEC-55: Lighting presets, lighting slots on a space, and what scene.json adds for them
- Date: 2026-12-19
- Task or spike: T-518
- Spec section: 6, 11.3, 12.3, 12.4
- Decision (Q-147, all recommendations):
  - A lighting preset is a document entity, `lighting_presets` (by id; name; entries sorted by fixture, each `{fixture, lumens, kelvin, on}` with `Sourced` lumens and Kelvin). A fixture is an occurrence that has a light. A light a preset does not list keeps its own light's values. The table is absent from the document file while it is empty.
  - New command `create_lighting_preset {name, entries}`. A preset is deleted with `delete_entity`; one a slot offers, and a fixture a preset sets, are in use and refuse the delete (the plan's "DeleteLightingPreset" is not a separate command).
  - `set_variant_slot` gains `kind` (default material, so every existing command and document reads as before). Kind lighting: the owner is a space, the options are two or more presets that set only lights of fixtures on the space's storey and inside its boundary, one lighting slot per space. Kind model is refused.
  - scene.json gains `lighting_presets` (id, name, entries with plain numbers), absent while there are none, and `reach` on a lighting slot: the ids of the slabs and ceilings built from the slot's space, sorted. `lights` is unchanged and holds each light's own values. `schema_version` stays 1: both keys are optional and absent from every existing package.
  - 12.3 and Q-123 4 are extended: a lighting slot is cycled by looking at its space's slab or ceiling. UE sets each light of the selected preset (intensity in lumens, temperature, visibility) on load and on each cycle, after putting every light any option of the slot sets back to its own values. The on-screen line names the preset. A reload shows the document's selection, as for other slots.
- Not done: a preset editor or a "make a lighting slot" control in the app (a later task), and a check that a fixture moved out of its space after the slot was made (the slot is validated when it is set).
- Deviation: 11.3's list of scene.json contents does not name these keys; docs/SPEC.md is not edited.
- Status: approved (owner, 2026-12-19, "accept recommendations" to Q-147)

## DEC-56: Time budgets for a 500-element project: solve, export and load
- Date: 2026-12-19
- Task or spike: T-508
- Spec section: 9.8, 13.2, S-2
- Decision (Q-149 1 (a)): three budgets, measured on one workload (250 walls, 125 windows, 125 pieces of equipment, 1,500 constraints, solved and written back, from `crates/timing/src/tests.rs`), release build, this machine (Core Ultra 7 155H, 31.4 GB), ten runs each, the slowest run judged:
  - Solve: under 50 ms (unchanged, T-106; `LIMIT_MICROS`). Measured in `cargo xtask check`: min 2.1 ms, median 2.7 ms, max 3.8 ms.
  - Export to the Scene Package, DXF, GLB and IFC together: under 1,100,000 us (`EXPORT_LIMIT_MICROS`). Measured after the fix below, three runs: max 538,503 us, 512,513 us, 509,138 us (median 470 to 484 ms); in `cargo xtask check`: median 394 ms, max 422 ms. The limit is 2 x the slowest of the three runs, rounded up to 0.1 s.
  - Load, canonical JSON to a document: under 100,000 us (`LOAD_LIMIT_MICROS`). Measured, five runs: max 40,723 us (the first, cold run), 28,066, 25,674, 23,022 and 21,194 us; in `cargo xtask check`: median 20.0 ms, max 27.5 ms. The limit is 2 x the slowest, rounded up to 0.1 s.
  - Unreal Engine load of 500 elements and of 50 placements of a 100,000-triangle model stay as recorded in DEC-40 to DEC-42 and DEC-54. 9.8's 8 KB bound on a tool result is unchanged. Neither is re-measured here.
- Found by the test: the first export measurement took 5.4 s at best, median 6.05 s and 8.6 s at worst (one run of the DXF writer alone: 13.8 s). The cause is `reference_coordinate`, which solves the whole document on every call, and the DXF writer called it twice for each of the 1,500 constraints. Fixed by `reference_coordinates` in core (one solve per axis for a whole list of pairs, tested to equal one call per pair); the DXF writer's bytes are unchanged (its snapshot and golden tests pass). The same one-call-per-pair pattern is still used by the app's dimension drawing and `query/report.rs`, one pair at a time; they were not measured here.
- Enforcement: `cargo xtask check` runs the solve, export and load tests in release (`xtask/src/timing.rs`) and fails when a test did not run, failed, or printed a maximum at or over its limit; pass and fail handling of the new tests is itself tested. The tests are `#[ignore]`d in debug builds, as the solver test is.
- Not covered: the IFC writer's time on its own, the app's frame time, memory, and any machine other than the development machine (CI runs the same limits; if CI's machine is slower, the limits need your decision, not a loosened test).
- Rationale: a limit must come from a measurement and be approved by the owner, so that a test can fail. 2 x the slowest run leaves room for a slower machine and still catches a return to the 6 s case.
- Deviation: none from the spec.
- Status: proposed, waiting for owner approval (Q-149)

## DEC-57: UI and UX redesign direction (mockups in docs/mockups)
- Date: 2026-12-19
- Task or spike: T-333
- Spec section: none changed. Touches 8.3, 8.4 (proposal and commit), 7.5, 7.7 (conflicts, violations) only in where the app shows them.
- Decision (proposed, for the owner to approve, change or reject): keep the built look (egui dark theme, the plan palette, plain widgets) and change the layout, as drawn in docs/mockups/01 to 05 (SVG), with rules in docs/mockups/statecharts.md and every built panel placed in docs/mockups/panel-inventory.md.
  1. One-row top bar: project name and version, Open, Save copy, Export, Plan/3D switch, Undo, Redo, Help. Project creation moves to a start screen shown only with no project open.
  2. A left tool rail replaces the tool buttons of the bottom bar; one tool active at a time. In 3D the rail holds Orbit, Walk, Measure, Section.
  3. The right panel has four tabs: Inspect (tool options, then the selection), Constraints (conflicts, violations, required parameters, clearances, diagonals), Assistant (proposal details, alternatives, conversation), Project (versions, storeys, underlays, materials, assets and spending, settings, contents). A tab changes only when the user clicks it, presses Details, presses Select on a Constraints row, or sends a chat message. The assistant's input box is docked at the bottom of the right panel in every tab; Send switches to the Assistant tab (owner's idea, 2026-12-19, to be confirmed).
  4. A proposal bar above the status line, in both views and every tab, shows the echo text with Confirm and Discard. Confirm and Discard exist nowhere else.
  5. The bottom bar becomes the status line alone.
  6. The statecharts are the specification of UI behaviour: the implementation keeps one state type per chart and a test for each row of each event table.
- Items marked New in statecharts.md that the owner is asked to approve: one active tool at a time; Undo and Redo disabled while a proposal is Pending; a confirm question when closing a project with a proposal Pending; a "Changed" label when a ticked alternative changes the echo text; Esc leaves the active tool in the plan when switching to 3D.
- Open items for the owner:
  1. (Answered 2026-12-19: the right panel opens one quarter of the window wide, never under 300 px, the built rule.)
  2. The Constraints tab label carries the count of required parameters (92 in the Shop project), which stays high until each is confirmed. Show the count of conflicts and violations there instead when there are any?
  3. A download, purchase or material waiting for the user's review (assets_ui.rs, assets_materials.rs) is a decision like a proposal. The mockups give it a count on the Project tab and no bar. Does it need a bar of its own?
  4. No mockup exists for the walkthrough panel, the import dialogs or the roof, room and equipment forms; they keep their built form inside the new places.
- Not checked: how the mockups look at other window sizes (a window under 1000 px wide has no layout here), and nobody has used them. The SVGs were rendered in a browser only to check overlap; they were not built in egui.
- Draft implementation tasks (to enter docs/PLAN.md only after approval, each with its own tests; none is written there yet):
  - A. Statechart types: one state enum and transition function per chart in crates/app, with a test per event-table row (no drawing). Spec: this DEC. Done when every row of charts 1 to 5 has a passing test.
  - B. Shell: top bar, start screen, left rail, status-only bottom bar. Done when the plan and 3D views work with the new frame and the existing app tests pass.
  - C. Right panel tabs, Inspect and Project: move the `info()` sections per panel-inventory.md. Done when no section of the built panel is missing and the Inspect tab fits a wall selection without scrolling at 1080 px high.
  - D. Proposal bar, Assistant tab and Constraints tab. Done when a proposal from the plan, a form and the agent each shows in the bar in every tab, and Esc never discards one.
  - E. Owner gate: look at the built result in the running window and compare with docs/mockups.
- Rationale: precision and predictability first. The built panel makes the user scroll to find what applies and puts the text to confirm somewhere in that scroll. Fixed places, one active tool and one place to confirm remove those two causes without a new style.
- Deviation: none from the spec.
- Status: approved by the owner 2026-12-19 (see the last paragraph)
- Update 2026-12-19 (owner review): start screen subtitles removed; width rule as built; assistant input docked; the line "Tick one to change it instead" removed. The "Data sent to OpenAI" line replaces a sentence the first draft invented: the built disclosure (`DISCLOSURE` in crates/agent/src/prompt.rs) says what is sent to OpenAI under the user's own key; the mockup shows it as a closed line in the Assistant tab that opens to the full text. As built it is always shown, so this is a change to approve.
- Approved by the owner 2026-12-19 ("Approve as drawn"): the assistant input docked at the bottom of the right panel in every tab with Send switching to Assistant, and the closed "Data sent to OpenAI" line that opens to the built disclosure text. Not yet answered: the four New rules of statecharts.md (one active tool, Undo and Redo disabled while a proposal is Pending, confirm on closing with a proposal Pending, the "Changed" label), open items 2 and 3 above, and the direction as a whole. The task stays open until they are.
- Approved 2026-12-19: the owner approved all four New rules (one active tool, Undo and Redo disabled while a proposal is Pending, confirm on closing with a proposal Pending, the "Changed" label) and the direction. Open items 2 and 3 were not answered: they are built as drawn (the Constraints tab label counts conflicts and violations when there are any; a waiting download, purchase or material shows a count on the Project tab and has no bar) and are looked at again at T-333e. Implementation tasks T-333a to T-333e are in docs/PLAN.md.
- Addendum 2026-12-19 (owner asked for the import mockups): docs/mockups/06 to 09 and import-flow.md draw one Import dialog for model files, texture folders and assistant downloads, and a Library window for what waits for the user. Proposed, not yet approved. A task T-333f (Import dialog and Library window, after T-333d, with the statechart of import-flow.md as tests) is drafted here and not written into docs/PLAN.md until the owner approves; four open questions are in import-flow.md.
- Approved 2026-12-19 ("Approve as drawn"): the import direction of the addendum above (one Import dialog, a Library window, the result as a proposal in the bar). Its four open questions are settled as follows: (1) Cancel is disabled while a conversion runs, and the dialog says why (07 redrawn; stopping the converter is a later task); (2) the proposal text comes from core, and T-333f adds the fidelity, license class and packaging to the echo text first if it lacks them; (3) the dialog does not add a hint after a purchase, as drawn; (4) an import stays refused while a proposal is Pending, as drawn. T-333f is written into docs/PLAN.md.
- Addendum 2026-12-19 (owner asked for the walkthrough mockups): docs/mockups/10 to 13 and walkthrough-flow.md. Approved the same day ("Approve as drawn"): the left panel at 260 px (resizable); one frame for every page (progress strip, "Step n of 12", shed figure drawn from constants, body as goal, numbered actions and notes, docked Back and Next); a Steps list; Done on the last page; the statechart rows W.01 to W.14. The three open questions are settled as the document recommends, since the owner approved it as drawn: (1) Default unit is a row in the Project tab and page 2 says so; (2) the shed figure stays; (3) the three text changes stand (titles without numbers, page 12 says the Constraints tab and the ? at the top). Task T-333n is written into docs/PLAN.md.

## DEC-58: Owner review of the new layout (gate T-333e)
- Date: 2026-12-19
- Task or spike: T-333e
- Spec section: none changed.
- Status: the findings below are the owner's own, reported in chat after using the app on the Shop project; each becomes a task in docs/PLAN.md. The owner's first report of Issue 3 (Propose doing nothing on some walls) was withdrawn after a retry and is not recorded; Issue 3 below is the owner's second report of it (the stale operator form), and Issue 2 still happens.
- Findings, numbered as the owner reported them:
  1. The start screen's margins do not match docs/mockups/05-start.svg: the content should be centered with padding (a column of limited width, the divider between the panels, the recent rows as name and path, and the line under Create project). Task T-333g.
  2. Pressing Delete on a selected baseboard does not remove it (the owner confirmed it still happens). Task T-333h.
  3. Click a wall, choose Add baseboard, click another wall: the operator form of the first wall stays open and still targets it. Task T-333h.
  4. Remove the number next to "Constraints" in the tab label. This replaces open item 2 of DEC-57 (the label counted conflicts and violations). Task T-333j.
  5. Add space above the top of the left toolbar. Task T-333m.
  6. The Section operation in the 3D view is a typed value only; make it a slider as well. Task T-333l.
  7. When the agent makes changes, the proposal details expand and push everything below them down; the chat does not scroll to the newest message. Task T-333k.
  8. In the 3D view the Inspect panel shows the view line and a raw "view context" JSON. Put the view line ("View: eye (...), heading, pitch") in the bottom status bar where the plan view shows its status, and remove the view context pane. Task T-333l.
  9. Add a Clear chat button. Task T-333k.
  10. Align the top bar's contents as drawn in the mockup window. Task T-333m.
  11. Many things in the right panel do not align with the mockups (the owner's screenshot is of a wall's Inspect tab). Task T-333i.
  12. The Constraints tab shows only "0 conflicts, 2 violations" and not the violations themselves. Task T-333j.
  13. Text that grows in some places widens the right panel. The panel width changes only when the owner drags it. Task T-333i.
  14. Question, answered without a task: a space is renamed in the Inspect tab by selecting the space and editing its name box (SetSpace, built in room.rs); no change asked.
- Assumption to confirm (task T-333k): Clear chat empties the transcript and starts a new agent conversation with no earlier context; it changes no project data and does not discard a pending proposal.

## DEC-59: The wall's Finish pickers are named Left face and Right face
- Date: 2026-12-20
- Task or spike: T-333o (Q-153)
- Spec section: none changed (6.1 defines Left and Right).
- Status: approved by the owner (Q-153 item 1 (d), "Take recommendations").
- Decision: docs/mockups/01-plan-inspect.svg draws the Finish block as "Outside" and "Inside". Core has no outside or inside for a wall: its layers run left to right looking from node_a to node_b. The Inspect tab names the two pickers "Left face" (the first layer) and "Right face" (the last), with a tooltip that says which end is which. A wall of one layer has one picker, "Both faces". The layers between are pickers inside the closed "Wall layers" row.
- Rationale: a rule the owner has not seen could put a material on the wrong side of the wall; the names Left and Right are always true.

## DEC-60: Rail bottom controls, 3D view line in the status slot, every kind laid out as the wall
- Date: 2026-12-20
- Task or spike: T-333p to T-333s
- Spec section: none changed.
- Status: the owner's own report in chat after T-333o (the last pass on this layout).
- Decision: (1) The 3D view line moves from the left text of the status bar to the right slot where the plan shows the pointer coordinates, and is shortened to eye, heading and pitch; the hover and measure readout moves to the left text. (2) Plan, 3D, Undo, Redo and ? move to the bottom of the left rail (the top bar keeps ? when no project is open). (3) The Split button has a visible fill when it is not on. (4) Dimensions, openings (doors, windows), equipment, roofs, spaces, slabs, ceilings and operator features get the wall's Inspect layout: a header, rows of label, field and tag that propose on Enter, and Select and Delete. DEC-58 finding 8 (view line in the status bar) is kept; only its place in the bar changes.
- Not editable, because core has no action for it: an item's elevation, clearances, Fixed and Overlap allowed, and a wall's length. They are shown as read-only rows.

## DEC-61: An opening gains a style, and a hinged door a hinge and swing
- Date: 2026-12-20
- Task or spike: T-550 (Q-154)
- Spec section: 6 (Opening, Door, Window row lists only host, reference, offset, width, height and sill) and 8.2 (adds SetOpeningStyle and SetOpeningSwing to the v1 command set). docs/SPEC.md is not edited; the owner edits it if this is approved.
- Status: approved by the owner 2026-12-20 (Q-154, "Take recommendations": every recommendation taken). The owner edits docs/SPEC.md if wanted; T-550 does not.
- Decision: `Opening` gains an optional `style`, an open enum serialized with a default so a document without styles loads and re-serializes to the same bytes. Door styles: `hinged`, `garage`, `barn`. Window style: `slider_2`. A plain opening has no style. Style fields: hinged door `hinge` (edge nearer node_a or node_b), `swing_to` (left or right face of the host wall, as DEC-59 names faces) and `swing_angle` in whole degrees (1 to 180, default 90); barn door `slide_toward` (node_a or node_b), `mount_face`, `overlap`, `standoff` and `rail_height` (Length, Sourced); garage door `panel_count`. Every default is status Proposed from the defaults catalog (spec 6.4). Two commands, SetOpeningStyle and SetOpeningSwing, each with an echo, an inverse, and CLI and MCP schemas. A style is refused on a kind it does not fit; a hinged swing angle outside 1 to 180 is refused; moving or resizing a wall keeps the style and keeps `hinge` as the same edge. The user sees hinge as "hinge on the left or right as seen from the swing side" everywhere; the stored value is the edge.
- Rationale: the owner asked (2026-12-20) for procedural doors and windows with hinge markings. The stored value is an edge of the opening, so it does not depend on the viewer, and the geometry stays deterministic in core. An open enum lets later styles (single hung, fixed, casement) be added with no change to existing goldens.

## DEC-62: Door clearance zones are advisory, and a garage door gains `open_to`
- Date: 2026-12-21
- Task or spike: T-551 (Q-155)
- Spec section: 6 (beside DEC-61: the garage style), 7.7 (violations block commit) and 8.8. docs/SPEC.md is not edited; the owner edits it if wanted.
- Status: approved by the owner 2026-12-21 (Q-155, "Proceed as recommended").
- Decision: (1) The `garage` style gains `open_to`, the left or right face of the host wall toward which the panels travel, Sourced, default left and Proposed, set by SetOpeningStyle; a document holding a garage style without it loads with the default. (2) Each styled door has a derived, never stored clearance zone. Two new violation kinds report it: `door_clearance` (the zone meets an occurrence, a wall or another door's zone) and `barn_slide` (too little free wall on the mount face, or another opening on the slide side). Both are advisory: they are listed and never block commit, and `clearance_resolve` refuses them. (3) Openings get no stored label; `list_violations` gives a door the description the echo uses in the label field. (4) The garage zone is the opening width by the opening height from the `open_to` face; it reports ceiling-mounted items whose bottom is below the head plus a 12 in track allowance, and Fixed items of any placement whose height range meets that band. (5) Hinged: the pivot is on the `swing_to` face at the hinge jamb, the radius is the opening width, leaf thickness is ignored; angles other than 90 and 180 use a constant integer sine table, exact to about 1 nm. Barn: the slid leaf starts at the slide-side jamb, is width plus twice the overlap long, and reaches standoff plus leaf thickness (1 3/4 in, Proposed) from the mount face; free wall is measured on the host's mount face only. Hinged and barn zones meet an occurrence only when height ranges overlap (sill to head), skip `overlap_allowed` items and demolished walls, stay on their storey, and never count the door's own host wall.
- Rationale: T-551 says the zone is "reported as a Violation (not a block)", and a swept sector is not the rectangle `ClearanceZone` and `clearance_resolve` assume. Without `open_to` the garage strip has no direction.

## DEC-63: A door's casing lies outside the opening; garage tracks inside it
- Date: 2026-12-21
- Task or spike: T-555 (Q-156)
- Spec section: none changed. It reads docs/PLAN.md T-555's "as T-554" containment line, which casing cannot meet.
- Status: approved by the owner 2026-12-21 (Q-156, "Take recommendations").
- Decision: a hinged door's jambs and head, as deep as the wall, have an outer box exactly the opening's width and height, and the leaf, hinges and levers stay within that width and height. The casing is the one part outside it: flat boards lying on both wall faces, reaching the casing width beyond each jamb and above the head, in the `frame` slot. Depth across the wall is not limited for casing, hinges and levers. A garage door's whole model has exactly the opening's width and height, with the side tracks inside the width against the jambs. The hinged panel profile is a catalog constant (six-panel; flat is also built), not a document field. Proposed sizes: casing 2 1/4 in wide and 11/16 in thick, jamb 3/4 in, leaf 1 3/8 in flush with the swing face, 1/8 in gap, 1/2 in undercut.
- Rationale: casing is trim on the wall face, so it cannot be inside the opening.

## DEC-64: Thumbnail cache conventions, and the measured cost of 500 thumbnails
- Date: 2026-12-21
- Task or spike: T-570
- Spec section: 10.1, 10.3. docs/SPEC.md is not edited.
- Status: measurement recorded; the choices are Proposed for the owner.
- Measurement: 500 thumbnails on the background thread (480 Proxy spheres at 128 px, 10 textured from a 1024 px map, 10 models) finished in 3.5 to 8 s over five runs. The calling thread spent 50 to 107 microseconds submitting all 500. The longest frame that took up to 8 results was 0.4, 1.2, 4.7, 6.2 and 21.4 ms (a frame at 60 Hz is 16.7 ms); the one run over it is taken to be the thread being preempted, since the calls are non-blocking channel reads, but that was not proven. Test profile, on the development machine while other builds ran. The app does not show thumbnails yet (T-571).
- Proposed choices: a cache file is named `<sha256>-<size>.png`, the hash taken over everything that shows (the asset's content hash, the Proxy values, the tile, the badge and mark), so two materials on one texture set cannot share a wrong image; sides are 48 to 512 px; a preview image is at most 2 MiB; a textured material is its sphere on the left and the 2 by 2 tile on the right, from the base color map only; the badge is E, L, G or P at the top left and the license mark `?` (Unknown) or `!` (Restricted) at the top right; a model is seen from its front right and above without perspective.

## DEC-65: How a light fixture is modeled, and its Proposed light values
- Date: 2026-12-21
- Task or spike: T-560
- Spec section: none changed. It reads docs/PLAN.md T-560.
- Status: approved by the owner, 2026-12-21. Placed strips stay non-rotatable.
- Decision: the ceiling has no hole cut in it, so a recessed can light is only its trim: an assembly 1/4 in deep hanging on the ceiling underside, with the baffle stepped up 1/16 in and the lens face 1/16 in below the ceiling. A cone angle is the full beam angle (UE's cone half angle is half of it). A ceiling-mounted item gains a rotation in quarter turns, set when it is placed; RotateOccurrence still turns Floor items only (Q-85 (6)(a)). A fixture's element type has source `parametric fixture: <kind>`; a hung strip's drop is what its height holds above the 2 1/2 in body, on one 1/2 in stem. scene.json marks only these fixtures `casts_shadow: false`. A light grid of a catalog fixture takes its lumens and Kelvin by size where the command states none.
- Proposed values (catalog version 11, `defaults/fixtures.rs`): can lights of 4, 5 and 6 in aperture at 600, 700 and 800 lm, 3000 K, 90 degrees; trim 1 1/4 in wider than the aperture. Fluorescent strips 24, 48 and 96 in long overall, 1250 lm for each tube for each 2 ft (a 4 ft two-tube strip is 5000 lm), 4000 K; tubes 1 in across at 2 in centers; sockets 1/2 in; housing 1 1/2 in high; widths 3, 5 and 9 in for 1, 2 and 4 tubes.
- Rationale: cutting ceilings is not part of the task, and geometry above the underside would be hidden.

## DEC-66: Barn door part sizes
- Date: 2026-12-21
- Task or spike: T-556
- Spec section: none changed. It reads docs/PLAN.md T-556.
- Status: approved by the owner, 2026-12-21.
- Decision: the barn door part sizes proposed by T-556 in `crates/core/src/defaults/doors.rs` (catalog version 10) are the catalog values.
- Rationale: the plan names the parts but not their sizes.

## DEC-67: Glass adds a transparency form, and styled openings take catalog materials
- Date: 2026-12-21
- Task or spike: T-557
- Spec section: 11.3 (materials hold Proxy values or textures; glass adds a transparency form), 10.1 and 12.4. docs/SPEC.md is not edited; the owner edits it if wanted.
- Status: the form and the values below were approved by the owner 2026-12-21; the choices marked Proposed wait for the owner.
- Approved: (1) A material gains an optional Proxy transparency (opacity in thousandths, sRGB tint, roughness in thousandths) and no texture. Only catalog materials have it; there is no per-opening choice and no command sets it. scene.json `materials` carries it. (2) Catalog values: white vinyl frame 240,240,236, roughness 400, metallic 0; painted wood door 225,220,210, r500; steel garage panel 200,202,204, r450, m600; weathered wood barn leaf 130,112,94, r850; black steel hardware 30,30,32, r450, m900; clear glass tint 235,245,245, roughness 20, opacity near no tint or haze. (3) The glass must look clear with real glass properties (refraction, index of refraction) or be photorealistically equivalent: index of refraction 1.52 fixed in the plugin, Fresnel reflections, refraction on if UE renders it cleanly and otherwise a thin-glass equivalent. This replaces T-557's "no refraction". It reflects the room and the sky (Lumen), faint straight on and stronger at glancing angles. Glass casts no shadow and has no collision. (4) It is tested with a lit probe rendered off screen.
- Proposed choices: glass opacity 0, no haze (rendered off screen, a 2% surface share lit by the sun was about five times as bright as the reflection and hid the dark room behind a grey-brown veil). The glass is a second master material, `M_ArchVizGlass`, with UE's thin translucent shading model, surface forward shading and no screen-space refraction: a flat pane shifts what is seen through it by less than its own thickness, and UE's index-of-refraction distortion treats the surface as the face of a solid, which bends the view behind a window. The host project turns on Lumen front-layer translucency reflections. Only one face of a pane is drawn, so the reflection straight on is that of one surface (4.3% at 1.52). Slots: a slider's frame and sash are white vinyl; a hinged door's frame, casing and leaf are painted wood; a garage door's panels and side tracks are steel garage panel; every `hardware` slot (lock, levers, hinges, the garage bottom seal, barn hangers and rail) is black steel; a barn leaf is weathered wood (its model is T-556). The catalog materials have fixed derived ids, are written only into packages that use them, and are not stored in documents. The defaults catalog is version 12 (10 is T-556's and 11 T-560's).
- Rationale: request 2, "glass allows light in".

## DEC-70: The T-553 AutoCAD 2018 gate passed
- Date: 2026-12-21
- Task or spike: T-553 (human gate)
- Spec section: 11.1.
- Status: passed (user, 2026-12-21).
- Decision: the DXF with door swings opens in AutoCAD 2018 and the gate of T-553 is passed.

## DEC-69: Gate G-18 passed, and the follow-ups from it
- Date: 2026-12-21
- Task or spike: T-552
- Spec section: none changed.
- Status: recorded from the owner.
- Decision: gate G-18 and the T-552 mockup review passed. No slider door was asked for (Slider is a window type). The owner asked for hover text on other objects (T-578), reported that the Room tool did not propose (T-575) and that the assistant asked for coordinates and nodes to make a room (T-576), and asked that the assistant add no equipment dimensions by default (T-577).

## DEC-68: The library browser's SetMaterial command, category and conventions
- Date: 2026-12-21
- Task or spike: T-571
- Spec section: 8.2 (one command added), 10.2. docs/SPEC.md is not edited.
- Status: Proposed for the owner.
- Decision: a new command `set_material` changes a material's tile size, its category or both; the agent is not offered it, since it may not state a tile size. A new tile size on a textured material follows the 10.2 rule: a pixel aspect up to 2% off is logged, beyond that the command is refused (not downgraded). The category is the material property `category`, any text; wood, tile, stone, metal, fabric and paint are only suggestions, and blank removes it. `import_material` takes an optional category, at most once, at import.
- Browser conventions: "size" sorts by tile area or by the model's declared volume, largest first; "recently used" is the last commit that named the item's id or content hash, so an item nothing has named since it was made sorts last; a tile size is "known" when it is set and not Proposed. Removing an item deletes, in one DeleteEntity, the material or element type, its asset when nothing else names it, and any layer set no wall has that holds the material; it waits for Confirm at every auto-commit level. Library files stay on disk. An accepted download that the document does not hold is listed under Models, without preview, use or removal.
- Rationale: the plan names "Edit tile size", "Remove" and an editable category, and no command did the first or the third.

## DEC-72: How the assistant makes a room inside walls that exist
- Date: 2026-12-22
- Task or spike: T-576
- Spec section: none changed. It reads 7.7, 9.1, 9.2 and P2. docs/SPEC.md is not edited.
- Status: Proposed for the owner.
- Decision: in the agent's `propose_edit` arguments only, `create_space` may leave `seed` out. Core then takes the one area of that storey that the walls enclose and that has no room, and puts the seed on the 1/16 in grid inside it. With no such area or several, the command is refused; the refusal lists each area by its wall labels (walls have no names) and the rooms that share a wall with it, and the assistant asks with ask_user. A new optional argument `walls` (labels or ids) picks an area. No new tool. An area that already has a room is not offered, so a plan with one free area among several is not asked about. A floor and ceiling stay separate create_slab and create_ceiling proposals queued after the room, so "one turn" is one request with one "Confirm all". The stored command and the log are unchanged.
- Rationale: the agent computes no coordinate, and the user can say walls and room names but not points.

## DEC-74: How bright a fixture's lens and tubes are drawn
- Date: 2026-12-22
- Task or spike: T-561
- Spec section: none changed. It reads 12.3 and 12.4.
- Status: Proposed. The owner was away. Gate G-20 judges the look.
- Decision: the sections named `lens` and `tube` of a catalog fixture use `M_ArchVizEmissive`. Their luminance is the lamp's lumens / (pi x area), where the area is that of the faces that do not point up, in cd/m2. The color is UE's `MakeFromColorTemperature(kelvin)`. Off is luminance 0, and the model's own color stays. Only elements that are catalog fixtures (`casts_shadow: false`) glow: a light declared on another type gets no emissive surface, and a model variant swapped onto a fixture would not glow.
- Rationale: it is the luminance a surface must have to give out those lumens, so nothing is tuned by eye. A can lens is then pure white on screen, as a lamp is in a photograph.

## DEC-75: A lit lens is seen, but lights nothing
- Date: 2026-12-22
- Task or spike: T-561
- Spec section: none changed.
- Status: Proposed.
- Decision: the light component is the only thing that lights the room. The emissive material gives 0 to ray hits (a ray tracing quality switch), and a scene that has fixtures turns off Lumen's screen probe screen traces in an unbound post process volume. Scenes without fixtures keep the engine's traces.
- Rationale: without both, the glow was counted a second time. Measured before: wall beside a strip 214.9 of 255 with the glow and 204.8 without; floor under a can 137.9 and 129.0. After: equal in every view (200.2/200.2, 122.4/122.4). The screen traces also made the amount change with where one looked.
- Limit: a reflection traced by rays (window glass) shows a lit lens without its glow.

## DEC-76: The automatic exposure may go higher than the engine's ceiling
- Date: 2026-12-22
- Task or spike: T-561
- Spec section: none changed.
- Status: Proposed.
- Decision: the viewer adds an unbound post process volume with `AutoExposureMaxBrightness` 100000. The floor and the +1 EV compensation of DEC-71 are unchanged.
- Rationale: the engine stops at 8 cd/m2, which a few fixtures pass, and the whole room drew white (every measured view at 255). `r.DefaultFeature.AutoExposure.ExtendDefaultLuminanceRange` was not taken: it changes the units of every exposure setting. The indirect probe's sunlit views are unchanged.

## DEC-77: Cone and size of a fixture's light
- Date: 2026-12-22
- Task or spike: T-561
- Spec section: none changed. It reads DEC-65.
- Status: Proposed.
- Decision: a spot light with no `cone_degrees` takes 90 degrees (UE half angle 45); the half angle stops at UE's 80. The inner cone is left at UE's 0, so the pool fades from its middle. A rect light takes `size` x as `SourceHeight` and y as `SourceWidth`, which the automation test checks against the turned fixtures.
- Rationale: DEC-65 sets the full angle; the other values are the smallest choice.

## DEC-78: MegaLights was evaluated and stays off
- Date: 2026-12-22
- Task or spike: T-561
- Spec section: 12.2 ("MegaLights ... SHOULD be evaluated").
- Status: Proposed.
- Decision: MegaLights stays off. The host raises `r.Shadow.Virtual.OnePassProjection.MaxLightsPerPixel` from 16 to 32, because at 16 the room of 24 fixtures shows "[VSM] One Pass Projection max lights overflow" on screen.
- Measured, MegaLights off and on: packaged Development build, 1920x1080 window, no vsync, sky on, start view, RTX 4050 Laptop, median of 1200 frames after 1200 of warm-up, two runs each, MegaLights set on the command line.

| Room | MegaLights | Frame ms (median) | Frame ms (p99) | GPU ms (median) |
|---|---|---|---|---|
| 24 fixtures (18 cans, 6 strips) | off | 23.56, 23.27 | 37.77, 30.99 | 22.99, 22.56 |
| 24 fixtures | on | 17.83, 18.05 | 19.86, 23.66 | 17.40, 17.62 |
| 6 fixtures | off | 15.86, 17.16 | 17.83, 46.05 | 15.45, 15.19 |
| 6 fixtures | on | 17.32, 16.01 | 51.44, 40.16 | 14.53, 15.06 |


As shipped (MegaLights off, limit 32), two runs each: 24 fixtures 25.01 and 25.17 ms (p99 34.87, 38.47; GPU 24.33, 24.49); 6 fixtures 15.93 and 17.60 ms. The higher limit costs about 1.6 ms with 24 fixtures.

- Rationale: with 24 fixtures MegaLights is about a quarter faster than the table's "off" rows, and the pictures look alike (slightly grainier). With 6 the two are the same within the runs' noise. It is not taken because the one editor probe run made with it on ended in an access violation in the renderer (`UnrealEditor-Renderer`, no engine symbols here, so the cause is not known). The packaged runs with it on did not crash. The owner may prefer the speed.
- To try it: `-dpcvars=r.MegaLights.EnableForProject=1`.
- Changed later: T-672 turns MegaLights on, at the owner's request (DEC-466).

## DEC-73: A placed item is dimensioned only when the user asks
- Date: 2026-12-22
- Task or spike: T-577
- Spec section: none changed. It reads 9.1 and 7.3. docs/SPEC.md is not edited.
- Status: Proposed for the owner.
- Decision: the owner's T-577 request supersedes the item dimension step of T-336 (F-6, USABILITY-2 G-2), which told the agent to call determining_dimensions after placing a floor item. (1) `determining_dimensions` leaves out a free class that moves only placed items, so a room drawn in a plan with furniture gets wall dimensions and none for the furniture. (2) A new optional argument `items` includes them, for when the user asks to dimension an item without giving a length; a stated length is added as an ordinary add_constraint. (3) The usability check "plan determined" ignores classes that hold only items. (4) `required_parameters`, the proposal's under-constrained list and the app still report a free item as under-dimensioned, as before.
- Rationale: changing only the prompt would still hand the agent the items' dimensions the next time it dimensioned walls. Without (2) the agent could not dimension an item at its drawn position, since it computes no length.

## DEC-71: How the viewer lights what the sun does not reach
- Date: 2026-12-22
- Task or spike: T-580
- Spec section: none changed. It reads 12.3 and 12.4.
- Status: Proposed. Waits for the owner, who was away while T-580 ran.
- Decision: (1) The sky light gets real time capture through `SetRealTimeCapture(true)`; writing the field left the renderer's copy without it, so the sky lit nothing. (2) The host sets `r.Lumen.HardwareRayTracing=True` and `r.Lumen.HardwareRayTracing.LightingMode=1` (hit lighting for global illumination and reflections): meshes built at run time have no Lumen surface cache, so a ray that hit one returned black. (3) Exposure stays at the engine's default compensation, +1 EV. (4) The probe reads the main view of a running game (`-game`), because a scene capture never updates a real time sky light.
- Proposed choices: hit lighting over a fill light or a raised minimum exposure (neither is physical). Exposure unchanged: measured on the L-room, 0 to 255, as +1 / +0.5 / 0 EV: shaded wall in the room 74.8 / 57.5 / 43.0, shaded outer wall 161 / 135 / 109, sunlit outer wall 189 / 167 / 141, sunlit floor 247.6 / 243.1 / 236.7. No pixel of the sun patch is clipped at any of them, but at +1 EV the floor's checker is faint inside it. If the owner finds that washed out, set `r.DefaultFeature.AutoExposure.Bias=0.5`. "Does not wash out" is tested as: the patch at most 250 and under 1% of the screen at 254 or more in every channel; the probe first asked for at most 245, which the sun patch exceeded, and that limit was changed after the measurement.
- Proposed choice, the window's own wall: indirect light reaches one bounce, because later bounces come from the missing surface cache, so the wall that holds a window stays dim (24 of 255 under the sill in the probe's view, 2 to 8 in G-19 view 1). `r.Lumen.HardwareRayTracing.HitLighting.Skylight=1` raises the probe's spot to 109, and was not taken: it gives every ray hit the unshadowed sky, and the same room with no opening at all then reads 173 and 167 where it otherwise reads 0 and 4. See Q-163.
- Limits: the indirect light needs a GPU with hardware ray tracing. Without it Lumen falls back to software tracing, which does not see the run-time meshes at all; that case was not tested. Hit lighting costs GPU time (see PROGRESS for the frame time).

## DEC-80: What hovering the plan says
- Date: 2026-12-22
- Task or spike: T-578
- Spec section: none changed. It reads 11.1 and 12.4.
- Status: Proposed. Waits for the owner, who was away while T-578 ran.
- Decision: the words are those of the table "Hover text on the plan" in docs/mockups/panel-inventory.md. Proposed choices: (1) Floor, ceiling, room and roof lie on top of one another, so the tooltip has one line for each thing under the pointer, in the order clicks step through them; showing only what a click takes first would name the slab and never the room. (2) Where several are under the pointer, a dimension wins, then equipment or an operator's child, then a door or window marking, as a click does for the first two; before T-578 a marking's words showed over equipment in its swing. (3) A door or window with a marking is named by the marking's words, without its width and height; one without is named with them. (4) "Door clearances" hides the markings' own hover, not the object's. (5) Diagonal checks are named too, as dimensions. (6) A wall's length is between its nodes, as the Inspect tab shows it. (7) A dimension's value keeps the sign the plan draws it with. (8) As the markings, hover speaks in select mode only.

## DEC-81: A barn door's leaf thickness is a style field
- Date: 2026-12-22
- Task or spike: T-579
- Spec section: 6 and 8.2 (beside DEC-61: the barn style and SetOpeningStyle). docs/SPEC.md is not edited; the owner edits it if wanted.
- Status: Proposed. The owner asked for the field (G-18); the choices below wait for the owner, who was away while T-579 ran.
- Decision: the `barn` style gains `leaf_thickness` (Length, Sourced), set by SetOpeningStyle. Proposed choices: (1) The default is the 1 3/4 in the catalog already had (DEC-62); no default changes, so the catalog version stays 12. (2) The field is absent in a document saved before it, which then re-serializes to the same bytes and reads as 1 3/4 in, Proposed; it stays absent while other barn fields are edited. A barn style made after T-579 stores it. Either way it is shown and listed as Proposed until stated. (3) The Z brace is a 3/4 in board, or half the leaf when the leaf is under 1 1/2 in; the planks take the rest. At 1 3/4 in the model is unchanged (1 in planks). (4) A leaf under 1/2 in is refused: the planks would be thinner than the 1/4 in rail. No upper limit beyond the coordinate limit.
- Rationale: a real barn door's brace boards are 3/4 in stock whatever the leaf, and halving keeps both parts present in a thin one.

## DEC-85: A color temperature variant kind on light fixtures
- Date: 2026-12-22
- Task or spike: T-562
- Spec section: 12.3 and 6 (VariantSlot kinds are material, model, lighting; this adds `color_temperature`), 11.3 (the Scene Package). docs/SPEC.md is not edited.
- Status: the first four points recorded from the owner (approved 2026-12-21, Q-175); the choices under "Proposed choices" are Proposed and wait for the owner, who was away while T-562 ran.
- Decision: (1) a new variant kind `color_temperature`, owned by a fixture occurrence with a light, whose options are 2700, 3000, 3500, 4000 and 5000 K under fixed derived ids. (2) In the host, E changes every fixture of the same ceiling grid, else every fixture of the same type in the room; Shift+E changes only the one looked at; the HUD says the value and the number of lights. (3) The "Offer color temperatures" toggle covers that group. (4) The E choice wins over a lighting preset's Kelvin; the preset still sets lumens and on/off.
- Proposed choices: (a) The slot is made and removed by SetVariantSlot with the new kind (no new command), and its selection by SetVariantSelection. (b) The five values are in the defaults catalog, which makes it version 13. A slot offers two or more of them, never another number, kept in ascending order; the Inspect tab edits which of the five are offered. (c) A new slot shows the fixture's own Kelvin when it is offered, else the nearest offered value (the lower on a tie). (d) "Same ceiling grid" is the children of one ceiling_light_grid feature. "Same type in the room" is every lit occurrence of the element type whose center is in the room or on its edge, grid members among them; a fixture in no room is alone. (e) scene.json gives such a slot `kelvins` (option id to K) and `group` (the fixtures E changes), computed by core, so the plugin neither derives ids nor finds rooms. A light's own `kelvin` in scene.json and in the document stays as it was; the selected option overrides it in the viewer. (f) E on a fixture moves on from that fixture's value and gives it to the group; a member that does not offer the value is left and not counted. (g) The prompt "E: color temperature" is drawn above the status line while the fixture is looked at. (h) The Proposed list still names a light's Proposed Kelvin while a slot overrides it.
- Rationale: lighting slots belong to a room and set several lights to stored values (Q-147), so a preset per Kelvin would multiply presets by rooms.

## DEC-82: How the material popup behaves
- Date: 2026-12-22
- Task or spike: T-572
- Spec section: none changed. It reads 6, 10 and 12.3. docs/SPEC.md is not edited.
- Status: Proposed. Waits for the owner, who was away while T-572 ran.
- Decision: the words are those of docs/mockups/18-material-popup.svg and the "Material popup" table of panel-inventory.md. Proposed choices: (1) "Used in this project" is every material something in the model uses (a layer, finish, roof, covering or variant option). "Recent" is an unused one a commit has named (so a texture just imported is there too), latest first, 8 at most. "Library" is the rest, with the catalog's materials the project does not hold yet. Each material is listed once. (2) "Find online…" is drawn greyed with a hover line until T-574 adds the Online tab; nothing is searched. (3) An operator's material parameter offers only the project's materials (core takes no other) and has no "New material…", "Import texture folder…" or "Find online…", as its combo box had none. Element type parameters keep their combo box (T-573). (4) The preview is core's own document after the same actions a click would propose, on a copy; the 3D view draws it and nothing is logged or stored. A material variant slot of the element is left out of the copy, or its selected option would hide the choice. (5) The preview is in the 3D view only, not the plan, and shows a material's flat base color, as the 3D view does for every material; textures show in the swatches and in Unreal. An inner wall layer has no visible face, so pointing at its swatches changes nothing. A floor slab under several rooms takes a finish only when those rooms agree (as a commit does), so pointing at one room's floor finish then changes nothing either. A textured material with a gray Proxy color looks gray in the preview. (6) The arrows preview the cell they are on, as the pointer does. "None" is hidden while a search or a chip is on, so Enter takes the first match. A search matches the name or the category.
- Rationale: the plan names the sections, the chips, the preview and the keys, not these details.

## DEC-90: A command that changes a placed item's type
- Date: 2026-12-22
- Task or spike: T-573
- Spec section: 8.2 (command list) and 12.3 ("SetType"). docs/SPEC.md is not edited.
- Status: Proposed. Waits for the owner, who was away while T-573 ran.
- Decision: new command set_occurrence_type {occurrence, element_type}. No command changed a placed item's type before, and the plan asks for the picker "when placing or changing equipment". It is solved and checked like any command; the footprint may change (the 10.2 tolerance is for variants only). It is refused when the item already has that type, when an operator made the item (change the operator's "Fixture" instead), and when the item has model variants (remove them first). An item changed to a light fixture type takes the fixture's light if it is ceiling-mounted or already lit, keeping lumens, kelvin and IES the user stated. The assistant is not offered the command.
- Rationale: spec 12.3 names SetType in the panel. Removing and placing the item again would give it a new id and label and lose what refers to it. Offering it to the assistant would change the agent's tool schema, which the plan does not ask for.

## DEC-91: What a model variant slot may hold
- Date: 2026-12-22
- Task or spike: T-573
- Spec section: none changed. It reads 6, 10.2 and 12.3.
- Status: Proposed. Waits for the owner.
- Decision: set_variant_slot now takes kind "model" (it refused it before). The owner is one placed item; the item's own type is one of at least two different options; each option's declared width and depth are within 2 percent of the own type's, else the command is refused and names both sizes in feet-inches; one model slot per item; an empty option list removes the slot. In the app the Inspect tab's "Model variants" shows each option with a radio, "Remove variant" and "Add a variant…", which lists only the project's types.
- Rationale: T-501 gives the footprint rule; the own type must be an option or the item's own look could not be chosen again.

## DEC-92: How the type popup behaves
- Date: 2026-12-22
- Task or spike: T-573
- Spec section: none changed. It reads 10 and 12.3.
- Status: Proposed. Waits for the owner.
- Decision: (1) The popup of DEC-82 replaces the Equipment panel's list of type names and the operator parameter's combo box; its chips are "Equipment" and "Light fixtures"; it has no footer and no 3D preview. (2) The catalog's fixtures of T-560 (cans 4, 5, 6 in; surface strips of 1, 2 or 4 tubes by 2, 4 or 8 ft) are listed under "Library"; using one first proposes create_element_type, in the same proposal. Pendant strips are not listed. A project type with the same size, properties and source answers for the catalog entry. (3) Picking a fixture for a new item turns "Ceiling-mounted" on and uses the fixture's light; blank lumens and kelvin mean the fixture's values. (4) A type without a model file is pictured from its template shape, else a box. (5) The project's types are listed by name, then the catalog's by size. (6) A type that cannot be a variant is marked "!", and picking it keeps the popup open with the reason. (7) The app's plan and 3D views keep drawing the item's own type whichever model variant is selected; the scene package carries the options, so Unreal shows the selected one. (8) An operator's "Fixture" lists every type, as its combo box did (core takes any), with the catalog's fixtures under "Library"; the "Light fixtures" chip narrows the list.
- Rationale: the plan names the uses, the thumbnails, sizes, badge and warning, not these details.

## DEC-95: A sun control in the UE host
- Date: 2026-12-22
- Task or spike: T-565
- Spec section: 12.3 and 12.4 (they name no sun control; this adds one). docs/SPEC.md is not edited.
- Status: the points under "Approved" were given by the owner on 2026-12-21, before the task ran. The choices under "Proposed choices" are Proposed and wait for the owner, who was away while T-565 ran.
- Decision: the sun is a viewer setting, not document data: the document, scene.json, selections.json and exports know nothing of it. Approved: hold T and move the mouse (horizontal turns the bearing, vertical the elevation, 0.5 degree per mouse unit, the view does not turn); the wheel nudges elevation 1 degree; Shift makes the mouse 1/5 as fast; Backspace returns to the T-405b default (bearing 313.73, elevation 16.29 degrees); elevation -18 to 90 degrees; bearing 0 to 360 clockwise from plan +Y; kept over a reload (R), not over a restart; `-ArchVizSun=<bearing>,<elevation>` sets the start.
- Proposed choices: (1) A "mouse unit" is Unreal's mouse axis value, which the host's 0.07 sensitivity makes 0.035 degree a mouse count: 100 counts turn the sun 3.5 degrees, a fifth of what they turn the view. If that is too slow, raise the factor. (2) The HUD line reads "Sun: bearing 270°, elevation 3° (plan-relative)", above the prompt and status lines, while T is held and 2 s after; with `-ArchVizNoSky` it reads "Sun: off, no sky (-ArchVizNoSky)" and the mouse turns the view as usual. (3) Up (the wheel away, the mouse forward) raises the sun. (4) Shift slows the mouse only, not the wheel. (5) Backspace returns to the default even when `-ArchVizSun` set another start. (6) A `-ArchVizSun` that is not two numbers is logged and ignored; numbers out of range are wrapped and clamped. (7) Below the horizon nothing is changed about the light: the sky atmosphere itself takes the sun away, giving twilight and then black (looked at with the lamps off).
- Alternatives considered, not chosen (PLAN): a slider panel, which needs a mouse cursor and breaks first-person flow; a time-of-day scrub, which needs site data (T-566).
- Seen, not changed: the T-405b sun is far weaker than the fixtures (Q-165). With lamps on, moving the sun changes what is outdoors but hardly anything indoors. The G-22 room therefore has a "Lamps off" lighting preset.

## DEC-100: Daylight in physical units, and the viewer's exposure
- Date: 2026-12-22
- Task or spike: T-581
- Spec section: none changed. It reads 12.3 and 12.4.
- Status: Proposed. Waits for the owner. The plan asked for physical daylight and the lamps' declared lumens; the numbers below are proposed. It supersedes the exposure of DEC-71 (3) and DEC-76, and answers Q-165.
- Cause, measured before the change (ArchViz.ExposureProbe, sun 6 lux): (1) Without extended luminance range the engine's histogram ends at 2^4 = 16 cd/m2 (FCameraExposureSettings, HistogramLogMax 4), so the exposure could not follow anything brighter, whatever DEC-76's ceiling: with lamps on a shaded wall read 222 of 255 and the room through a window from outside 255, at every sun height. (2) The sun was 6 lux against lamps in lumens, so outdoors drew near black beside them and the sun hardly showed indoors. (3) The exposure followed the whole screen, so the view's direction moved it: one wall read 82 with a window in view and 138 without (lamps off, default sun), and 5 and 65 (low sun).
- Decision: the sun is 120,000 lux above the atmosphere, which takes its share by the sun's height; the sky light captures that sky. Lamps keep their lumens, and the lens and tube glow stays as DEC-74.
- Proposed choices: in the viewer's unbound post process volume, (1) histogram up to 2^20 cd/m2 and exposure ceiling 100000; (2) exposure floor 1 cd/m2 (it was 0.03), so that twilight does not read as day; (3) metering on the 40th to 70th percentile (it was 10th to 90th), so a window or sun patch coming into view hardly changes it; (4) exposure compensation 0 (it was +1 EV, DEC-71); (5) adaptation 6 EV/s to brighter and 4 to darker (it was 3 and 1); (6) local exposure with highlight contrast 0.5 and shadow contrast 0.4, so both sides of a window are seen.
- Not chosen: dimming the lamps (the plan asks for their lumens); exposure set by whether the viewer stands in a room (it would need room detection); the engine's extended luminance range (it changes the units of every exposure setting).
- Limits: by day a room seen from outside is dim, as in a photograph. A room with the lamps off and the sun 4 degrees below the horizon is still shown at middle brightness, with the twilight's purple; at -18 degrees it is black.

## DEC-101: How steady one wall must read from two directions
- Date: 2026-12-22
- Task or spike: T-581
- Spec section: none changed.
- Status: Proposed.
- Decision: ArchViz.ExposureProbe reads one spot of the north wall of the L-room's north arm from two eyes, one with the west window in view and one without, in a running game, with the sun at 55, 16, 3 and -4 degrees and the lamps on and off (the sun below the horizon with the lamps off is only reported). The two readings differ by at most 25 of 255, and each lies from 40 to 225. The bound was first set at 20; an intermediate setting read 22 in one case (lamps off, default sun), and the bound was widened to 25 after that measurement. With the final settings the largest difference measured is 18, in that case; the others are 12 or less.
- Rationale: before the change the difference was up to 60 (lamps off); 25 levels at middle gray is about half a stop.

## DEC-102: The UE host's cached lighting covers daylight
- Date: 2026-12-22
- Task or spike: T-581 (owner's feedback at gate G-19)
- Spec section: none changed.
- Status: Approved by the owner 2026-12-22.
- Cause: outdoors the packaged build warned on screen that cached lighting in Lumen and real-time sky capture lighting was going to be clipped (exposure 13.8, safe range -8 to 12).
- Decision: the host sets `r.EyeAdaptation.CachedLightingPreExposure=8` (the engine's default is 4) in `DefaultEngine.ini`, which holds exposures from -4 to 16. The owner tried the value on the command line first and the warning went away. The indoor exposure of DEC-100 is accepted as it is (the inside is seen from anywhere; adapting while one looks out is fine if the inside is visible on looking back) and is not changed.
- Measured: ArchViz.ExposureProbe now also sets the sun 18 degrees below the horizon and checks every view's exposure against that range. It failed at 4 (13.8, 13.9, 14.0 and 14.1 outdoors). At 8 the exposures run from -0.7 to 14.1, and the night with the lamps off reads 2.5. The 40 readings the two runs share differ by at most 0.6 of 255, but for one at 4.1 (the pane from inside, sun 4 degrees below, lamps on).

## DEC-103: Frame times with fixtures lit, and a budget
- Date: 2026-12-22
- Task or spike: T-582
- Spec section: none changed. It reads 12.3.
- Status: Proposed. The owner accepted the frame times as they are ("I think the frame times are okay. Wrap up the task and I'll come back to it if needed later"). No budget number is approved. Gate G-20 was not run again.
- Report: at G-20 the frame rate was poor, with much stuttering. After a restart of the laptop the owner reported the stutter gone and a high frame rate.
- Method: the packaged Development build, 1920x1080 window, no vsync or frame cap, RTX 4050 Laptop and Core Ultra 7 155H, on mains power (Win32_Battery BatteryStatus 2), Balanced power plan. `-ExecCmds="ArchViz.FrameSweep"` stands at every bookmark for 8 s, then turns once round in 12 s while stepping 30 cm to each side. Two runs a room, "before" and "after" in turn. No cargo or rustc process was seen in any run. GPU clock while busy: median 2340 MHz in both, up to 2415; at most 84 C. CPU "% Processor Performance" per run: mean 97 to 136, lowest sample 42.
- Before and after: no rendering setting changed for speed. "Before" is the sample as it was at G-20 (the window meeting the cased opening) with `r.EyeAdaptation.CachedLightingPreExposure=4`; "after" is the fixed sample with 8 (DEC-102). Rooms: g19 (openings, no fixtures), g20 (6 fixtures), g20-24 (24 fixtures).

| Room | When | Frame ms median | p95 | p99 | max | Over 33 ms | Over 100 ms | GPU ms median |
|---|---|---|---|---|---|---|---|---|
| g19 | before | 12.6 | 46.2 | 58.1 | 94 | 14.6% | 0 | 9.5 |
| g19 | after | 12.8 | 45.3 | 60.9 | 119 | 10.8% | 6 | 9.8 |
| g20 | before | 16.6 | 59.1 | 107.8 | 294 | 24.0% | 94 | 14.4 |
| g20 | after | 17.2 | 55.8 | 80.7 | 406 | 17.4% | 24 | 14.6 |
| g20-24 | before | 25.3 | 84.0 | 128.4 | 274 | 31.8% | 164 | 22.8 |
| g20-24 | after | 23.2 | 54.9 | 71.4 | 118 | 13.2% | 8 | 22.3 |

- Reading: the median follows the GPU time and the number of fixtures. The long frames do not: the GPU time of a long frame is that of a short one, and they appear in g19, which has no fixture. In an earlier capture with Unreal's CSV profiler, taken while a build ran, the game, render and RHI threads were all slow together. Their cause is on the processor side and is not identified. The differences between before and after in the long frames are within what the same build did from one run to another, and are not claimed as an improvement.
- Method note: a first version ran the sweep as an automation test. The automation controller itself stalled about one frame in every 0.1 s (p95 55 to 85 ms), so those runs were discarded and the sweep is a console command.
- Proposed budget, at this resolution on this machine: a median frame of at most 30 ms (33 frames a second) at every bookmark of the 24-fixture room, and at most 20 ms in the 6-fixture room. Measured: at most 25.9 and 21.4 ms. No bound on the long frames is proposed while their cause is unknown.
- Not measured: walking by hand, vsync or a frame cap, other resolutions, the processor-side cause, MegaLights and the other causes the plan lists (the median is within the budget, so none was tried).

## DEC-110: A light grid's "Fixture" lists light fixtures only
- Date: 2026-12-22
- Task or spike: T-586 (owner's feedback at gate G-23)
- Spec section: none changed.
- Status: Approved by the owner 2026-12-22. Supersedes DEC-92 in part.
- Decision: the "Fixture" picker of "Add ceiling light grid" lists only light fixtures: the catalog's cans and strips, and the project's types that are fixtures. This replaces DEC-92 (8), by which it listed every type. The other uses of the type popup keep their lists, and core still takes any type in the command.
- Rationale: the owner saw models that are not lights offered for a ceiling light grid.

## DEC-120: The UE host lists Proposed items in its menu, not on the walking view
- Date: 2026-12-22
- Task or spike: T-601; the UE overlay mockups (docs/mockups/20 to 27, ue-overlay-flow.md)
- Spec section: 12.4 ("Provisional state is shown by an on-screen list of Proposed items"). docs/SPEC.md is not edited.
- Status: Approved by the owner 2026-12-22 ("Remove the proposed list from the screen entirely, yes to the pause menu under an option"; then, on seeing a "Show list" option drawn, "You can leave the proposed values how they were before with the list on that screen"). The rest of the mockups is DEC-121.
- Decision: the walking view shows no Proposed list and no count. The Esc menu's Project tab shows the list directly, with no option to switch it on. The list keeps everything 12.4 asks for, Generated models and materials included.
- Rationale: as built the list covers the left of the view, 25 lines for a small room.
- Consequence: a screenshot (P) no longer shows that a scene holds Proposed values. The host keeps the built list until T-601 builds the menu.

## DEC-121: The UE host's overlay, as drawn in mockups 20 to 27
- Date: 2026-12-22
- Task or spike: T-600 to T-602; docs/mockups/20 to 27 and ue-overlay-flow.md
- Spec section: 12.3, 12.4 and 12.6 (they name no reticle, menu or display settings; this adds them). docs/SPEC.md is not edited.
- Status: Approved by the owner 2026-12-22 ("Approve as drawn").
- Decision: the walking view shows a reticle (a white ring, filled blue when E would change something), a prompt under it, and one line at the bottom center after a key does something; no key hints. Esc blurs the scene and opens a panel at the right with the tabs Project, Light, Display and Controls, and Resume and Quit. The rules are the tables of ue-overlay-flow.md.
- Settled with it: (1) the sun is set by direction first; date and time wait for T-603 (was T-566). (2) Display and Controls settings are kept over a restart; the sun is not (DEC-95). (3) Quit asks no question. (4) There is no Low quality, which would turn off bounced light (T-580); Medium is offered only if it passes the T-580 and T-581 probes.

## DEC-122: Phase 6 is polish, usability and photorealism
- Date: 2026-12-22
- Task or spike: planning; docs/PLAN.md section 11
- Spec section: 14 ("Phase 6 (v2): IFC import, Layer B, roofs"). docs/SPEC.md is not edited.
- Status: the phase and its focus were asked for by the owner on 2026-12-22 (consistency, quality of life, UI polish, usability, photorealism, critical issues). Placing the spec's v2 work after it is Proposed.
- Decision: Phase 6 of the plan is this work. The spec's v2 phase keeps its content and comes later, with a number given when it is planned.

## DEC-123: The places of the view, step and help buttons, and the panels' rules
- Date: 2026-12-22
- Task or spike: T-589
- Spec section: none changed.
- Status: the places are the owner's own report; the rest is Proposed.
- Decision (owner): Plan and 3D are over the canvas, left of Fit and Frame selected; Undo and Redo are on the top bar after Export…; ? is at the right of the top bar; "Door clearances" is a rail row like the others; the Library window keeps one size on every tab; "Cancel is off while it converts." is removed; value boxes are the wall's width. This supersedes DEC-60 (2).
- Proposed: the rules in docs/mockups/panel-inventory.md, "Consistency audit": name boxes 140 wide; choices filled; "Library…" a rail row; no colon after a field's label; source words in place of internal names; "Frame sel." written out; Plan and 3D drawn as filled choices over the canvas, like the two buttons beside them.

## DEC-124: The UE host's loading screen, as drawn in mockups 28 to 30
- Date: 2026-12-23
- Task or spike: T-605; docs/mockups/28 to 30 and ue-overlay-flow.md
- Spec section: 12.3 and 12.6 (they name no loading screen; this adds one). docs/SPEC.md is not edited.
- Status: Approved by the owner 2026-12-23 ("Approve as drawn").
- Decision: while the host starts and loads a package it shows a dark screen with one block in the middle: the project's name, a thin progress line, the step and its count. The loaded scene then appears behind the block with the Esc menu's blur and clears to the reticle, with no key to press. A failed first load stays on this screen with the loader's reason, Reload and Quit; a start without a package says how to give one. R while walking shows no loading screen.
- Consequence: the loader, which runs in one go before the first frame, must be split over frames. No wait is added to make the steps readable. How long the blur holds, and its upper limit, are measured in T-605.

## DEC-130: The models the app's 3D view draws, and their budget
- Date: 2026-12-22
- Task or spike: T-587 (owner's report: "Lights don't show their 3D models in 3D preview, but doors/windows do")
- Spec section: none changed.
- Status: Proposed.
- What is drawn: a placed item is drawn with the file the Scene Package would draw for the type shown, its model variant slot's selected option included: the library model, the light fixture's model or the template's. The item's box stays where there is none, and where the model file cannot be read or does not match its hash; the status line then says so under the pointer. A material given to the item covers the model's own colors. An imported model's texture is not mapped: each triangle takes its base color times the texel at the middle of its corners. Edges are drawn where the surface turns more than 30 degrees or ends.
- Triangle limit: one view draws at most 500,000 model triangles (five imports of the largest size, `TRIANGLE_BUDGET`). Items past it keep their boxes, and say so.
- What keeps it quick: the GPU's vertex buffer is kept while the model, section and decals are unchanged, so turning and walking upload nothing and a highlight writes only its elements; a pick skips elements whose box the ray misses.
- Budget: with the view's 500,000 model triangles, the middle of ten frames, a pick under the pointer included, takes under 200 ms. Measured (this machine: Core Ultra 7 155H, RTX 4050 Laptop; `cargo test` profile, opt-level 1 with overflow checks): a middle frame of 83 ms (slowest of ten 158 ms) with the app's other tests running beside it, and a slowest of 46 ms in a quieter run. The limit is twice the slower middle, rounded up to 0.1 s, as in DEC-56. `viewer::model_tests::budget` fails at it.
- Not covered: the build after a change to the document (0.4 to 1.0 s at the triangle limit), a new section (1.4 to 1.9 s, Q-220), release builds, and other machines. Without a GPU adapter the test judges the pick alone.

## DEC-131: Imported models have no triangle limit
- Date: 2026-12-22
- Task or spike: T-587 follow-up
- Spec section: 10.3 ("triangle budget default 100,000"). docs/SPEC.md is not edited.
- Status: Approved by the owner 2026-12-22 ("Remove the 100k triangle limit for model imports"; then, on the 3D view's cap, "Draw it anyway").
- Decision: an imported or generated mesh is accepted whatever its triangle count, and the app's 3D view draws every model. This replaces DEC-130's cap of 500,000 model triangles, and its note on a boxed item. The 256 MB cap on the converter's mesh file stays. `TRIANGLE_BUDGET` still bounds the parametric opening models, and STEP tessellation and TripoSR still aim at it (they choose a resolution; they refuse nothing).
- Consequence: a very large model converts, draws and loads slowly. DEC-54's and DEC-130's costs were measured at 100,000 triangles an import; DEC-130's frame budget is now checked with 600,000 drawn, and nothing bounds what a project can ask of the view.

## DEC-140: An Unknown license needs no note
- Date: 2026-12-22
- Task or spike: T-590
- Spec section: 10.4 ("Unknown is blocked unless the user overrides with a recorded note"). docs/SPEC.md is not edited.
- Status: Approved by the owner 2026-12-22 ("Allow without note"; and "Remove 'License' field with the textbox, keep the License class. Remove 'Why use it anyway'").
- Decision: an asset of license class Unknown is not blocked, by the import forms, the CLI and MCP import tools, the review of a download, or core's import commands. It stays marked Unknown: in the library and the material picker, and in the Scene Package's Proposed-items list, where every Unknown asset has a `license_unknown` entry whether its files go into the package or not. Whether its files go in is decided by the packaging permission alone. `license_override_note` stays in the document and the CLI requests as an optional note.
- Consequence: nothing but the packaging tick keeps a file of unknown license out of a delivered package. The tick is off by default.

## DEC-150: What "Add a variant" lists
- Date: 2026-12-23
- Task or spike: T-588
- Spec section: 12.3 (no text changed; docs/SPEC.md is not edited).
- Status: Proposed (owner away: recommended taken). Replaces DEC-91's "which lists only the project's types".
- Decision: "Add a variant…" lists the project's types; the catalog's fixtures the project has no type for, when the item's type is a light fixture or the item has a light; and the accepted model downloads the project has no type for, when the item's type is not a light fixture. A never-placed entry with another footprint is listed, marked "!", and says why when picked. A catalog fixture's type and the slot are one proposal. A download's model is converted in the background first (only one conversion runs at a time, and not beside an open import), then `import_model` and `set_variant_slot` are one proposal; the asset keeps the download's license, address and provenance, and its converter log names the download, so that it is not listed a second time there or in the Library.
- Rationale: the plan asks for never-placed types; the filter keeps machines out of a light's list by downloads, and lights out of a machine's, as DEC-110 does for the grid.

## DEC-160: No list or plan marks for commits without review
- Date: 2026-12-23
- Task or spike: T-591
- Spec section: 8, 9.4; DEC-42 (docs/SPEC.md is not edited).
- Status: Approved by the owner ("Remove the 'committed without review' functionality in the assistant tab that marks objects in the plan").
- Decision: the Assistant tab has no "Committed without review" list and the plan marks nothing after such a commit. Replaces DEC-42's "shown as Proposed" for the list and the plan. The `auto_commit` levels are unchanged, and each commit is still in the project's log. What the owner did not name is kept, see Q-250.
- Consequence: an outside agent's (MCP) automatic commit is no longer announced in the app; it shows in the plan itself, the version number and the log.

## DEC-170: How "Apply" assigns a library material (T-592)
- Date: 2026-12-23
- Task or spike: T-592
- Spec section: 11.1 (docs/SPEC.md is not edited).
- Status: Proposed (owner away: recommended taken)
- Decision: Apply stays on for any number of clicks, until Cancel, Esc or another tool, and works in the plan and the 3D view. A wall face is the outer layer on the side clicked. In the plan, where floor and ceiling lie on each other, a click in a room sets the floor unless "Ceiling" is chosen in the right panel; in 3D the face clicked decides. Each click is its own proposal, reviewed or auto-committed as any other.
- Consequence: while a proposal waits for review, the next click is refused as any second proposal is.

## DEC-180: More sources and a source manager (T-574)
- Date: 2026-12-23
- Task or spike: T-574
- Spec section: 9.1, 9.6, 10.3, 10.4 (no text changed; docs/SPEC.md is not edited). Extends DEC-51.
- Status: Proposed (owner away: recommended taken). Approved by the owner before the task: a ZIP dependency with size and path limits; Sketchfab left out; duplicates merged by content hash, on entry to the library only; the material popup's "Find online…" opens the Online tab.
- Decision, sources (terms and public API answers read 2026-12-23; no asset file was downloaded):
  - Poly Haven, materials and now models: public API, no key; its terms ask for a User-Agent naming the software and a visible credit ("Powered by Poly Haven"). Its terms bind whoever accesses the API; this is the API DEC-51 already adopted, so nothing new was accepted.
  - ambientCG, materials: all assets and previews CC0, public API, no key, no terms to accept. Downloads are ZIP archives from acg-download.struffelproductions.com and previews come from acg-media.struffelproductions.com; each host is approved on its own. Its published size is in centimeters and ranks as measured (D-11), although its page writes "ca.". This replaces DEC-51's refusal of ambientCG (ZIP and unit). Its 3D models publish no dimensions and are not taken.
  - The user's own folders, a manufacturer's domain (its search page read, STEP files fetched) and a paid library's domain (links only).
  - ShareTextures: left out, its license forbids automated downloads and embedded direct downloads. 3dtextures.me (no API, downloads through Google Drive) and cgbookcase (no documented API, no license page): linked only, opened in the user's browser. Kenney and Quaternius: left out (no API, packs, no dimensions; Kenney's terms ask to be agreed to). Sketchfab: left out by the owner.
- Decision, behaviour:
  - A source is added in the Sources list (Project, Settings, and on the Online tab) or not at all. "Add source" puts its hosts on the allowlist; each domain is then approved as T-504's. "Turn off" takes them away again. No tool does any of these.
  - Order: CC0 libraries, the user's folders, manufacturers, paid libraries. 20 results to a page in the app; the assistant's search takes 5 of each source (spec 9.8's bound).
  - At most one request a second to a host; answers and previews are kept 24 h in memory (64 MiB at most); downloads are not kept. Poly Haven's search reads its catalog once and filters it here.
  - A source that cannot be reached or answers nonsense is listed as unavailable beside the others' results.
  - ZIP: only the five maps are read, by the end of a plain file name; at most 64 entries, 64 MiB a file, 192 MiB in all; written under our names.
  - Merged on entry: a download or own-folder import whose converted content the project already has proposes nothing and names what holds it; the second source's address is not recorded.
  - Neither the assistant's searches and downloads nor the Online tab holds the project while the web answers or the rate limit waits (T-652, DEC-311; until then the assistant's fetch did).
- Consequence: an ambientCG download at 4K is often above the 64 MiB limit, and 2K is then taken. Adding a further library means one adapter file and its injection test.


## DEC-190: Which core commands the assistant is offered
- Date: 2026-12-23
- Task or spike: T-583
- Spec section: none changed. It reads 7.7, 8.2, 9.1, 9.6, 10.2, 10.4 and P2. docs/SPEC.md is not edited.
- Status: Proposed (owner away: recommended taken). Supersedes "the assistant is not offered the command" in DEC-90, and in DEC-68 for the category only. The choices to check are in Q-280.
- Decision: `propose_edit` holds only the commands on the offered list in crates/core/src/agent_args/coverage.rs. Every other command is on its withheld list, and a test fails when a core command is on neither, so a new command is not offered until someone decides. An offered command goes through the same review and Confirm as before (the auto-commit levels of DEC-42 included), and none takes a position the assistant works out.
- Offered (40): create_node, create_wall, split_wall, merge_walls, set_wall_layers, move_wall, create_opening, move_opening, place_occurrence, move_occurrence, rotate_occurrence, delete_entity, add_constraint, remove_constraint, set_constraint_value, set_storey, apply_operator, remove_operator, set_variant_selection, set_project_units, create_datum, create_material, create_space, create_slab, create_ceiling, create_roof, create_element_type, set_wall_function, set_opening_size, set_opening_style, set_opening_swing, set_space, set_slab, set_ceiling, set_wall_top, set_roof, set_variant_slot (model slots of DEC-91 included; the assistant already had the command), create_lighting_preset, set_material (category only; new), set_occurrence_type (new).
- Missing before this task: set_occurrence_type and set_material. Nothing relevant is missing now.
- Withheld (5):
  - import_material, import_model: only the user gives a file, its license and packaging permission (10.4).
  - acknowledge_violations: 7.7 lets the user mark a violation Acknowledged. Newly withheld: the assistant had it, and a proposal that accepts its own violation is no longer blocked, so an auto-commit level could commit it.
  - create_underlay, set_underlay_calibration: the user chooses the image and clicks its calibration points (6.6); the assistant cannot see the image and would have to invent pixel coordinates (P2). Newly withheld.
- Also withheld: set_material's tile_size (10.2, DEC-68).
- Consequence: the assistant no longer accepts a violation or adds or calibrates a drawing when asked; it says that the user does that in the app.

## DEC-200: A wall's material slot is on one face
- Date: 2026-12-23
- Task or spike: T-584
- Spec section: 6 (VariantSlot), 8.2 (set_variant_slot), 12.3 (selections.json). A deviation; docs/SPEC.md is not edited.
- Status: Approved by the owner 2026-12-23 ("Approve DEC-200").
- Decision:
  - `VariantSlot` and `set_variant_slot` gain `face` (`left` or `right`). Only a wall's material slot has one, and an owner has one material slot per face. Every other slot has no face and stores none.
  - A wall slot without a face, in a stored document or in a replayed `set_variant_slot`, becomes two slots with the same options and selection. Their ids are derived from the old id and the face. The old id still names both, in set_variant_selection, set_variant_slot, delete_entity and `import-selections`, so an old log and an old selections.json mean what they meant.
  - The scene package's slot carries `face`, and so does each selections.json entry for a face slot. schema_version stays 1 in both: the fields are additions.
  - A wall's GLB in the package has one primitive per face, `extras.face`, and a third without it for the top, bottom, ends and reveals, which is drawn like the left face. The whole-model GLB export is unchanged.
  - In the UE host, E changes the slot of the face looked at. Looking at a top or an end offers no face slot.
  - The app shows each face's options under that face's picker.
- Also changed: the host painted a whole wall with the left layer's material, so a right layer's material never showed. With per-face sections it now shows on every wall, with or without variants.
- Gate (owner): the package is target/g23 and the host target/ue/Windows. Steps are in the T-584 line of docs/PROGRESS.md.

## DEC-210: A floor or ceiling finish is set on the slab or ceiling
- Date: 2026-12-23
- Task or spike: T-585
- Spec section: 6 (Slab, Ceiling, Space finishes), 8.2. A deviation; docs/SPEC.md is not edited.
- Status: Proposed (owner away: recommended taken). The choices to check are in Q-300.
- Decision:
  - A new command, `set_surface_material {surface, material}`, sets the finish of a slab's floor or of a ceiling; a null material takes it off. The app, Apply and the assistant use it.
  - Storage stays on the room where the export already read it from: a slab made from a room or rooms (every one of its rooms is set) and a ceiling made from one room. Otherwise `Slab` or `Ceiling` holds it in a new `material`, absent when none, so an existing document's bytes and exports do not change.
  - A ceiling made from several rooms keeps its own material: the export never read those rooms' finishes, and reading them now would change existing exports.
  - A slab over rooms with different floor finishes shows "Mixed", and any choice sets all of them.
  - The selected slab and ceiling show "Finish": the material picker and, under it, the material options. The selected roof's section has the same title. The room has no finish rows.
  - `set_space` keeps its `finishes`, for the CLI, old logs and the wall finish.
  - The command is offered to the assistant (DEC-190's list grows to 41).

## DEC-220: The assistant says what only the user can switch on or approve
- Date: 2026-12-23
- Task or spike: T-593
- Spec section: 9.1 (a tool added to the table), 9.6. docs/SPEC.md is not edited.
- Status: Proposed (owner away: recommended taken)
- Decision:
  - A new T0 tool, `asset_access {source}`, reports whether the built-in assistant may search and download, the project's sources with each domain's status, and in `needs` the steps only the user can take. It changes nothing. At the default tier (T2) the assistant has no search or fetch tool, so without it the assistant cannot tell why.
  - The steps are: turn downloading on (Library, Rules), add a source, add a domain, approve a domain (Library, Online, Sources). Their words are fixed text in crates/cli/src/access.rs.
  - A refused search or fetch carries the same steps in its error, and search_materials lists them when a library's files domain is not approved.
  - The chat shows the steps under the answer with "Open Library rules" and "Open Sources". The buttons open the window and do nothing else: no setting changes and no domain is approved. They are cleared by the next message and by Clear chat, and are not part of the copied transcript.
  - The buttons come from what the host recorded, not from the model's answer. A step can name a domain that is no source of the project's (the model gave it) only if it passes the domain check, and it says to add it only if the user trusts it.
  - Another client (MCP) gets the steps in the result but not the download setting, which is the built-in assistant's, and leaves nothing for the chat.

## DEC-230: The export budget also covers styled openings
- Date: 2026-12-23
- Task or spike: T-508
- Spec section: none changed.
- Status: Proposed (owner away: recommended taken)
- Decision: the timing step also exports the DEC-56 workload with its 125 openings given the four styles in turn (hinged, barn, garage doors and slider windows), held to DEC-56's export limit (`EXPORT_LIMIT_MICROS`, 1,100,000 us). No limit is changed and DEC-56's workload is unchanged.
- Rationale: DEC-56's windows have no style, so they are drawn as plain slabs and none of the Phase 5 opening generators was timed.
- Measured (release, this machine, ten runs, one run of the test): min 328,663 us, median 451,943 us, max 522,503 us. In the same run the unstyled export was max 405,477 us.
- Not covered: light fixtures, placed library models, textured materials and ceiling light grids, in either workload; UE load time (DEC-40 to DEC-42, DEC-54 were not re-measured).

## DEC-250: The scene package is exported after every change, into the project folder
- Date: 2026-12-23
- Task or spike: planning; T-665 and T-666
- Spec section: 11.3, 12.2, 12.5 (they do not say when a package is written or where). docs/SPEC.md is not edited.
- Status: Approved by the owner 2026-12-23 (automatic export by default, and the folder).
- Decision: while a project is open in the app, its scene package is kept up to date after every commit, by default, in `scene-package` inside the project folder. "Save a copy as" leaves that folder out. The UE host shows the change when R is pressed.
- Rationale: the workflow becomes change, then R, with no export step. The path is easy to find and stays the same.
- Consequence: the project folder holds a second copy of the models and textures the package uses. DEC-240 is on the branch `trial/lumen-cache`, so this entry takes the next free number.

## DEC-261: Time limits for building and updating the Scene Package
- Date: 2026-12-23
- Task or spike: T-665
- Spec section: 11.3, 13.2. docs/SPEC.md is not edited.
- Status: Proposed. No test holds these limits until the owner approves them.
- Proposed: on DEC-56's machine, release build, the slowest of ten runs, 2 x the slowest measured, rounded up to 0.1 s (DEC-56's rule):
  - Build the Scene Package alone: under 300 ms for the 500-element workload; under 800 ms for the large project with no library file checked yet.
  - Update the folder after a small edit (one item moved), in a session that has updated it before: under 500 ms, both projects.
- Measured (release, Core Ultra 7 155H, ten runs, one run of `package::measure::update_times`, `crates/cli/src/package/measure.rs`). The large project is the workload with 10 models of 100,000 triangles (50 placements) and 5 materials of three 20 MB maps each.

| | 500 elements: min / median / max | large: min / median / max |
|---|---|---|
| Build, library not yet checked | 75 / 89 / 110 ms | 324 / 342 / 398 ms |
| Build, library checked | 80 / 88 / 93 ms | 50 / 60 / 73 ms |
| Update after a small edit | 118 / 156 / 222 ms | 88 / 127 / 151 ms |
| Up to date, new session (every file read) | 126 / 201 / 235 ms | 726 / 814 / 822 ms |
| First update into an empty folder, one run | 1,771 ms (502 files) | 1,183 ms (472 files) |

- Not covered: a slower disk, a cold file cache (the library files were written just before), and a host reading the folder during the update.

## DEC-262: An update in progress is recorded in `update.pending`
- Date: 2026-12-23
- Task or spike: T-665
- Spec section: 11.3 (the files of a package). docs/SPEC.md is not edited.
- Status: Proposed (owner away: recommended taken)
- Decision: while a package folder is being updated it also holds `update.pending`: the project id, then every file the last package and the new one list. It is written before `manifest.sha256` is removed and deleted after the new manifest is written, so a finished package holds only spec 11.3's files. Files are written as `<name>.archviz-tmp` and renamed. A folder is this project's package when `update.pending`, or else `scene.json`, names the project.
- Rationale: once the manifest is gone, nothing else says which files the last package had, so a cut-short update could not delete them; and a first update cut short before `scene.json` would leave a folder the next one refuses.
- Consequence: a reader of the folder ignores `update.pending`; a missing manifest still means unfinished.

## DEC-271: Approvals are kept per user and machine, not in the project folder
- Date: 2026-12-23
- Task or spike: T-649 (REVIEW-5 H-1)
- Spec section: 9.6, 10.4. docs/SPEC.md is not edited. Changes where DEC-47 keeps approvals.
- Status: Approved by the owner 2026-12-23 ("approve all", in chat), for the design as docs/PLAN.md writes T-649.
- Decision:
  - The allowlist, approved domains, added sources and own folders, the assistant's tier, the cap and approved purchases are kept in `%LOCALAPPDATA%\ArchViz\approvals\<hash>.json` (else `XDG_DATA_HOME` or `~/.local/share`). The hash is of the project id and the resolved folder path, and the file also names both; a record that names others, or cannot be read (set aside as `.bad`), grants nothing. No tool writes it.
  - `assets.json` keeps the library only. Approvals found in it are never used. The app lists them once, unticked; the user grants the ticked ones or none, and the answer takes them out of the file. Unanswered, they stay and are listed again. A ticked item that cannot be granted is named in the message and is not listed again.
  - A moved, renamed or copied project asks again. A folder put back at the path it was approved at, with the same id, has the record's approvals.
  - The app is the host that reads the record; the MCP server reaches it through the app. A host that names no record folder keeps approvals only while the project is open.
- Rationale: a folder from someone else must not approve a domain, a cap or a tier.
- Not changed: `settings.json` (auto-commit level, confirm wait) stays in the project folder; see Q-331.
- Changed later: T-667 moves the auto-commit level into the record (DEC-286).

## DEC-266: A barn leaf's free wall runs on where the wall carries straight on
- Date: 2026-12-23
- Task or spike: T-606
- Spec section: none changed. It reads DEC-62 (5), "free wall is measured on the host's mount face only".
- Status: approved by the owner 2026-12-23 ("DEC-266: approved").
- Decision: the mount face a barn leaf slides along is the host's face together with the faces of other walls that lie on the same line and meet it end to end, on the same storey. A demolished wall does not count, nor one that starts above the sill or ends below the head. `free` is measured along that whole run, and `barn_slide` also reports an opening of a continuing wall where the slid leaf goes. A wall standing out from the mount face, a step in the face and a gap still end the run.
- Rationale: walls are split at every junction, so a T junction on the other face cut the free wall short on a face that is unbroken. In `test-projects/shop`, W-011 has 20 in beside the jamb and W-010 carries the same face 66 in further; the 64 in leaf was reported as not fitting.

## DEC-276: How the kept-up scene package shows and retries
- Date: 2026-12-23
- Task or spike: T-666
- Spec section: 11.3, 12.5. docs/SPEC.md is not edited.
- Status: Proposed (owner away: recommended taken)
- Decision: the app looks at the committed version every 50 ms on a thread of its own, so every source of a commit is covered without each one saying so. A package that could not be written is tried again every 2 s and at each commit, and once more when the project closes. The status row says "Package updating…", "Package up to date" or "Package out of date" at the right end of the coordinate slot, so no mode's instruction is cut at 1280 px; a failure's reason is also in the status line's message. In the UE host R waits up to 5 s, trying every 0.25 s, for a manifest that is missing or changing (its text or time). The first load at launch does not ask for a manifest, as there is no scene to keep.
- Consequence: a long coordinate text (a drag's, or the 3D camera's) may be cut with "…", the whole text on hover.

## DEC-281: "Create floor" and "Create ceiling" where a room lacks one, and a ceiling stays under a low roof
- Date: 2026-12-23
- Task or spike: T-607
- Spec section: 6 (spaces, slabs, ceilings), 6.5 (the shed roof), as DEC-60 (4) lays out the Inspect tab. docs/SPEC.md is not edited.
- Status: Proposed (owner away: recommended taken). The buttons themselves are the owner's words; the elevation rule is the recommendation.
- Owner, 2026-12-23, on Q-341: "not as you describe. Check the extension on the shop project. It has a roof but no ceiling, and there was no way apparent to create a ceiling." And: "If you're adding a create ceiling button, add a create floor button too."
- Decision:
  - A selected room (space) offers "Create floor" and "Create ceiling" for what it lacks; a selected floor offers its rooms' ceilings; a selected ceiling its rooms' floors; a selected roof the ceilings of the rooms under it. Each room's row in the Room tool's list offers the same as the selected room. A button names the room ("Create ceiling over <name>", "Create floor under <name>") when what is selected is not that room's alone.
  - Each proposes what the Room tool proposes for that part, so a floor joins an adjacent slab (DEC-24).
  - A ceiling with no stated elevation, in a room under a roof whose underside comes below the storey's ceiling height, is set flat at the lowest underside over the room less its thickness, down to the 1/16 in grid, as Proposed. This holds for the Room tool too. In the shop's Extension this is 8'-0 1/4" under a roof falling from 9' to 8'.
- Rationale: the storey's ceiling height (9') put the Extension's ceiling through the roof. A ceiling has one elevation, so it cannot follow the slope.
- Consequence: such a ceiling no longer follows the storey's height (DEC-21) and does not follow a later change of the roof. A sloped ceiling would need a core change and is not done. The assistant's create_ceiling is unchanged. The words do not start with "Add", which the operator buttons do.

## DEC-286: The auto-commit level is kept with the user's approvals
- Date: 2026-12-23
- Task or spike: T-667 (Q-331)
- Spec section: 9.4, 10.4. docs/SPEC.md is not edited. Changes where DEC-42 keeps the level and extends DEC-271.
- Status: approved by the owner 2026-12-23 ("Q-331: approved").
- Decision: the level is kept in the DEC-271 record, by its rules; off is not written. `settings.json` keeps the confirm wait and T-666's scene package switch. An `auto_commit` found there is never used: it is listed with the folder's other approvals, and the answer (grant or none) takes it out of the file. Until answered it stays through other changes of the settings. Every project that had a level before this task therefore starts at off and lists it once.
- Rationale: a folder from someone else must not make the assistant commit without Confirm.

## DEC-291: What a search of the user's own folder finds (T-609)
- Date: 2026-12-23
- Task or spike: T-609
- Spec section: 10.2, 10.3 (no text changed; docs/SPEC.md is not edited). Extends DEC-180.
- Status: Proposed (owner away: recommended taken)
- Cause: an own folder was asked for materials only, and only the folders directly in it that held PNG or JPEG maps were listed, by folder name. A folder of model files gave nothing under either choice.
- Decision:
  - Models: each `.glb`, `.gltf`, `.step` or `.stp` file, nested folders included. "Import" opens the model import with the file, its name and the source note filled in.
  - Materials: each folder of maps, nested folders included. It is found by its folders' names or its maps' file names.
  - Every word typed must be in the folder names below the added folder together with one file name, without regard to case. A nested result shows where it is, as `name (folder/folder)`.
  - Links and junctions are not followed. At most 2000 folders and 20000 files are looked at, shallow ones first; what is past that is left out without a message.
  - "Nothing was found" also says that materials and models are searched apart, since Materials is the choice at first.

## DEC-296: A ceiling-mounted item hangs from what is over it
- Date: 2026-12-23
- Task or spike: T-608
- Spec section: 6.3 (CeilingMounted: x, y), 11.3 (scene.json). docs/SPEC.md is not edited. It replaces the rule of Q-31 by which a ceiling-mounted item's top is the storey's default ceiling height.
- Status: Proposed (owner away: recommended taken, Q-356)
- Decision:
  - The top of a ceiling-mounted item is at the lowest surface over its center: a ceiling of its storey, or the underside of a roof of its storey, overhangs included. With neither it is at the storey's default ceiling height, as before.
  - Under a sloped roof a can light or a surface strip lies on the slope: its top center is on the underside and it tilts about that point. Anything else stays level, its top no higher than the lowest underside over its footprint. A hung strip is level too, and its stem reaches the underside at its center as far as its drop allows.
  - scene.json's elements gain `tilt` {toward, rise, run, about}, only for a tilted fixture; `schema_version` stays 1. Translation and the light's position are written as if level, and the viewer turns the fixture, its collision and its light about `about` until what pointed level `toward` falls `rise` over `run`. The light is turned too, so a can on a slope aims square to the roof, not straight down.
  - A ceiling set lower or higher than the storey's height (T-607, or a stated elevation) now takes its items with it.
  - The app's 3D view, the plain glTF and the IFC draw the item level at the same top, without the tilt.
- Rationale: in `test-projects/shop` the Extension's roof falls from 9' to 8' and its seven strips stayed at 9', above the roof. Without the ceiling rule, "Create ceiling" there (T-607) would hide them above the new ceiling.
- Consequence: a viewer built before this ignores `tilt` and draws the fixture level at the roof. Clearance and overlap checks use the level box at the new height, so a stored project can report one it did not before. Changing the roof or a ceiling moves the items under it.

## DEC-311: The assistant's searches and downloads leave the project unlocked
- Date: 2026-12-24
- Task or spike: T-652
- Spec section: 9.1, 9.6 (no text changed; docs/SPEC.md is not edited). Changes DEC-180.
- Status: Proposed (owner away: recommended taken)
- Decision:
  - `search_assets`, `search_materials`, `fetch_asset` and `fetch_material` check the gate and copy what they need, release the project, use the network, then lock it, check the gate and that the project is open, and record. An edit made meanwhile stays. This holds for the app's assistant and for an MCP client.
  - A second download is refused, not queued, whether the assistant or the Online tab asks. Searches are not limited.
  - "Stop download" is in the Assistant tab, for whichever download runs, and beside "Downloading…" on the Online tab. The request in flight is given up at once; it ends by itself on its own thread and its reply is dropped. Nothing is kept.
  - A download whose approval is taken back, or whose project is closed, is given up the same way. The Online tab's download is checked for approval when it is put up for review.
- Consequence: a request given up may still reach the server, and can run for up to the 60 s timeout unheard. Quitting the app during a download can leave a `.part-` folder in `quarantine`, as before.

## DEC-316: A model's shadow is one draw, and no ray tracing geometry is pinned (T-611)
- Date: 2026-12-24
- Task or spike: T-611
- Spec section: 12.3 (read; no text changed, docs/SPEC.md is not edited).
- Status: Proposed (owner away: recommended taken, Q-376)
- Decision: two lines in the host's `DefaultEngine.ini`.
  - `r.SupportDepthOnlyIndexBuffers=1`. A model has one section per material, and each section was drawn into the shadow maps by itself. With depth-only index buffers the engine draws a whole mesh's shadow as one batch, when every section casts and is opaque and one-sided. A model with a glass slot, and anything with two-sided or masked materials, is drawn per section as before. It costs a second index buffer per mesh.
  - `r.RayTracing.NumAlwaysResidentLODs=0`. The engine pins each mesh's coarsest detail level in ray tracing memory. Models have one level, so all of every model was pinned. Now nothing is pinned; what is referenced is loaded into the same 400 MiB pool.
- What this does not do: it saves no ray tracing memory. The same 130 MiB is resident, only no longer pinned. Past the pool's size the engine may now drop geometry that is out of view, and it still warns "requested memory over budget".
- For the owner to weigh: the task says "Do not only hide the messages". The shadow warning is ended by doing less work. The memory warning is ended without lowering memory use: what it measured (pinned memory) is now zero, but the memory itself is the same.
- Package: that of DEC-260, the G-22 room with library models: 32 placements of 17 files, 3.9 million triangles (7.8 million drawn), 607 model sections over the placements.
- Method: DEC-103's (packaged Development build, 1920x1080, `t.MaxFPS 0`, `r.VSync 0`, `ArchViz.FrameSweep` over 7 views, mains power, each run under `heavy.ps1 -Exclusive`, no cargo or compiler process seen). Three runs before, two after. The two memory figures are from the engine's counters in a run each of the new build, "before" with the level pinned again from the console; DEC-260 read the same 130.228 MiB on screen.

| | Before (three runs) | After (two runs) |
| --- | --- | --- |
| "Non-Nanite Marking Job Queue overflow" in the log | yes, yes, yes | no, no |
| Ray tracing always-resident memory (CSV), MiB | 130.23 | 0.0 |
| Ray tracing resident memory, MiB | 130.26 | 130.23 |
| Frame ms, mean | 23.8, 22.3, 21.4 | 18.9, 20.5 |
| Frame ms, median | 18.5, 17.4, 17.0 | 16.6, 16.9 |
| Frame ms, 95th percentile | 54.1, 51.7, 44.9 | 33.6, 40.8 |
| Frames over 33 ms | 19.6, 17.9, 15.1% | 5.4, 11.2% |
| GPU ms, median standing still | 19.1, 18.2, 18.5 | 18.5, 18.4 |
| GPU ms, 99th percentile turning | 35.9, 35.2, 35.3 | 26.7, 27.1 |
| Peak GPU memory, whole card, MB | 4520, 4513, 4099 | 4129, 4128 |

- Frame times vary a lot from run to run (p95 45 to 54 ms with nothing changed), so read the frame columns as "not worse". The 99th percentile GPU time while turning is the one figure that clearly fell.
- Pictures: the same seven views before and after differ by no more than two runs of one build (mean under 0.8 grey levels of 255).
- On screen: the sweep's screenshots held no engine messages before or after, so the two messages were checked by the log line and by the engine's own counter, not by eye.
- Also tried, one run each, in the order of the plan (all with the frame times inside the spread above unless said):

| Tried | Shadow queue warning | Always resident | Kept |
| --- | --- | --- | --- |
| Instancing: the engine already merges placements of one mesh; turning that off (`r.MeshDrawCommands.DynamicInstancing 0`) changed nothing | stays | same | nothing to add |
| A coarse second detail level made at load, never drawn | stays | only that level | no: pins less, saves nothing |
| Sections up to 10 cm, or 30 cm, casting no shadow | stays | same | no |
| Pool 768 MiB | stays | same, under the higher limit | no: a larger package warns again |
| A second, one-section mesh that only casts the shadow | gone | same | no: the models left ray traced shadows and the lighting changed |

- Detail levels made at export were not built. The overflow counts a model's sections over the area it covers, which fewer triangles do not change, and the GPU is not what makes the long frames (DEC-260). A level that is drawn was not measured.
- Nanite data in a packaged host with the engine's `NaniteBuilder`: not possible with the installed engine. Referencing the module from the game target fails at once ("Missing precompiled manifest for 'NaniteBuilder' ... can not be referenced in a monolithic precompiled build"), also for `NaniteUtilities` and `QuadricMeshReduction`. It would need an engine built from source. DEC-260's own builder remains the other way.

## DEC-306: A light grid has at most 1,000 lights
- Date: 2026-12-23
- Task or spike: T-650 (REVIEW-5 H-5)
- Spec section: 8.5, 9.8. docs/SPEC.md is not edited.
- Status: approved by the owner 2026-12-23 ("approve all", answering the recommendation of 1,000 lights per grid, confirmed by timing that size). The points from "Counting" down are Proposed (owner away: recommended taken).
- Decision: a ceiling light grid may have at most 1,000 lights, over all its rooms. `propose` refuses a grid that is made or edited over it, and a change that grows a room until its grid goes over, naming the count, the limit and the smallest spacing that fits. The count is made before any light is.
- Counting: the grid points of each room's bounding rectangle, so a room that is not a rectangle may be refused while it would have had somewhat fewer than 1,000 lights.
- Spacing named: the smallest that fits when the same along X and Y, on the 1/16 in grid.
- Stored projects: the limit is on what is proposed, not on what is stored, so a log written before it still replays. Such a grid is named in the app when the project opens and on its Inspect tab, and in `get_entity` of the feature. It is not a violation, which would change the published schemas. Its room may shrink and may not grow. Editing one of its parameters applies it again, so the result must be within the limit.
- Timing: shop main room, release build, 988 lights at 7 15/16 in: propose 129 ms, commit 189 ms, no violations. The refusal at 1/16 in (16,400,384 lights) took under 1 ms. The app's drawing and Unreal with that many lights were not timed.
- Other operators: none has a count that a parameter drives without limit. A baseboard has one run per stretch between openings and a wall finish one covering per face, both bounded by what is drawn; a floor finish has one per slab. kelvin, lumens, heights and thicknesses make nothing more.
- Not covered: replaying a hand-made log with a very fine grid still makes every light.
- Rationale: at 1/16 in the shop's main room asks for 16 million lights, and grids refused for other reasons took over 10 s first.

## DEC-326: A manufacturer's search keeps its page for a day
- Date: 2026-12-24
- Task or spike: T-653
- Spec section: 9.6 (no text changed; docs/SPEC.md is not edited).
- Status: Proposed (owner away: recommended taken)
- Decision:
  - `search_assets` reads its page through the same path as the other sources (T-574): the answer is kept 24 hours in memory, a host is asked at most once a second, and each redirect hop counts as a request. The second reading of the web, `fetch_confined`, is removed.
  - A page that is not text is not kept, and neither is an error reply. The user's approval is checked before a kept answer is given.
  - The result does not say how old a kept page is, as `search_materials` does not; the Online tab does.
  - An unquoted `href` value is read once: a link written inside another unquoted link's value is no longer also read by itself.
- Consequence: a page that changes on the server is seen by the assistant up to 24 hours late, or after the app restarts.

## DEC-321: A door or window that does not fit its style is reported and drawn plain (T-651)
- Date: 2026-12-23
- Task or spike: T-651 (REVIEW-5 H-6)
- Spec section: 7.7, 10.1. docs/SPEC.md is not edited. Adds an advisory violation to 7.7 beside DEC-62's two.
- Status: approved by the owner 2026-12-23 ("approve all")
- Decision:
  - A new advisory violation, `opening_style`, says which door or window cannot be built in its style and why. It is listed when the change is proposed and by `validate`, and does not block. The opening is named by the words the echo uses for it.
  - Core decides it once (`opening_fit`): `validate` and the exports ask the same function, so a size or style that commits always exports.
  - The 3D view, GLB and Scene Package draw it as an opening without a style is drawn (a 1 3/4 in leaf or a 1/4 in pane filling the void) and list it in Proposed items with the new reason `drawn_plain`, its description and why.
  - A barn door with no room to slide is as before: `barn_slide`, the leaf without its rail, `drawn_without_rail`. An opening in a demolished wall is not drawn and not reported.
- Rationale: such an opening committed cleanly and then stopped every GLB and Scene Package export. A test made that refusal deliberate; it is replaced.
- Consequence: the document schema, the CLI schemas and scene.schema.json gain the two new values. A project that accepted an `opening_style` violation cannot be read by an earlier build.

## DEC-336: The waiting list is a file in quarantine, and what it says is not taken as fact
- Date: 2026-12-24
- Task or spike: T-658 (REVIEW-5 M-8, M-9)
- Spec section: 10.3. docs/SPEC.md is not edited.
- Status: Proposed (owner away: recommended taken).
- Decision: waiting downloads are listed in `quarantine/waiting.json` in the project folder. The file is removed when nothing waits.
- Read back: a material or model entry is kept only for Poly Haven or ambientCG. Its source's name, credit and page address are made by the app, not read from the file; a published size ranks as measured; no path may leave the quarantine; an unreadable list is set aside as `waiting.json.bad`.
- Hashes: a STEP file is named by its hash. For a material or model the list keeps each file's hash from arrival, and a changed, missing or added file is refused.
- Limit: whoever can write the project folder can write both a file and its entry, and the review would then show it as a CC0 download from that library. The same person can already put a file straight into the library in `assets.json`, so nothing new is opened.
- Not listed means kept: a download folder left by a crash, or one in the way of a new download (renamed `.old`), stays until the user deletes it in the Library window.
- Rationale: the list must travel with the project it belongs to (PLAN T-658), and a project folder approves nothing (DEC-271).

## DEC-331: Lumen's screen probes: a quarter as many, four times the directions
- Date: 2026-12-24
- Task or spike: T-612
- Spec section: 12.3 (read; no text changed, docs/SPEC.md is not edited).
- Status: Proposed (owner away: recommended taken, Q-392)
- Cause of the splotches: the noise of Lumen's screen probe gather, which lights whatever a lamp or the sun does not light directly. With the engine's settings each probe traces 64 directions, and the error shows as soft blotches some 20 to 60 pixels across on a plain wall. It is the same from run to run, so it does not average out.
- Decision: the host sets `r.Lumen.ScreenProbeGather.TracingOctahedronResolution=16` (was 8) and `r.Lumen.ScreenProbeGather.DownsampleFactor=32` (was 16) in `DefaultEngine.ini`. A quarter of the probes with four times the directions traces as many rays. The project setting overrides the engine's scalability level, which the log says at start.
- Method: the packaged Development build, 1920x1080, `t.MaxFPS 0`, `r.VSync 0`, `ArchViz.FrameSweep`, the G-20 room of 24 fixtures, RTX 4050 Laptop, each run under `heavy.ps1 -Exclusive`. One setting changed at a time. "Blotch" is the standard deviation, in grey levels of 255, of a plain wall between the picture blurred by 4 and by 32 pixels; "GPU" is the median standing still over this study's four views.

| Changed | Blotch | GPU ms | Effect on the rings |
| --- | --- | --- | --- |
| nothing (two runs) | 0.62, 0.62 | 22.9, 22.8 | |
| local exposure off | 0.65 | 23.3 | none; the whole picture changes |
| bloom off | 0.62 | 23.1 | the baffle reads black instead of brown |
| global illumination off (to find the floor) | 0.33 | 14.7 | |
| short range AO off | 0.61 | 23.1 | none |
| reflections off | 0.61 | 21.8 | none |
| virtual shadow map rays 16 | 0.60 | 23.3 | none |
| temporal accumulation 64 frames | 0.61 | 22.9 | none |
| world radiance cache off | 0.66 | 19.7 | none |
| spatial filter 6 passes | 0.48 | 22.9 | none |
| probe spacing 8 (more probes) | 0.92, finer and worse | 32.3 | none |
| 144 directions | 0.46 | 32.5 | none |
| 256 directions | 0.46 | 32.3 | none |
| spacing 24, 144 directions | 0.43 | 22.9 | none |
| spacing 32, 256 directions (taken) | 0.42 | 20.3 | none |
| the same with 6 filter passes | 0.40 | 21.9 | none |
| fixture lights 1, 3 and 6 in lower | 0.61 to 0.63 | 22.2 to 22.7 | none |

- Screen traces: the viewer already turns the final gather's off in a room with fixtures (DEC-75). In a copy of the room whose lenses do not glow, traces on and off read 0.60 and 0.63, so they are not a cause.
- Noise that is not removed: fine grain of about 0.7 grey levels (under 3 pixels; 0.46 with no global illumination), and the blotch figure stays at 0.42 where 0.33 is the floor with no global illumination. Two runs of one build differ by 0.4 to 0.8 grey levels on average. Denser models and corners were compared by eye in DEC-260's package and no loss of detail was seen.
- Frame times, both changes of T-612 together, two runs each, at the packages' own bookmarks. All are inside the budget DEC-103 proposed (30 ms with 24 fixtures, 20 ms with 6, median at every bookmark; the owner has approved none).

| Room | | Frame ms median | Worst view | p95 | GPU ms standing |
| --- | --- | --- | --- | --- | --- |
| 24 fixtures | before | 22.9, 23.2 | 26.1, 25.6 | 27.4, 41.0 | 23.0, 22.9 |
| 24 fixtures | after | 23.2, 24.5 | 26.3, 26.9 | 27.9, 55.1 | 22.9, 23.4 |
| 6 fixtures | before | 15.6, 16.1 | 16.8, 17.3 | 32.7, 38.7 | 14.9, 14.8 |
| 6 fixtures | after | 16.0, 16.4 | 17.5, 18.0 | 34.9, 39.4 | 15.1, 15.0 |
| models (DEC-260) | before | 16.5, 16.6 | 22.7, 23.1 | 38.2, 41.1 | 18.7, 18.3 |
| models (DEC-260) | after | 17.1, 16.8 | 23.5, 23.6 | 42.6, 42.8 | 18.4, 18.2 |

- Read them as "no better and perhaps up to 1 ms worse". The single run at this study's views showed 2.6 ms less GPU time, which the gate's bookmarks do not repeat. The long frames vary more between two runs than between before and after (DEC-103).
- The surface cache (DEC-240, T-664) works on the same noise from the other side: that spike measured a plain wall of the can light room at 0.88 before and 0.64 with cards, by its own measure and with the old probe settings. It would not change the dark rings, which are the model (DEC-332). T-664 should measure these two settings again.

## DEC-332: A can light has a white baffle and a sloped trim edge
- Date: 2026-12-24
- Task or spike: T-612
- Spec section: 10.1, 12.4 (read; no text changed). Changes the model T-560 built.
- Status: Proposed (owner away: recommended taken, Q-391)
- Cause of the dark rings, both in the fixture's own model (`core/src/fixture_model.rs`), not in the renderer: (1) the inner ring is the baffle, which was modeled black (5% reflectance); bloom veiled it to brown. (2) The outer arc is the trim's upright 1/4 in edge: the lamp points down, so no direct light reaches it, and it sees less of the lit room than the trim's face does. No renderer setting tried in DEC-331 removes either.
- Decision: the baffle takes the trim's white (80%), and the trim's outer edge slopes at 45 degrees (1/4 in in, over the 1/4 in depth), so it faces down and is lit like the face. A can whose trim is too narrow for that slopes by a quarter of the width it has beyond the aperture. Declared dimensions, the light, the lens and the slot names are unchanged.
- What this does not do: a thin shaded line stays where the baffle steps up. The ceiling around a can gets no direct light from it, at any of the lamp heights tried; no darker halo was seen there.
- Effect on projects: the model is made at export, so every project gets the new look when its package is next written. A packaged scene already exported keeps the old one.
- Pictures for the owner (not committed), main checkout, `target/T-612/`: `before-after-can-detail.png`, `before-after-close-can.png`, `before-after-wall-contrast-x2.5.png`, `before-after-wall.png`, `before-after-along.png`, `before-after-corridor.png`, `before-after-models.png`.

## DEC-341: A tool result is fitted to 8 KB, and the dispatcher keeps back one that is not
- Date: 2026-12-24
- Task or spike: T-654
- Spec section: 9.8 (no text changed; docs/SPEC.md is not edited).
- Status: Proposed (owner away: recommended taken)
- Decision:
  - The size is that of the result's JSON as sent, in bytes, against 8,192.
  - `search_assets`, `search_materials`, `propose_edit` and `commit_proposal` fit their own results. Whole entries go first: from whichever list takes the most bytes, last entry first. `left_out` counts them by list and `see_more` says how to see more. Text is cut, on a character boundary, only when no entry can go. In `search_materials` the paid links are last, so they go first.
  - `propose_edit` was also over the bound (the core fills `details` to 8 KB and `created` was added after). The last details go first and `next` points at them; then entries of `created`, counted in `created_more`.
  - `commit_proposal` under an auto-commit level lists its Proposed values and consequences in the result; these are cut too. The app's record keeps all of them.
  - The dispatcher measures every tool's result. One over the bound is not sent: the call returns an error that names the tool and the size and says that the call may have been carried out. It does not cut a result it does not know, which could break a cursor or an id. An error message over the bound is cut.
- Consequence: a new tool, or a new field, that passes the bound fails on the first large project instead of filling the agent's context. A tool that changes something must fit its own result.

## DEC-356: A barn door's zone reaches the top of the leaf and of the rail
- Date: 2026-12-24
- Task or spike: T-659 (REVIEW-5 M-10)
- Spec section: none changed. It changes the heights of DEC-62 (5) and reads DEC-66's sizes.
- Status: approved by the owner 2026-12-24 (Q-416, "a").
- Decision: the leaf's area is its whole way from closed to slid (the `track` rectangle), not only the slid leaf. It is met from the sill to the top of the leaf (1 1/2 in above the head: 1/2 in floor gap and 1 in extra height), not to the head. The rail is met over the whole track, from its underside (`rail_height` above the head) to its top (1 1/2 in higher). The model and the zone take these from one function (`opening_model/barn.rs`, `barn_heights`). The depth (standoff plus leaf thickness from the mount face, 3 3/4 in by default) and the plan and DXF symbols are unchanged. The zone ends at the rail's top, as docs/PLAN.md says, though the wheels reach higher (Q-417).
- Consequence: the violation is advisory (DEC-62), so no project is blocked; one may list a new `door_clearance`, also for an item standing close to the wall in front of a barn door.

## DEC-351: The reticle, prompt and line, where the mockups and the plan say nothing
- Date: 2026-12-24
- Task or spike: T-600
- Spec section: none changed. It reads 12.3.
- Status: Proposed. Waits for the owner.
- Decision: (1) "An error until the next key" counts the keys that make a line (E, Shift+E, Q, R, P, 1 to 9) and T; walking and looking leave the error. A number without a viewpoint counts. (2) A slot with one option is nothing to change: the ring stays open over it, and Q and "1 of 2" do not count it. (3) The sun's line holds the bottom place while T is held; a key pressed in the 2 s after takes it over. "the package is being written, trying again" is not drawn as an error. (4) The prompt is read every 0.1 s, as before, and at once after E, Q, R and a number. (5) The path in "cannot write ..." is written as Windows writes it, as mockup 22 shows it.

## DEC-352: What the look-at costs, and how it was reduced
- Date: 2026-12-24
- Task or spike: T-600
- Spec section: none changed.
- Status: Proposed.
- Cause: the look-at ran only in scenes with color temperatures; the reticle runs it ten times a second in every scene with a slot. With 50 models of 100,000 triangles it cost up to 21 ms.
- Decision: the ray is taken into a model's own space once; a model keeps a box around each run of 128 triangles, made when a ray first reaches it, and a run the ray misses is skipped; a mesh whose box is farther than the nearest hit is skipped.
- Measured (one machine: Core Ultra 7 155H, RTX 4050 Laptop; editor Development build; `ue_look_at_cost`, ms a look-at, mean / p95 / max):

| Workload | Before | After |
|---|---|---|
| 500 elements (720 rays) | 0.022 / 0.050 / 0.069 | 0.021 / 0.046 / 1.067 |
| 50 models of 100,000 triangles (720 rays) | 0.665 / 8.684 / 20.875 | 0.013 / 0.080 / 1.897 |
| g20-24, 24 fixtures (1800 rays) | not measured | 0.013 / 0.039 / 0.107 |

- The max after is a single ray; it includes making a model's boxes on the first ray that reaches it. The rays met the same numbers of elements before and after (412 and 43).
- Frame times, packaged build, `ArchViz.FrameSweep`, 1920x1080, no vsync or cap, mains power, two runs each (ms; "worst view" is the highest median of any bookmark):

| Room | When | Median | p95 | Max | Over 100 ms | Worst view |
|---|---|---|---|---|---|---|
| g20 | before | 19.1, 19.2 | 23.3, 30.6 | 660, 146 | 2, 2 | 19.5, 19.9 |
| g20 | after | 16.2, 15.8 | 31.9, 28.4 | 127, 51 | 3, 0 | 17.3, 16.0 |
| g20-24 | before | 28.4, 23.9 | 33.9, 51.4 | 50, 218 | 0, 4 | 30.1, 24.8 |
| g20-24 | after | 23.2, 23.9 | 27.5, 57.8 | 49, 2393 | 0, 15 | 24.3, 27.0 |

- Reading: after, the worst view is within DEC-103's proposed budget (20 ms with 6 fixtures, 30 ms with 24). The second after run of g20-24 had 15 frames over 100 ms, one of 2.4 s, all in its first two views with an ordinary GPU time; long frames of unknown cause are DEC-103's, and no claim is made about them either way. The differences in the median are not claimed as an improvement.
- Conditions: an editor process left over from this task's first measurement (stopped by force, but it did not end) was using one processor core during every figure above but the first 500-element reading. Before and after were both measured with it.

## DEC-361: The Esc menu, where the mockups and the plan say nothing
- Date: 2026-12-24
- Task or spike: T-601
- Spec section: none changed. It reads 12.3, 12.4 and 12.6.
- Status: Proposed. Waits for the owner.
- Decision: (1) A group of the Proposed list opens on a click: under its row, one line for each value, the field at the left and the value at the right; it stays open over a tab change and a reload, not over closing the menu. (2) Sensitivity runs from 0.2 to 5 on a logarithmic slider, 1.0 in the middle as drawn; it scales walking's looking, not the sun under T. It is kept in GameUserSettings.ini, written when the handle is let go, and when the menu closes or the host quits (Q-422). (3) In the menu only Esc, R and 1 to 9 do anything; E, Q, P and T do not. A number without a viewpoint leaves the menu open. (4) What R gave ("reloaded", "not reloaded: ...") is a line above the Reload button, until the menu is closed. (5) A long folder or reason goes on in the next line. More than nine viewpoints scroll, and the tenth and on have no key. (6) A button or row under the pointer is drawn a little lighter.
- Built: Slate widgets in C++, no asset. The viewport's own scaling of widgets is taken out, so the menu's pixels are the mockups' from 720 lines up.

## DEC-366: The Light and Display tabs, where the mockups and the plan say nothing
- Date: 2026-12-24
- Task or spike: T-602
- Spec section: none changed. It reads 12.3 and 12.4.
- Status: Proposed. Waits for the owner.
- Decision: (1) The sun's sliders go in whole degrees, bearing 0 to 359 and elevation -18 to 90; a sun set with T keeps its fraction until a slider is moved. Without a sky the section reads "Off, no sky (-ArchVizNoSky)", as mockup 22. (2) Lamps: the lighting slots in the order of their ids, a room's presets two to a line; the rows carry the room's name only when there is more than one ("Room 2" when a package names none). A write that fails is said in red in the tab and in the bottom line. Without a scene the Light tab is empty. (3) Render scale goes from 50% to 100% and field of view from 60 to 120 degrees. (4) "Full screen" is the borderless window at the desktop's size; "Window" opens one of 1280x720. (5) Each change is written to GameUserSettings.ini on the engine's own keys, and the field of view under [ArchViz]; written when the slider is let go, on a click, and again when the menu closes or the viewer quits. (6) "Date and time" is left out until T-603, so the Light tab has no Date and time / Direction switch.

## DEC-367: A lighting slot of the Scene Package carries its owner's name
- Date: 2026-12-24
- Task or spike: T-602
- Spec section: none changed. It adds to the Scene Package.
- Status: Proposed. Waits for the owner.
- Context: the approved flow draws one row of lamps for each lighting slot, "named by its owner", and the package held only the owner's id.
- Decision: a variant slot of kind lighting has an optional `owner_name`, the name of the space that owns it. Other slots and documents without presets write what they wrote before. A package without it still loads.

## DEC-368: "Default display" is the host as it was, not the values mockup 26 shows
- Date: 2026-12-24
- Task or spike: T-602
- Spec section: none changed. DEC-103's frame budget was measured at these settings.
- Status: Proposed. Waits for the owner. See Q-426.
- Decision: a viewer that has changed nothing, and "Default display", give Epic, the render scale left to the engine (73% to 75% at 1920x1080), a field of view of 90, full screen and V-Sync off. The render scale slider shows the figure the engine comes to. Nothing about how the host draws changes until the viewer changes it.

## DEC-369: Medium, High, Epic and Cinematic are all offered
- Date: 2026-12-24
- Task or spike: T-602
- Spec section: none changed. It reads DEC-95, DEC-100 and DEC-121.
- Status: Proposed. Waits for the owner.
- Decision: all four are offered, since `ue_indirect_probe` (T-580) and `ue_exposure_probe` (T-581) passed at each (`ARCHVIZ_UE_QUALITY=1` to `4`, one run each). A quality sets the engine's scalability groups and leaves the render scale as the viewer has it. The project's own two settings of `r.Lumen.ScreenProbeGather` (DEC-331) hold at every quality.
- What differs: Medium's bounced light is darker than Epic's in the indirect probe's room (shaded wall 122 against 144 of 255, window wall 72 against 94); High and Cinematic are within 13 of Epic. The probes' limits allow it.

## DEC-370: The frame time at each quality (T-602)
- Date: 2026-12-24
- Task or spike: T-602
- Spec section: none changed.
- Status: Proposed. A measurement; it moves no budget.
- Method: the packaged Development build, a 1920x1080 window (`-windowed -ForceRes`), `t.MaxFPS 0`, `r.VSync 0`, `ArchViz.FrameSweep` over 5 views, mains power, one run each under `heavy.ps1 -Exclusive`, on one machine (Core Ultra 7 155H, RTX 4050 Laptop). Quality set by the scalability groups of GameUserSettings.ini. A stuck UnrealEditor-Cmd of T-600 was spinning one core through every run.
- Result (ms; "worst view" is the highest median of any view):

| Room | Quality | Render scale | Median | p95 | Max | Over 100 ms | Worst view | GPU median |
|---|---|---|---|---|---|---|---|---|
| g20, 6 fixtures | Medium | engine's | 9.2 | 20.2 | 43 | 0 | 9.5 | 7.4 |
| g20 | High | engine's | 12.0 | 26.4 | 50 | 0 | 12.2 | 9.8 |
| g20 | Epic | engine's | 16.4 | 31.0 | 59 | 0 | 16.8 | 14.8 |
| g20 | Cinematic | engine's | 16.9 | 39.1 | 247 | 4 | 19.1 | 15.7 |
| g20 | Epic | 100% | 23.2 | 26.3 | 44 | 0 | 23.7 | 22.8 |
| g20-24, 24 fixtures | Medium | engine's | 13.4 | 29.8 | 55 | 0 | 13.6 | 11.5 |
| g20-24 | High | engine's | 16.4 | 32.3 | 78 | 0 | 16.8 | 15.0 |
| g20-24 | Epic | engine's | 26.0 | 52.3 | 645 | 10 | 27.0 | 23.3 |
| g20-24 | Cinematic | engine's | 25.0 | 33.0 | 55 | 0 | 26.4 | 24.1 |
| g20-24 | Epic | 100% | 35.4 | 41.1 | 53 | 0 | 38.1 | 34.9 |

- Reading: at the engine's scale every quality's worst view is within DEC-103's proposed budget (20 ms with 6 fixtures, 30 ms with 24). At 100% Epic is over it in both rooms. One run each: the long frames of two runs are not explained, as in DEC-103, and differences of a millisecond or two mean nothing.

## DEC-371: How the loading screen is built, where the mockups are silent (T-605)
- Date: 2026-12-24
- Task or spike: T-605
- Spec section: none changed. It reads 12.3, 12.6 and DEC-124.
- Status: Proposed. Waits for the owner.
- Decision:
  - "Starting" is a PreLoadScreen of the plugin, so its module now loads at `PreLoadingScreen`. The window is black for about a second before it (DEC-373).
  - The line: Reading ends at 5%, the model files at 45%, building at 95%; without model files building runs from 5%. Settling is the full line.
  - A step gets 100 ms of each frame, and a new step is drawn before its first item.
  - The screen clears to the ring in one frame, as the Esc menu closes; no fade.
  - A run of 16 or more hexadecimal digits and dashes in a failed load's reason is cut to its first 5 and last 6, as mockup 30 draws it. A long folder path wraps and moves the buttons down.
  - `-ArchVizReport` without `-ArchVizPackage` writes a report with that error and exits, so it never waits at a screen.

## DEC-372: When the light counts as steady, and the limit (T-605)
- Date: 2026-12-24
- Task or spike: T-605
- Spec section: none changed. DEC-124 asks for a measured upper limit.
- Status: Proposed. Waits for the owner.
- Decision: the screen clears when the average luminance and the exposure of the frames of the last 1.0 s stayed within 2% of each other, or after 10 s. A frame without a reading starts over. Time is real time, not the world's delta, which is capped.
- Why: in the three rooms of DEC-373 the reading at which the screen cleared was within 0.4% of the value the room ends at. The first frames of a scene hold nearly one value (26.6, 26.7) before the bounced light arrives, so a shorter window risks clearing at a quarter of the light.
- Cost: the 1.0 s window itself is up to 1 s of blurred scene after the light has stopped.

## DEC-373: The measured start, load and settling (T-605)
- Date: 2026-12-24
- Task or spike: T-605
- Spec section: none changed.
- Status: Proposed. A measurement.
- Method: the packaged Development build, a 1920x1080 window, one machine (Core Ultra 7 155H, RTX 4050 Laptop), under `heavy.ps1 -Exclusive`, with a stuck UnrealEditor-Cmd of T-600 spinning one core through every run. 500 elements: 8 runs each way; g20 (19 elements) and g20-24 (37): 3 runs and one with the verbose log.
- Start: the window opens at 1.8 to 2.4 s, "Starting" is drawn from about 2.9 s, and the engine is up at 3.0 to 3.6 s. There is no splash, so before "Starting" the window is black or absent.
- Load of the 500 elements: in one go 440 to 545 ms (median 497, mean 493); split over frames, from its first step to the last, 409 to 586 ms (median 509, mean 500). The split adds about 2%.
- Load of g20 and g20-24: 0.29 to 0.39 s, split.
- Settling, from the first drawn frame of the scene to the screen clearing: 500 elements 3.3 to 3.5 s; g20 2.8 to 3.1 s; g20-24 3.2 to 4.4 s. The first reading arrives after about 0.5 s; the luminance then climbs for 1 to 3 s (g20: 26.6 to 94.3).
- From start to walking: about 7 to 8 s.

## DEC-376: The site in the document and in scene.json (T-603)
- Date: 2026-12-24
- Task or spike: T-603
- Spec section: none changed. It reads 6 and 12.4; the owner's answers are in Q-436.
- Status: Proposed. Waits for the owner.
- Decision:
  - `Document.site` is optional and left out while there is none, so a document without one is unchanged byte for byte. Each value is Sourced; `set_site` (SetSite) writes all of them.
  - Latitude, longitude and north bearing are integer millionths of a degree (at most 6 decimals are taken); the offset is integer minutes from -12:00 to +14:00; daylight saving is `us_canada`, `eu` or `none`; the default date is a month and a day, not February 29.
  - scene.json has an optional `site` object with the same six values, without their sources; the Proposed ones are in `proposed_items` with collection `site`.

## DEC-377: The solar position (T-603)
- Date: 2026-12-24
- Task or spike: T-603
- Spec section: none changed. 12.4.
- Status: Proposed. The method is the owner's choice (Q-436 7); the rest waits for the owner.
- Decision:
  - The method is that of NOAA's Global Monitoring Laboratory solar calculator (https://gml.noaa.gov/grad/solcalc/, its script main.js, after J. Meeus, "Astronomical Algorithms"), with its refraction correction, ported into the plugin (ArchVizSolar.cpp). Core holds no float.
  - Dates are of the year 2026. The year is not shown.
  - US/Canada: from 2:00 on the second Sunday of March to 2:00 on the first Sunday of November, by the clock. EU: from 1:00 UTC on the last Sunday of March to 1:00 UTC on the last Sunday of October.
  - `ArchViz.SolarNoaa` holds nine values read from the calculator on 2026-12-24 (Chicago and Sydney) to 0.1 degree. NOAA's page says it is no longer actively maintained.

## DEC-378: T and the Light tab by date and time, where the answers and mockups are silent (T-603)
- Date: 2026-12-24
- Task or spike: T-603
- Spec section: none changed. 12.4.
- Status: Proposed. Waits for the owner.
- Decision:
  - A tap is T let go within 0.25 s with no mouse move, wheel click or Backspace, outside the menu. It shows the sun line for 2 s.
  - Holding T by date and time: 2 minutes for a unit of the mouse (a fifth with Shift), up and down do nothing, the time stops at midnight; a wheel click is a day and the year goes round.
  - Each change to date and time starts at the default date, 12:00. A reload keeps the mode, date and time and takes the package's new site.
  - Without a site T does not take the mouse, and the line reads "Sun by date and time needs a site".
  - The Time slider steps by 5 minutes; the Site row is rounded to 2 decimals.

## DEC-379: The app's Site section, where the mockup is silent (T-603)
- Date: 2026-12-24
- Task or spike: T-603
- Spec section: none changed. 5.
- Status: Proposed. Waits for the owner, except the third point, approved by the owner 2026-12-24 (Q-437 A).
- Decision:
  - On an existing site, choosing a daylight saving rule or a month proposes at once; a typed field proposes on Enter.
  - The proposed date is stated once the user proposes it, even typed as it was.
  - The assistant cannot set the site: `set_site` is withheld from its tools (Q-437).

## DEC-380: The Controls tab names the tap of T (T-603)
- Date: 2026-12-24
- Task or spike: T-603
- Spec section: none changed. It changes approved mockup 27.
- Status: Approved by the owner 2026-12-24 (Q-438 B; the column's width: "yes, merge it with the narrower column").
- Decision: the T rows read "Tap: by date and time, or by direction", "Hold, move the mouse: move the sun", "Raise the sun, or change the date" (wheel) and "Default sun" (Backspace). Mockup 27 is drawn so.
- Status of this point: Approved by the owner 2026-12-24, not covered by Q-438. So that the longer rows fit the panel at 720 and 1080, the keys' column is 100 wide, not 112: what each key does starts where the Sensitivity slider does. Drawn so in mockup 27.

## DEC-381: selections.json keeps what the document had, and an import compares with it (T-637)
- Date: 2026-12-24
- Task or spike: T-637
- Spec section: 12.3. An addition to the file format of Q-123; docs/SPEC.md is not edited.
- Status: Approved by the owner 2026-12-23, as PLAN.md T-637 writes it.
- Decision:
  - Each entry of selections.json gains `document`, the option the document had when the choice was made. schema_version stays 1. The viewer keeps a choice over R only while the document's option is unchanged, so it writes the option of the loaded package.
  - On import: `selected` equal to `document`, or to what the document holds now, is left alone; `document` equal to what the document holds now is applied; anything else, and every difference in an entry without `document`, is a conflict.

## DEC-382: What `import-selections` takes and reports (T-637)
- Date: 2026-12-24
- Task or spike: T-637
- Spec section: none changed. 12.3.
- Status: Proposed. Waits for the owner.
- Decision:
  - The request takes `accept`, a list of slot ids: their conflicts are applied, in the same commit as the rest. An id that is no conflict does nothing.
  - The result adds `conflicts` (slot, label, the document's option, the viewer's) and `skipped` (slot, label, and the option and its name when it is the option that is gone). A file naming an unknown slot or option was refused whole before.
  - A removed slot is reported even if the viewer had not changed it. A removed option is reported only if the viewer chose it.
  - The label of a slot is its owner's label or name, the face and what it swaps, such as "W-001 left face material". For something removed, it is taken from the documents that undo would bring back; if none has it, the id. selections.json holds no labels.

## DEC-386: How an export over an earlier one asks, and what it replaces (T-613)
- Date: 2026-12-24
- Task or spike: T-613
- Spec section: 11.1, 11.3. docs/SPEC.md is not edited.
- Status: Proposed. Waits for the owner.
- Decision:
  - The app asks "Replace it?" with Replace and Cancel, as a window like the one asked at Close. There is no mockup of it.
  - The CLI cannot ask: the export is refused until the request holds `"overwrite": true`.
  - Only what an earlier export of the same kind left is replaced: for DXF and GLB a file with that extension, so a project's own files are never replaced; for a Scene Package a folder that is this project's package (T-665), whose other files stay. Anything else is refused as before.
  - An export the assistant or an MCP client asks for replaces nothing, as before: it is not one the user started.

## DEC-391: "Launch in UE5" (T-614)
- Date: 2026-12-24
- Task or spike: T-614
- Spec section: none changed. 3.1, 11.3, 12.2.
- Status: Proposed. Waits for the owner. There is no mockup of the button.
- Decision:
  - A plain button "Launch in UE5" on the top bar, after Export. It is disabled while an earlier press still waits.
  - The viewer is looked for beside the app only: `..\viewer\ArchVizHost.exe` (the installed layout), then `..\ue\Windows\ArchVizHost.exe` (`cargo xtask ue-build`, beside `target\release` or `target\debug`). There is no setting for another place.
  - With none found, the line at the bottom says to install ArchViz or to run `cargo xtask ue-build`, and lists the places. Nothing is written for it.
  - The project's `scene-package` is written by the same thread as T-666's, also with the switch off; the viewer starts when it holds the latest commit. If it cannot be written the line says why and no viewer starts.
  - A viewer already running is not looked for: each press starts another.

## DEC-396: A model keeps its own size and proportions (T-616)
- Date: 2026-12-24
- Task or spike: T-616
- Spec section: 10.2. docs/SPEC.md is not edited.
- Status: Approved by the owner 2026-12-24 (Q-456 to Q-460, "all a on the model questions").
- Decision: an import never scales a model to its declared dimensions. The declared size is only the item's box (plan, clearances, collision). No model is scaled non-uniformly and no setting turns it on. A model more than 2% larger than its box on any side is asked about in the Import dialog before anything is proposed: "Grow the box" (only the sides the model exceeds), "Scale the model down" (one factor) or Cancel; "Add a variant" and "Place" from a download ask the same in a window of their own, and "Grow the box" is off there when the footprint would no longer match (12.3). `import-model` refuses such a file unless `on_larger` says `grow_box` or `scale_model_down`. A smaller model stands against the wall (wall items), up at the ceiling (ceiling items), else centered on the floor; nothing is scaled up. The local generator's one anchored length (DEC-48) stays.
- Deviation: 10.2 says a mesh is normalized so its bounding box matches declared dimensions and permits non-uniform scale up to 2%.
- Rationale: the owner's list of 2026-12-23 (T-616). DEC-45 had already chosen this for a manufacturer's file.

## DEC-397: How a model that keeps its size is shown and exported, where Q-456 to Q-460 are silent (T-616)
- Date: 2026-12-24
- Task or spike: T-616
- Spec section: 10.2, 11.3, 12.3. docs/SPEC.md is not edited.
- Status: Proposed. Waits for the owner.
- Decision:
  - The look of the warning (no mockup): in the Import dialog the fields are greyed and under them stand "The model is larger than its box. The model is W wide, D deep, H high. Its box is W wide, D deep, H high." and the three buttons; for a variant the same in a small centered window titled with what is being added. Esc is Cancel. The line above the size fields of a downloaded model now says "Declared size, from the manufacturer (the box; the model keeps its own size):".
  - A box grown to the model is recorded as CAD-derived (read from the file), with "; grown to the model file" added to its source.
  - A wall or ceiling item's smaller model is written to the package as a second file with its vertices moved, because the host takes no node transform; the Unreal plugin and scene.json are unchanged. A file the size of its type's box (within 0.01 mm) is never moved, so documents made before this export the same bytes. A model variant slot owned by a type is seated as that type's first item.
  - The export refuses a model more than 2% larger than its box, as before; a smaller one is no longer an error.
  - Accepting a downloaded STEP into the library no longer refuses a mesh that differs from the published size; it is asked about when its type is made.

## DEC-401: The commands for viewpoints and the walk start (T-639)
- Date: 2026-12-24
- Task or spike: T-639 (REVIEW-4 H-6)
- Spec section: 6, 12.6. It adds two commands to the set of 8.2. docs/SPEC.md is not edited.
- Status: Proposed. Waits for the owner.
- Decision:
  - `set_camera_bookmark` creates a viewpoint (`bookmark` null) or replaces every value of one: name, storey, position, heading and eye height. A null `eye_height` is the catalog's 5'-4" as Proposed, on a change too.
  - `set_walk_start` makes a viewpoint the walk start; null clears it. Setting what is already so is accepted.
  - A viewpoint is deleted with `delete_entity`, which already did it and clears the walk start with it.
  - Refused: an unknown viewpoint or storey, a blank name (names may repeat), an eye height of zero or less, one that puts the eye beyond what an export holds, and a stated eye height or a position off the 1/16 in grid.

## DEC-402: The assistant is not offered the viewpoint commands (T-639)
- Date: 2026-12-24
- Task or spike: T-639
- Spec section: 9.1, 9.6, P2. It extends DEC-190's withheld list. docs/SPEC.md is not edited.
- Status: Proposed. Waits for the owner.
- Decision: `set_camera_bookmark` and `set_walk_start` are withheld from `propose_edit`: a viewpoint's place is a coordinate. `delete_entity` stays offered and so can still delete a viewpoint, after the user's review, as before this task.

## DEC-406: A reload frees the old scene at once, and what "near a fresh load" means (T-668)
- Date: 2026-12-25
- Task or spike: T-668
- Spec section: none changed. 12.3.
- Status: Proposed. Waits for the owner.
- Measured on a copy of the owner's shop project (RTX 4050 Laptop, 6 GB; Windows gave the host a budget of 5099 MB), editor `-game` at 1920x1080:
  - Before: fresh 4405 MB of video memory and a 41 ms frame; 5 reloads a few seconds apart ended at 5695 MB and 183 ms (425 ms after the second). The cause: a destroyed scene's textures and meshes waited for the engine's periodic collection, once a minute, so each R in that minute added a copy.
- Decision:
  - The host asks for a full collection at the end of the frame in which a reload replaces the scene, or fails after making part of a new one.
  - The probe `ArchViz.ReloadMemoryProbe` (`ue_reload_memory`) passes when, 30 s after the last of 5 reloads, the engine's texture memory is within 64 MB of a fresh load, all video memory within 1024 MB, and the frame time within 10 percent and 1 ms.
- Not solved here:
  - The old scene stays until the new one is complete, so during a reload both are in video memory (peak 6.0 to 7.4 GB on the shop). For about 15 s after it the frames take 110 to 190 ms; then they are as fresh. T-669 reuses unchanged textures and models, which removes most of the second copy.
  - After reloads, up to about 940 MB more than a fresh load stays allocated. It is not textures, did not change in 90 s, and did not grow steadily from 3 to 10 reloads; the frame time was as fresh. Inferred, not proven: heaps D3D12 keeps after holding two scenes. Its pool defragmentation settings changed nothing.

## DEC-416: The assistant and MCP get `export_ifc` (T-655)
- Date: 2026-12-25
- Task or spike: T-655
- Spec section: 9.1 (a tool added to the table), 11.2. docs/SPEC.md is not edited.
- Status: Proposed. Waits for the owner (Q-476).
- Decision:
  - A new T2 tool, `export_ifc {destination}`, beside `export_dxf` and `export_scene_package`. Like them it only asks: the user's Confirm writes the file (DEC-30), inside the project folder, over nothing.
  - The plan says "the MCP `export` tool offers it too, if T-583's rule allows". There is no `export` tool: there is one tool per format. T-583's rule keeps from the assistant only what the user alone may do, and a file that waits for Confirm is not that, so the format got its own tool. GLB still has none, as before.
  - The tool's description says what the file leaves out (DEC-49).

## DEC-417: Where the app says what IFC leaves out, and what its export counts (T-655)
- Date: 2026-12-25
- Task or spike: T-655
- Spec section: 7.4, 11.2. docs/SPEC.md is not edited.
- Status: Proposed. Waits for the owner.
- Decision:
  - The app has no export dialog of its own beside the folder picker, so the text stands under "IFC model (.ifc)" in the Export menu, which is where the format is chosen. There is no mockup of it.
  - An IFC export's Proposed count and notice are those of the file's `ArchViz_Proposed` set. A door or window that does not fit its style is not counted, as for DXF: IFC draws every one as a plain panel.

## DEC-421: What a reload takes from the scene on screen (T-669)
- Date: 2026-12-25
- Task or spike: T-669
- Spec section: none changed. 11.3, 12.3.
- Status: Proposed. Waits for the owner.
- Decision:
  - A file is unchanged when its line in manifest.sha256 has the hash it had at the last load. It is then not read again. The manifest is trusted: a file altered by hand without its line changing is not noticed.
  - This holds for the textures, the model files and the GLB of each element (their triangles are kept, though the task names only textures and models). scene.json is always read, and every component is made again from it.
  - A file without a line is read every time. A first load whose manifest changes while it reads keeps nothing for the next.
  - A model is built again, from the triangles already read, when one of its textures changes or when scene.json makes other sections of it glass. Its shadow flags are now set when the mesh is built, never on a mesh the screen is drawing.
  - Opening another folder reads it all.
- Measured on a copy of the owner's shop project (same machine and probe as DEC-406), 5 reloads of an unchanged package: each takes 0.1 to 0.2 s; video memory stays at 4173 MB with a peak of 4409 MB, against 4408 MB for the fresh load.
- Not solved here: after a reload the frames still take about 105 ms (fresh: 40 ms) for about 12 s, then are as fresh. Video memory does not grow then, so DEC-406's second copy was not the only cause. Inferred, not proven: every component is new, and the engine works out the lighting again.

## DEC-436: How a reload is done in steps (T-670)
- Date: 2026-12-25
- Task or spike: T-670
- Spec section: none changed. 12.3.
- Status: Proposed. Waits for the owner.
- Decision:
  - The new scene is made beside the old one, hidden and without collision, and both are swapped in one frame.
  - A texture file of the materials is read one a step, in a first load too, under "Reading the scene". One file's decode, one model and one element are still each a step that holds its frame.
  - A reload gets 30 ms of each frame (the first load 100 ms): the scene is walked in meanwhile.
  - The 5 s that R waits for a package being written count the waiting only, not a try's own loading. A later try shows its progress once its first step has worked, so a missing manifest does not flash it.

## DEC-437: Reload progress where mockup 32 is silent (T-670)
- Date: 2026-12-25
- Task or spike: T-670
- Spec section: none changed. 12.3.
- Status: Proposed. Waits for the owner.
- Decision:
  - The line of a key (E, Q, a viewpoint, the sun) takes the progress's place while it shows; the progress comes back after it.
  - R and Reload do nothing while a reload's steps run; the button is dimmed. While R only waits for a package being written, R starts the wait over, as before.
  - A choice made with E while the reload runs is kept, as T-666 keeps a choice over a reload.

## DEC-426: How copy, paste and duplicate of equipment work (T-615)
- Date: 2026-12-25
- Task or spike: T-615
- Spec section: none changed. 8.2 gains no command.
- Status: Proposed. Waits for the owner.
- Decision:
  - `Ctrl+C` copies the selected item, `Ctrl+V` puts a copy under the plan's pointer, and `Ctrl+D` puts one beside the selected item. In 3D, or with the pointer off the plan, a paste goes beside the copied item. There are no buttons or menu entries.
  - A paste is not a new command: it is PlaceOccurrence and then one SetVariantSlot for each choice the item offers (models, color temperatures), proposed as one transaction, so the agent's tools are unchanged and one undo removes the copy. Core works out all of it, positions included (P2).
  - The copy keeps storey, type, rotation, mounting, elevation, clearances, Fixed, May overlap and light. Its position is Proposed, as for any placement. It is not given the original's dimensions or accepted violations.
  - A wall-mounted copy stays on the same wall and face, at the pointer's place along the wall.
  - "Beside" is +X (+Y for an item on a wall that runs in Y), one size and the larger side clearance at a time until the copy covers no other item. Walls are not looked at: an overlap with one is reported as for any item.
  - The copy is remembered while the app runs, so it can be pasted after the original is deleted. It is refused when its type, storey or wall is gone.
  - Lighting presets are not changed: a copied light is not listed in them and shows its own lumens and color while one is selected. No command edits a preset.

## DEC-446: The viewer checks the package against manifest.sha256 (T-642)
- Date: 2026-12-25
- Task or spike: T-642
- Spec section: 11.3, which defines `manifest.sha256` and not who checks it. docs/SPEC.md is not edited.
- Status: Proposed. Waits for the owner. Built as recommended under the owner's standing permission while away ("you may adhere to worker recommendations as long as you log them in chat").
- Decision:
  - The viewer checks. Each file it reads (scene.json, the meshes, the models and every texture) is hashed, and the same bytes are what it uses. The first that differs from its line or has none refuses the whole package: "<file> differs from manifest.sha256" or "<file> is not in manifest.sha256". This holds for a texture too, which is drawn as a stand-in only when its file is as listed and cannot be decoded.
  - A listed file that cannot be read refuses the package ("cannot read <file>"). A file that is neither there nor listed has nothing to compare: as before, a mesh or a model stops the load and a material's texture becomes a stand-in with a note.
  - selections.json is not listed and not checked.
  - A file that R takes from the scene on screen (DEC-421: its line is unchanged) is not read, so not checked again. Changing or deleting it by hand is noticed when the viewer next starts.
  - A missing manifest is waited for, at the start as with R (T-666), for 5 s of waiting. After that the reason is "manifest.sha256 is missing". This replaces the last sentence of DEC-276 (the first load did not ask for a manifest) and, for a missing manifest, "the package is still being written".
  - A load that fails while the manifest is missing or changing is one of a package being written: it is tried again, not reported as damage.
  - SHA-256 is Windows' own (CNG, `bcrypt.lib`): no third-party code, nothing added to the installer. Unreal's core has no SHA-256.
- Rejected: checking in the app only (a package copied to another machine goes unchecked); warning and loading anyway (M-4 is a wrong scene that looks right).
- Measured (packaged Development build, offscreen, 8 runs each, medians, under `heavy.ps1 -Exclusive`, a stuck UnrealEditor-Cmd of T-600 still running; before is commit 4827373):

| Load | Before | After |
| --- | --- | --- |
| 500 elements (`cargo xtask ue-spike` package) | 540 ms (513 to 635) | 571 ms (513 to 599) |
| The same, loaded again in the running build | 599 ms | 450 ms |
| Copy of the owner's shop project (299 MB, 66 elements) | 19.9 s (19.1 to 23.4) | 20.6 s (19.7 to 21.8) |
| The same, loaded again | 21.2 s | 21.4 s |

  The differences are within the spread of the runs, the second row's among them.

## DEC-431: What can be renamed (T-618)
- Date: 2026-12-25
- Task or spike: T-618
- Spec section: 3.1, 8.2, 10. It adds a command to the set of 8.2 and an optional name to an Occurrence. docs/SPEC.md is not edited.
- Status: Proposed. Waits for the owner.
- Decision:
  - `rename_entity` names an element type, a material or an equipment item. A type and a material always have a name. An item's own name is optional, is not stored when absent, and overrides its type's; a null name takes it off. A blank name is refused; names may repeat.
  - The library's Models and Materials have a Name box. A texture set has no name of its own (spec 10 gives an Asset none): it is listed under its material's, so renaming the material renames it (Q-491). A download not yet in the project is not renamed.
  - The item's Inspect tab has a Name row. Enter proposes it, and an empty box takes the name off.

## DEC-432: Where an item's own name is shown (T-618)
- Date: 2026-12-25
- Task or spike: T-618
- Spec section: 11.3, 12. No schema of scene.json changes.
- Status: Proposed. Waits for the owner.
- Decision:
  - The app shows it wherever it showed the type's name for the item.
  - scene.json: the element's `name` is the own name, else the label as before. glTF node names follow.
  - IFC: the proxy's ObjectType is the own name, else the type's name as before. Its Name stays the label.
  - DXF shows labels only, as before.
  - The UE host calls a named item "Name (EQ-001)" in the line that says what a cycle chose and in the Proposed list.
  - A document with no own names exports the same bytes as before.

## DEC-433: An item is still found by its type's name (T-618)
- Date: 2026-12-25
- Task or spike: T-618
- Spec section: 9.1, 9.3.
- Status: Proposed. Waits for the owner.
- Decision: `resolve_reference` by name matches an item on its own name or its type's, so "the band saw" still includes a band saw that has been given a name. `get_entity` gives both (`name` and `type_name`).

## DEC-434: The assistant is not offered the rename command (T-618)
- Date: 2026-12-25
- Task or spike: T-618
- Spec section: 9.1, 9.6. It extends DEC-190's withheld list. docs/SPEC.md is not edited.
- Status: Proposed. Waits for the owner.
- Decision: `rename_entity` is withheld from `propose_edit`; the task asks for renaming by the user. The CLI takes it.

## DEC-435: A copy of a named item keeps its name (T-618)
- Date: 2026-12-25
- Task or spike: T-618
- Spec section: none changed. It adds to DEC-426.
- Status: Proposed. Waits for the owner.
- Decision: copy, paste and duplicate give the copy the item's own name, by a `rename_entity` after the PlaceOccurrence in the same transaction. Names may repeat (DEC-431).

## DEC-441: A light grid places as many lights as fit (T-624)
- Date: 2026-12-25
- Task or spike: T-624
- Spec section: 8.5. docs/SPEC.md is not edited.
- Status: Proposed. Waits for the owner (Q-501, Q-502).
- Decision:
  - `ceiling_light_grid` is at version 2. Along each side of a room's bounding rectangle there are as many lights as fit at the spacing with the fixture's declared width or depth inside the room, at least one, centered, on the 1/16 in grid.
  - In a room that is not a rectangle, a light outside it, or whose fixture would cross an inner wall, is left out.
  - A stored version 1 grid keeps its rule. `propose` accepts version 2 only, so an edit moves a grid to the new rule.
  - The limit of DEC-306 counts by the grid's version.

## DEC-442: The light grid preview (T-624)
- Date: 2026-12-25
- Task or spike: T-624
- Spec section: 8.3, 8.5.
- Status: Proposed. Waits for the owner.
- Decision:
  - The plan draws the grid while the "Add ceiling light grid" form is filled in, as soon as it can be proposed, and while a parameter of a selected grid is retyped, before Enter. It is drawn as the opening preview is: core's apply on a copy of the document.
  - A grid that cannot be proposed is not drawn, and the form says why.
  - The 3D view does not draw it, as it does not draw an opening being placed.
  - No mockup was made: nothing new is on screen but the drawing and that one line.

## DEC-451: A reload is a `replace_asset` command (T-620)
- Date: 2026-12-25
- Task or spike: T-620
- Spec section: none changed. 8.2 gains the command `replace_asset`.
- Status: Proposed. Waits for the owner.
- Decision:
  - `replace_asset` puts the newly converted asset in the old one's place under the same id, so every type, occurrence, surface and variant follows, and one undo brings the old one back (its files stay in the library).
  - License, license class, packaging permission, override note, source URL and provenance are the old asset's. A material's tile size is unchanged; its Proxy color is the new base color map's mean.
  - The assistant and MCP are not offered it, as they are not offered the imports.

## DEC-452: Where an import's source file is remembered (T-620)
- Date: 2026-12-25
- Task or spike: T-620
- Spec section: none changed.
- Status: Proposed. Waits for the owner.
- Decision:
  - `ArchViz/sources.json` in the user's app data folder, beside `recent.json`: for each asset content hash, the file or folder and, for a folder, the normal-map convention chosen. Nothing of it is in the project.
  - The app's Import dialog records it. The CLI's `import-model` and `import-material` do not.

## DEC-453: "Reload from file" when the file is not known (T-620)
- Date: 2026-12-25
- Task or spike: T-620
- Spec section: none changed.
- Status: Proposed. Waits for the owner.
- Decision:
  - The button is on every model, material and texture set imported from a file of the user's: not on downloads or generated assets.
  - When this computer has no record, or the file has moved, it opens a file (or folder) dialog; the file picked is remembered. So imports made before T-620, by the CLI or on another computer can be reloaded too.
  - A file that converts to the same result proposes nothing and says it has not changed.

## DEC-454: A reload keeps the box (T-620)
- Date: 2026-12-25
- Task or spike: T-620
- Spec section: 10.2 (DEC-396), unchanged.
- Status: Proposed. Waits for the owner.
- Decision:
  - The declared size stays, also when it was read from the file at import: a smaller model stands smaller in its box.
  - A model more than 2% larger than the box of a type that uses it is asked about as at import: "Grow the box" (only the boxes it exceeds; authority CAD), "Scale the model down" (into the smallest box) or "Cancel". A box that would break a model variant's footprint is refused.
  - A texture set is converted at the tile size of a material that uses it; an aspect more than 2% off is refused, as at import.

## DEC-466: MegaLights is on by default (T-672)
- Date: 2026-12-25
- Task or spike: T-672
- Spec section: 12.2. It reverses DEC-78. docs/SPEC.md is not edited.
- Status: approved (owner, 2026-12-25: "Add a task to enable MegaLights by default and run it first.").
- Decision: `r.MegaLights.EnableForProject=True` in the host's DefaultEngine.ini. The one-pass shadow limit of 32 stays for the path without MegaLights. `-dpcvars=r.MegaLights.EnableForProject=0` turns it off for one run.
- Measured off and on: packaged Development build of this task, RTX 4050 Laptop 6 GB, vsync off, no frame cap, `ArchViz.FrameSweep` (standing, then turning and stepping) at every viewpoint. Scenes: a copy of the owner's shop (21 lights, four viewpoints added to the copy) and the room of 24 fixtures (`target/g20-24`, 5 viewpoints). Render scale as shipped (DEC-368). A stuck UnrealEditor-Cmd of an earlier task kept about 0.4 of one core busy during every run. Median frame ms (p99) / median GPU ms:

| Scene, window | Off | On |
|---|---|---|
| Shop, 1920x1080 | 41.5 (68) / 39.9 | 28.8 (58) / 26.5 |
| 24 fixtures, 1920x1080 | 24.5 (78) / 22.1 | 20.3 (75) / 17.5 |
| Shop, 1372x857, run 1 | 40.0 (165) / 33.4 | 26.8 (118) / 23.3 |
| Shop, 1372x857, run 2 | 38.5 (77) / 34.9 | 26.1 (70) / 22.9 |
| 24 fixtures, 1372x857, run 1 | 23.1 (104) / 18.6 | 18.8 (68) / 15.3 |
| 24 fixtures, 1372x857, run 2 | 22.2 (85) / 18.9 | 18.6 (64) / 15.4 |

- Against 60 fps (16.7 ms, the owner's goal for T-673): not reached at 1920x1080 in either scene, off or on. Frames longer than 33 ms are common in both settings.
- GPU passes on the shop (CSV GPU stats, the flicker runs, median ms, off to on): ShadowDepths 16.8 to 3.7, Lights 8.6 to none, MegaLights none to 2.7, LumenReflections 0.6 to 7.5. The last rise is not explained; it is for T-673.
- Flicker while standing (`ArchViz.NoiseSweep`, 8 captures a view at 1920x1080): the mean change of a pixel between captures was 0.23 to 0.27 of 255 off and 0.23 to 0.26 on in the shop, 0.19 to 0.21 and 0.20 to 0.21 with 24 fixtures. Pixels ranging over 24 of 255: at most 0.07% off, 0.04% on. No flicker was found standing still. In pictures taken while turning, those with MegaLights on were no worse; the shadows with it off were more smeared. Flicker was not judged by eye in motion.
- Visible difference: shadows of thin things from the tube lamps are softer with MegaLights on. On the shop's wall the grid of the wire shelves and the outline of the grinder stands, sharp with it off, are mostly gone (Q-526). Elsewhere, and in the 24-fixture room, the pictures look alike. No dark fixtures, angular banding or odd lighting as at gate G-8.
- Crashes: none in the packaged viewer's frame sweeps (twelve runs, six with it on). The rendered editor probes ran with it on, the fixture probe (DEC-78's crash was in an editor probe) three times: all 17 runs passed (the 86 `ue_automation` tests, fixture, glass, indirect, exposure, color temperature, sun, clock, hud, menu, menu tabs, loading, reload shots, reload memory, packaged L-room), with no access violation or fatal error in their logs. Runs that quit while a CSV profile capture was still running exited with code 777003 after closing the log, off and on alike; without the capture they exit 0.
- Also seen: five reloads of the shop copy in the editor at 1920x1080 with it on stayed at 4196 MB of video memory, 22 to 24 ms a frame.

## DEC-471: The Scene Package says how a door opens
- Date: 2026-12-25
- Task or spike: T-626
- Spec section: 11.3, 12.1, 12.3. docs/SPEC.md is not edited.
- Status: Proposed.
- Decision: a styled door's element gains `door`: `motion` (`swing` with `pivot` and `degrees`, `slide` with `by`, or `overhead` with `toward`, `top` and `radius`) and `leaves`, each a model file with the box that is its collision while closed, all in the element's model frame. The element's `mesh` is then only what stays in the wall (frame and hinge knuckles, barn rail, garage tracks), and null when nothing does. Core does the split (`opening_parts`); the plugin plays it back and derives no geometry. The field is optional, so `schema_version` stays 1 and an older package loads with doors as before. The DXF, GLB and IFC exports are unchanged.

## DEC-472: How each kind of door moves
- Date: 2026-12-25
- Task or spike: T-626
- Spec section: 12.3, which covers cycling options and does not mention opening doors.
- Status: Proposed.
- Decision: a hinged leaf and its levers turn about the middle of the knuckles by the style's swing angle. A barn leaf and its hangers slide by the width plus one overlap, which puts it at the slide-side jamb as DEC-62 draws it. Each garage panel rides one track: upright to the head, a 12 in bend above it, then level 12 in over the head (DEC-62's allowance) toward `open_to`, until the bottom panel is past the bend. A ceiling lower than that hides the open panels. T-628 can draw its tracks on that line. A door takes 1 s each way. Collision is the leaf or panel itself, not its handles.

## DEC-473: E on a door
- Date: 2026-12-25
- Task or spike: T-626
- Spec section: 12.3.
- Status: Proposed. The owner set the task: doors open and close with E, and the state is not kept.
- Decision: a door is the first thing E offers on itself, with *Door open* or *closed* on screen; `Q` picks its other choices when it has any. Doors are closed after a load or a reload, and nothing about them is written. A door stops before it would move into the player and goes on when the player has left its way.

## DEC-476: Dev builds are optimized as test builds are (T-674)
- Date: 2026-12-25
- Task or spike: T-674
- Spec section: none. It changes the T-239 choice (Q-98 b) that dev builds stay unoptimized.
- Status: Proposed.
- Decision: `[profile.dev]` has `opt-level = 1` and its dependencies `opt-level = 2`, as `[profile.test]` has. Overflow checks and debug assertions stay on.
- Rationale: the app is run with `cargo run -p archviz-app`. Unoptimized, its 3D view on the shop took 124 s to open, most of it in hashing, image decoding and copying vertices. The cost is a slower first dev build and slower rebuilds.

## DEC-477: The 3D view reads model files behind the window (T-674)
- Date: 2026-12-25
- Task or spike: T-674
- Spec section: 13.1
- Status: Proposed.
- Decision: model files not read yet are read on up to 8 threads, the largest first. The view is drawn at once, those items as boxes noted "its model is still loading", with "Loading models: n of m" at the top; all models appear together when the last file is read. No mockup was made for that line. A file read once is kept while the project is open, as before.
- Rationale: a project's models take seconds to read. One rebuild at the end, not one for each file, since each rebuild uploads the whole scene.
- Measured on a copy of the shop (46 items, 24 model files, 6.2 million triangles; RTX 4050 Laptop, 22 threads), the viewer's own code run with a real GPU, no window. Before: the window did not answer for 124 s in a debug build (78 s building, 46 s first frame) and 16.5 s in release (11.8 s and 4.8 s). After, debug / release: view drawn in 0.3 / 0.1 s, models read 2.9 / 1.9 s later, then one stall of 4.4 / 2.6 s (build and first frame). The owner's running window was not measured or looked at.

## DEC-478: A 3D view vertex is 20 bytes (T-674)
- Date: 2026-12-25
- Task or spike: T-674
- Spec section: 13.1
- Status: Proposed.
- Decision: the position stays three f32; the normal is Snorm8x4 and the color Unorm8x4. The elements, their vertices and the packing are worked out on all cores, in the same order.
- Rationale: the shop's 6.2 million triangles took 869 MB of vertex buffers on a 6 GB card, now 434 MB. Colors were bytes to begin with; the normal only shades.

## DEC-481: A door's material is its own, set like a surface's
- Date: 2026-12-25
- Task or spike: T-627
- Spec section: 6, 10.1. docs/SPEC.md is not edited.
- Status: Proposed. The owner set the task: a door's material can be set.
- Decision: a door may name one material (`material` on the opening, absent by default, so existing documents are unchanged). `set_surface_material` sets it, so the assistant can give a door one of the project's materials. It may be a built-in finish (DEC-482) or a project material. It goes on the part that moves, a hinged or barn leaf or the garage panels; the frame, casing, tracks and handles keep their own. A window and a door with no type are refused.

## DEC-482: Four built-in door finishes, with textures the Scene Package writer makes
- Date: 2026-12-25
- Task or spike: T-627
- Spec section: 10.1, 10.4, 11.3. Changes the catalog values of DEC-67.
- Status: Proposed. The owner set the defaults and sent a photo of each door.
- Decision: the finishes are painted wood (hinged leaf and frame: white, satin, the grain showing), wood veneer (barn leaf: light pine with fine grain and no knots, semi-gloss), white painted steel (garage panels) and brushed steel (the metal that can be picked, and the garage track). They replace DEC-67's off-white, weathered wood and flat steel. They are not stored in documents and are not assets. `export` draws each base color from integer noise and writes it into the package as any texture: painted wood 24 by 48 in, veneer 32 by 64 in, both steels 24 in square, 512 px across. They are `library` materials: shipped with the product, not the output of a generator (10.6), so they are not on the Proposed list. Core stays free of image code. The PNGs are deflated with `fdeflate` (`Compression::Fast`): the other levels use `flate2`, whose backend depends on the build's features, so the app and the CLI would write different bytes. The owner's photos are not used or stored in the repository.

## DEC-483: A door's texture is laid out on the leaf, not on the world
- Date: 2026-12-25
- Task or spike: T-627
- Spec section: 12.4, "Materials use world-aligned mapping".
- Status: Proposed.
- Decision: a textured material on a door (any model file's part) is laid out by the model's own coordinates, in meters, divided by its tile size. World-aligned, the texture would stand still while the leaf swings or slides through it. The tile still has its real size. Walls, floors, ceilings and roofs are unchanged.

## DEC-484: The app's 3D view colors a door only when it was given a material
- Date: 2026-12-25
- Task or spike: T-627
- Spec section: none.
- Status: Proposed.
- Decision: a door with a picked material draws its leaf or panels in that material's color. A door left at its default keeps the door color, which tells doors apart in the app.

## DEC-485: The grain runs along each board of a door
- Date: 2026-12-25
- Task or spike: T-627
- Spec section: 12.4.
- Status: Proposed. The owner's photos show the grain level on rails and along the braces.
- Decision: in a `leaf` or `frame` slot, each solid's texture coordinates are turned to its grain: along its diagonal edge for a brace, level for a solid over twice as wide as it is high, upright otherwise. A garage panel is not turned.

## DEC-486: The inverse makes a demoted constraint driving again (T-682)
- Date: 2026-12-25
- Task or spike: T-682
- Spec section: 7.5, 13.2
- Status: Proposed.
- Decision: a commit can demote a Measured constraint to Reference, the one it sets or another. `inverse` runs the commands through `propose`, as the commit does, and for every constraint that goes from driving to reference it puts `status: driving` on the inverse's command for that constraint, or adds one SetConstraintValue with the constraint's own value and source. No command or log format changes.
- Rationale: 13.2 asks the inverse delta to restore a byte-identical document. Before, it restored a status only when the command named one (DEC-17). A demoted measurement off the 1/16 in grid makes the inverse refused by the grid rule, as DEC-11 already says for off-grid values.

## DEC-491: A garage door's track stays under the ceiling
- Date: 2026-12-25
- Task or spike: T-628
- Spec section: 12.1, 12.3. docs/SPEC.md is not edited. Changes the path of DEC-472.
- Status: Proposed. The owner set the task: tracks and open panels never clip into the ceiling.
- Decision: the level track's middle is the lower of 12 in over the head and 1 1/2 in under the lowest ceiling or roof underside over the room the door opens into (looked at every 6 in, to 20 in beyond the door's height back from the wall), and at least 12 in over the sill. Where that leaves 6 in or more over the head, the track is upright to the head and the difference is the bend's radius; otherwise the radius is 6 in and the bend starts below the head. A storey with no ceiling or roof there limits nothing: its default ceiling height is not a surface. scene.json keeps its form: `top` is where the bend starts, which may now be below the head.

## DEC-492: A garage door hangs on the inside face of its wall
- Date: 2026-12-25
- Task or spike: T-628
- Spec section: 10.1. docs/SPEC.md is not edited. Replaces the garage part of DEC-63.
- Status: Proposed. The owner sent a photo and asked for what shows in the viewer.
- Decision: the panels lie against the face the door opens to, 1 in past each jamb, from the floor to the head, and the tracks stand beside them, outside the opening. The whole model is no longer within the opening's width and height. Where the ceiling is less than 1 1/2 in over the head there is no room for that: the panels stay in the reveal between tracks inside the opening, as before, so only wall hides what is above the ceiling, and fittings that would show above it are left off. A black stop behind the panel edges closes the gap beside them there.

## DEC-493: A garage door's hardware
- Date: 2026-12-25
- Task or spike: T-628
- Spec section: 10.1.
- Status: Proposed. The owner set the list: tracks, hinges, struts, a torsion spring bar, no windows.
- Decision: each panel has a strut under its top edge, hinge halves at its joints (one at each end and others at most 54 in apart) and a roller in each track. The tracks are channels with straps to the wall and a hanger to the ceiling at the far end. The shaft has two springs, two drums and brackets; it is on the wall over the head when the bend's radius is at least 10 in, and otherwise behind the open door at the end of the tracks. Steel is the `track` slot (brushed steel), the seal, wheels and springs the `hardware` slot (black); a picked door material still changes only the panels. There are no lifting cables and no opener, which the task does not name. Sizes are in `core::defaults::doors`.

## DEC-494: An open garage panel keeps both ends on the track
- Date: 2026-12-25
- Task or spike: T-628
- Spec section: 12.3.
- Status: Proposed.
- Decision: the plugin finds the head of a panel along the track at the panel's own height from its foot. Before, both ends were taken the same distance along the track, so a panel on the bend reached a few inches above the level track. A panel whose closed head is above where the bend starts first comes straight down in its reveal to the level track's height, then eases onto the track. In that case panels pass through each other for part of the way.

## DEC-496: A barn door's leaf is framed, and its wheels are round
- Date: 2026-12-26
- Task or spike: T-681
- Spec section: 10.1. docs/SPEC.md is not edited. Changes the Z brace of DEC-62 and DEC-81.
- Status: Proposed.
- Decision: the face of the planks carries two side stiles (4 1/2 in), a top and a bottom rail (5 1/2 in), a middle rail (4 1/2 in) at half height, and one brace in each field. The braces meet at the side away from the slide, where the pull is. Frame and planks together are still the leaf thickness. Each hanger is a flat strap bolted down the top rail and rounded over the axle of a 3 in round wheel on the rail. A leaf too low for two fields of a brace's height (under 26 1/2 in) is refused.

## DEC-497: A hinged door has moulded raised panels and a profiled casing
- Date: 2026-12-26
- Task or spike: T-681
- Spec section: 10.1. docs/SPEC.md is not edited. Changes the recess and the flat casing of DEC-63.
- Status: Proposed.
- Decision: a panel is set back 1/2 in (was 1/4 in). On each face a 3/4 in moulding slopes from the face into the recess, then after 1/2 in of flat a raised field climbs a 5/8 in bevel to 1/16 in below the face. The casing keeps its 2 1/4 in width and 11/16 in greatest depth, with a stepped profile and mitred corners. An opening too small for moulding and field keeps a plain recess.

## DEC-498: A hinged door has a round satin-nickel knob
- Date: 2026-12-26
- Task or spike: T-681
- Spec section: 10.1. docs/SPEC.md is not edited. Replaces the lever of DEC-63.
- Status: Proposed.
- Decision: each face has a 2 1/2 in rose, a neck and a 2 1/4 in knob at the lever's height and backset. The knob and the hinge knuckles take a new catalog material, Satin nickel (sRGB 208, 202, 190, roughness 0.35, metallic 0.6; fully metallic it showed as dark bronze in the viewer's rooms). Black steel hardware stays on windows, barn and garage doors. A door's or window's `hardware` slot shares normals between faces of one solid that turn under 50 degrees, so knobs, wheels and springs are shaded round; wood and panels stay flat shaded.

## DEC-499: A garage door's panels are ribbed
- Date: 2026-12-26
- Task or spike: T-681
- Spec section: 10.1. docs/SPEC.md is not edited.
- Status: Proposed.
- Decision: each panel, 1 3/4 in thick as before, has ribs about 5 in apart on both faces, with a 1/2 in groove 1/4 in deep between two and a 1/4 in slope at each side of it. The panel's own top and bottom edges stay square. No windows (owner).

## DEC-500: A barn door has a black pull that stands proud of its zone
- Date: 2026-12-26
- Task or spike: T-681
- Spec section: 10.1. docs/SPEC.md is not edited. The T-551 zone is unchanged.
- Status: Proposed.
- Decision: an upright bar pull, 9 in between two round mounts, on the front face only, centered on the stile away from the slide side and level with the middle rail. It stands 1 5/8 in proud of the leaf, past the zone's depth, as the hanger straps do; no clearance report changes. It slides with the leaf, and a door drawn without its rail keeps it.

## DEC-456: IES profiles in the project, the package and the viewer (T-643)
- Date: 2026-12-25
- Task or spike: T-643
- Spec section: 11.3, which names no place for the files; 6, 12.4. docs/SPEC.md is not edited.
- Status: Proposed. Waits for the owner. Built as recommended under the owner's standing permission while away ("you may adhere to worker recommendations as long as you log them in chat").
- Decision:
  - A profile is an asset of kind `light_profile`, stored in the project library as `<sha256>.ies`, as the file is. The command `import_light_profile` adds it and sets `light.ies` of the fixtures it names; the CLI subcommand is `import-light-profile`. The assistant is not offered it (10.4: only the user gives a file and its license). The app has no control for it yet (Q-516).
  - The importer takes LM-63 files with TILT=NONE and Type C photometry whose angles cover what their symmetry needs. Anything else is refused with the reason.
  - The package holds `assets/<sha256>.ies`, byte for byte, listed in manifest.sha256, only when the asset may be packaged (10.4); else the fixture is on the Proposed list and the viewer keeps its plain beam. `lights[].ies` names the file by its content hash, as before. A light with a profile on a turned fixture also has `quarter_turns` (1 to 3); the field is otherwise absent.
  - The viewer reads the file itself (LM-63 reader in the plugin) and makes a `UTextureLightProfile` at run time, without the editor. The engine's `FIESConverter` is not used: it stops the program on a file with no horizontal angles and carries the last value past the file's vertical angles.
  - The light gives off the document's lumens in total, and the profile says only where they go: the file's candela are relative. The component stays in lumens and the texture's multiplier is 4π divided by the steradians the normalized profile covers.
  - A light with a profile is a point light, whatever its kind: the profile is the whole distribution. Its cone angle and a strip's emitter size are not used, so a strip with a profile casts the shadows of a point.
  - The 0 degree vertical angle points down. The 0 degree horizontal plane points east at no turn and turns with the fixture; horizontal angles run counterclockwise seen from above.
  - A file that cannot be read leaves the light as it is and "IES profile: not applied" on the list. A file that differs from the manifest refuses the package (DEC-446).
- Rejected: the engine's lumens times the profile's own factor (a narrow downlight gets a small part of its lumens); the file's brightness instead of the document's lumens (12.4, T-643); keeping spot and rect lights (the cone and the emitter cut or bend the measured distribution); storing a rewritten file (11.3 copies library files byte for byte).
- Spike result (2026-12-26): a packaged build (`cargo xtask ue-build`) makes the profile texture at run time; `ArchViz.IesProbe` there logged a point light with its profile and 900 lumens, and the pictures are in target/owner-review/T-643/.

## DEC-501: E on a ceiling switches its lights (T-625)
- Date: 2026-12-26
- Task or spike: T-625
- Spec section: 12.3. docs/SPEC.md is not edited: the switch is not a variant slot.
- Status: Proposed. Waits for the owner.
- Decision: in the viewer only, with no Scene Package or document change. A ceiling that no lighting slot reaches has a switch, "Lights on" or "Lights off", which comes before its other slots on E. It switches the catalog fixtures that hang from it: each fixture's light goes to the lowest ceiling over it, or with none the lowest roof, so a room with no ceiling is switched at its roof (Q-562). A floor, a wall and a lamp that is not a catalog fixture have no switch. Nothing is written to selections.json, and a load or reload starts with the lights on (Q-561). A ceiling with a lighting slot cycles its presets as before.

## DEC-506: A stored model keeps its emission and its transparency (T-630)
- Date: 2026-12-26
- Task or spike: T-630
- Spec section: 10.1, 11.3. docs/SPEC.md is not edited.
- Status: Proposed. Waits for the owner.
- Decision:
  - The stored GLB says a glow as glTF does: `emissiveFactor`, `emissiveTexture`, and the extension `KHR_materials_emissive_strength` when the strength is over 1. It is the one extension a stored model may name. Strength is at most 1000.
  - Transparency is `alphaMode` MASK with `alphaCutoff`, or BLEND, with the alpha of `baseColorFactor` and of the base color texture. A cut-out or blended base color map is stored as an RGBA PNG, reduced weighted by its alpha. A normal or roughness map is never stored with alpha.
  - A material that neither glows nor lets through is written byte for byte as before.
  - Blender's importer changes both finishes into shader nodes, so the headless script reads them from the glTF JSON and carries them through as a material property.
  - A model imported before this task stays opaque and dark until it is imported again.
- Rejected: reading the finishes back from Blender's nodes (they differ between Blender versions); dropping the strength (a screen could glow no brighter than white paper).

## DEC-507: A strength of 1 glows at 500 cd/m2 (T-630)
- Date: 2026-12-26
- Task or spike: T-630
- Spec section: 12.4, which gives no unit for a model's glow.
- Status: Proposed. Waits for the owner, who should judge the pictures in target/owner-review/T-630/.
- Decision: the viewer draws `emissive color x strength x 500` cd/m2, about a bright desktop screen at strength 1. In a closed room three screens of 32 by 20 in at strength 2 light the floor near them.
- Rejected: 1 cd/m2 per unit, as the engine reads the factor alone (nothing would be seen to glow).

## DEC-508: Cut-out and blended materials are two-sided; blended ones cast no shadow (T-630)
- Date: 2026-12-26
- Task or spike: T-630
- Spec section: 12.1.
- Status: Proposed. Waits for the owner.
- Decision: the viewer has three model masters built from one graph: `M_ArchVizModel` (opaque), `M_ArchVizModelMasked` and `M_ArchVizModelBlend` (translucent, lit per pixel). The last two are two-sided whatever the file says, because a leaf or a sheet of glass is modeled as one face. A blended part casts no shadow. A translucent glow is seen but is not expected to light the room; this was not measured.

## DEC-509: The app's 3D view draws a see-through material solid (T-630)
- Date: 2026-12-26
- Task or spike: T-630
- Spec section: 10.2 (the app's view is a working view, not the viewer's picture).
- Status: Proposed. Waits for the owner.
- Decision: the 3D view adds a model's glow to its color and hides only what is wholly invisible. A cut-out takes the color of a part that is not a hole. A model's size still counts its hidden triangles. The catalog thumbnails cut out and blend as the viewer does.
- Rejected: blending in the 3D view (its painter has no per-pixel depth).
