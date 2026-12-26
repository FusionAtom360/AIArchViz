# Questions

Blocking or open ambiguities, each with options and a recommendation. Claude Code writes; the owner answers.

<!-- Template:
## Q-n: title (task, status: open | answered)
- Context:
- Options:
- Recommendation:
- Answer: (b), by the owner, 2026-12-01. Set the levels on `[profile.test]` only.
-->

## Q-B1: GPLv3 "only" or "or later" (T-001, status: answered)
- Context: PLAN section 2 and spec D-19 say "GPLv3". The root LICENSE file text is the same either way, but an SPDX `license` field in Cargo.toml and source headers must say `GPL-3.0-only` or `GPL-3.0-or-later`. T-001 left the `license` field out so it would not have to guess.
- Options: (a) GPL-3.0-only; (b) GPL-3.0-or-later.
- Recommendation: (b) GPL-3.0-or-later, the FSF's default recommendation, which keeps future GPL versions open. Once answered, add `license = "..."` to `[workspace.package]`.
- Answer: (b) GPL-3.0-or-later (owner, 2026-11-26). Applied: `license = "GPL-3.0-or-later"` in `[workspace.package]`, inherited by every crate.

## Q-B2: Copyright holder in ue/ArchVizBridge/LICENSE (T-002, status: answered)
- Context: MIT text needs a copyright holder. The plan's byline is "@Joseph", so the file currently says "Copyright (c) 2026 Joseph".
- Options: (a) keep it; (b) your full legal name; (c) a company name.
- Recommendation: (b) or (c), whichever will own the delivered product.
- Answer: Joseph Yakligian (owner, 2026-11-26). Applied to ue/ArchVizBridge/LICENSE.

## Q-B3: PROGRESS.md commit hash versus the task commit (T-002, status: answered)
- Context: PLAN section 1 says each task commits, then appends a PROGRESS line with the commit. A line that holds a commit's hash cannot be part of that same commit.
- Options: (a) append the line after the task commit and commit it with the next task; (b) add a separate `docs: progress T-xxx` commit after each task; (c) record the commit subject (`T-xxx: title`) in place of the hash, so the line goes in the task commit.
- Recommendation: (c). It keeps one commit per task and a clean working tree, and the subject identifies the commit uniquely.
- Interim: in the bootstrap session the T-001 line (with hash) is committed in T-002, and the T-002 line is appended after the T-002 commit and left uncommitted.
- Answer: (c) commit subject in place of the hash (owner, 2026-11-26). Applied: PROGRESS.md rows for T-001 and T-002 rewritten; each future line is committed in its task commit.

## Q-B4: Gate G-1 was incomplete at bootstrap (T-001, status: answered)
- Context: when the bootstrap session started there was no git repository, no wasm32-unknown-unknown target and no cargo-deny. Claude Code ran `git init -b main`, rust-toolchain.toml installed the pinned 1.99.0 toolchain with the wasm32 target, and cargo-deny was installed with `cargo install cargo-deny --locked`. No remote is configured, so T-004 (CI) depends on where the repository will be hosted.
- Options: (a) host on GitHub and add the remote before T-004; (b) host somewhere else.
- Recommendation: (a). T-004 is written for GitHub-style workflows.
- Answer: (a) published on GitHub with `origin` set (owner, 2026-11-26). T-004 targets GitHub Actions.

## Q-1: What "rounded" means for inch input finer than 1/64 in (T-102, status: answered)
- Context: spec 5.1 says "Inch fractions finer than 1/64 in are rounded on input with the error reported". This only matters in the asset-specification context, since the user context rejects anything off the 1/16 in grid (5.3). It does not say what they are rounded to. Some finer fractions are exact in nanometers (1/100 in = 254,000 nm, 1/128 in is not: 198,437.5 nm).
- Options: (a) round to the nearest nanometer, half to even, and report the residual; exact inputs such as 1/100 in stay exact; (b) round to the nearest 1/64 in and report the difference.
- Recommendation: (a). It keeps manufacturer values as exact as storage allows (the residual is at most 0.5 nm) and matches T-101's division rule. Option (b) can move a value by up to 1/128 in (about 0.2 mm).
- Answer: (a) nearest nanometer, half to even, residual reported (owner, 2026-11-26).

## Q-2: Canonical feet-inches text for edge cases (T-102, status: answered)
- Context: spec 5.2 and 5.3 give one example, 10'-4 1/2". The format for values under a foot, whole feet, zero and negatives is not stated, and the echo and display (and later golden echo strings, T-303) depend on it.
- Options: (a) always feet and inches, architectural style as in AutoCAD: 0'-4 1/2", 10'-0", 0'-0", -10'-4 1/2", ~10'-4 1/2"; fractions reduced (1/2, 3/8, 15/16); (b) drop zero feet: 4 1/2", 10'-0", 0"; (c) something else.
- Recommendation: (a). One shape for every value is the most predictable, and it matches the AutoCAD architectural units the client uses (11.1). The ~ goes before the sign: ~-0'-0 1/16".
- Answer: (a) always feet and inches, architectural style; ~ before the sign (owner, 2026-11-26).

## Q-3: What the echo function shows (T-102, status: answered)
- Context: spec 5.2 requires echoing every parsed value in canonical feet-inches-fraction form. 5.3 says an off-grid stored value's exact value is shown "on inspection and in reports". Asset-context values (metric, fine fractions) are usually off the 1/16 in grid, so the canonical text alone (~0'-0 1/2") hides what was stored. Decimal inches cannot show it exactly (1 nm = 1/25,400,000 in, and 25,400,000 has the factor 127), but millimeters can (1 nm = 0.000001 mm).
- Options: (a) echo is exactly format_length; (b) echo is format_length, and for an off-grid value it adds the exact stored value in millimeters, plus the input rounding from Q-1 when there was any; (c) something else.
- Recommendation: (b). On grid: `10'-4 1/2"`. Off grid: `~0'-0 1/2" (exact 12 mm)`. Rounded input: `~0'-0" (exact 0.198438 mm, rounded 0.5 nm from input)`. Millimeters print with trailing zeros removed.
- Answer: (b) canonical text, plus exact millimeters for off-grid values and the input rounding when any (owner, 2026-11-26).

## Q-4: Field-level provenance (T-104, status: answered)
- Context: P6 says "every value and asset records its origin and fidelity"; 6.4 says every default is "applied with status Proposed"; 7.4 and 11.3 require listing every Proposed item. The section 6 table lists provenance only on Constraint (status, provenance) and Asset. So it is unclear whether entity parameters such as wall layer thickness, opening sill or storey height carry their own source.
- Options: (a) every settable dimensional or design parameter is a `Sourced<T> { value, source }` with source from 7.2 (UserStated, Measured, Derived, Proposed, Imported); ids, references and enums stay plain; (b) provenance only on Constraint and Asset, with Proposed values tracked in a separate document-level list keyed by (entity id, field name); (c) no provenance outside constraints in T-104, deferred to a later task.
- Recommendation: (a). The Proposed list for 7.4 and 11.3 becomes a pure scan of the document, values cannot lose their source when edited, and the cost is a slightly larger JSON.
- Answer: (a) Sourced<T> per settable parameter (owner, 2026-11-26).

## Q-5: Angle representation without floating point (T-104, status: answered)
- Context: Occurrence rotation (D-5: multiples of 90 degrees), CameraBookmark heading (12.6) and the default walk start need angles; core forbids f32/f64.
- Options: (a) rotation as an enum of quarter turns counterclockwise (0, 1, 2, 3); heading as integer millidegrees in [0, 360000), 0 = +X (east), counterclockwise; (b) both as integer millidegrees, with rotation validated to multiples of 90,000; (c) heading as a quarter-turn too.
- Recommendation: (a). Rotation cannot hold an illegal value, and a camera heading needs finer steps than 90 degrees; 0.001 degree is far below anything visible.
- Answer: (a) quarter-turn rotation, integer millidegree heading (owner, 2026-11-26).

## Q-6: Entities needed elsewhere but missing from the section 6 table (T-104, status: answered)
- Context: the task asks for "every entity in spec section 6, including Roof, Underlay and CameraBookmark". Other sections also need: Material (1.4 "materials", LayerSet layers name a material, 12.4), light data (11.3: type, lumens, color temperature, optional IES), the default walk start (12.6), the label counters that make labels never reused across save and load (5.5, T-103), and the baseline snapshot of 6.7.
- Options: (a) add Material {name, asset, tile size, properties}; light data as an optional `light` block on Occurrence {kind, lumens, kelvin, ies asset}; `default_walk_start` as a bookmark id; label counters stored in the document; the baseline snapshot kept outside the document, in the log and snapshot store of T-105; (b) the same but the baseline snapshot stored inside the document; (c) leave all of these to the tasks that use them.
- Recommendation: (a). Every item is required by a cited section; the baseline is a whole earlier document, so storing it inside the document would nest documents and double the file.
- Answer: (a) add them; baseline snapshot outside the document (owner, 2026-11-26).

## Q-7: Store derived values in the document (T-104, status: answered)
- Context: section 6 lists derived values as entity fields: Node x, y "(solved)" and "derived join type", Space "derived boundary", Feature "derived children". The canonical document must be byte-identical for a given command log either way.
- Options: (a) store them: the document holds solved node positions, join types, space boundaries and feature children, rewritten by each command; (b) store only inputs and recompute derived values on load.
- Recommendation: (a). Exports, diffs (8.3) and queries read them directly; they are deterministic, so byte-identity holds, and a stored value lets a diff show before and after without re-solving the old state.
- Answer: (a) store derived values (owner, 2026-11-26).

## Q-8: Representation choices made in T-104 unless you object (T-104, status: answered)
- Context: these follow from the spec but are not spelled out. Listed for review rather than decided silently.
- Choices: lengths are integer nanometers; ids are lowercase hyphenated UUID strings; each entity kind is a map keyed by id (sorted); enums are snake_case strings; references (6.2) and placements (6.3) are tagged objects `{"kind": ...}`; ElementType properties and Feature parameters are maps of string to one of string, integer, boolean, length (no decimals); lumens and kelvin are integers; asset content hashes are `sha256:<hex>`; pitch is integer rise and run; roof eave overhang is one value per compass side (+X, -X, +Y, -Y) applied to every footprint edge facing that way; clearance zones are per-side extents (front, back, left, right) around the footprint; schema_version starts at 1; unknown JSON fields are rejected on parse. Golden files: the small document is an insta binary snapshot (pure JSON file), and schemas/document.schema.json is regenerated by `cargo xtask golden` and checked by a test.
- Recommendation: accept as listed.
- Answer: accepted as listed (owner, 2026-11-26).

## Q-9: Which 8.2 commands T-105 implements (T-105, status: answered)
- Context: T-105 asks for the whole 8.2 enum, with "variants not yet implemented" returning NotYetImplemented. Most commands need the solver (T-106), wall geometry (T-107), openings (T-108) or operators, which later tasks build. SetProjectUnits has nowhere to write: the document has no project unit (the bare-number unit of 5.2 and T-102).
- Options: (a) implement the commands that are pure data edits needing no solver or geometry: CreateNode, SetStorey (create or update a storey), SetVariantSelection, SetProjectUnits; add `default_unit` (inches or feet) to Project for the last; every other variant parses and returns NotYetImplemented until its task; (b) implement only CreateNode; (c) also implement AddConstraint, RemoveConstraint and SetConstraintValue now, without re-solving.
- Recommendation: (a). It exercises creation, update and new ids, and leaves every command that would need a re-solve to the task that brings the solver, so no command ever leaves the document unsolved.
- Answer: (a) pure data edits, with default_unit added to Project (owner, 2026-11-26).

## Q-10: What a snapshot is (T-105, status: answered)
- Context: T-105 asks for "snapshots"; 6.7 uses "a snapshot the user creates" as the baseline for ExistingConditionEdit; 8.4 says undo and redo restore exact prior states and are recorded as events.
- Options: (a) a snapshot is {version, document}: a full copy of the document at a log position, used to load quickly and as the 6.7 baseline; undo and redo keep exact prior documents in memory, rebuilt by replaying the log; replaying from a snapshot can undo back to that snapshot but not past it (an error says to replay from the start); (b) a snapshot also carries the undo and redo stacks, so replay from it can undo anything, at the cost of storing every prior document in each snapshot; (c) undo by inverse commands instead of stored states.
- Recommendation: (a). Stored prior states make undo exact by construction; the log stays the source of truth; snapshots stay one document in size.
- Answer: (a) {version, document}; undo state rebuilt by replay (owner, 2026-11-26).

## Q-11: Log envelope and idempotency (T-105, status: answered)
- Context: 5.5 keeps timestamps, user names and session metadata in the log envelope; 8.1 gives every command an idempotency_key and derives new ids as UUIDv5 of (idempotency_key, ordinal). Core has no clock, so the caller supplies the time.
- Options: (a) envelope {sequence (1, 2, 3, ...), timestamp_ms (integer milliseconds since the Unix epoch, supplied by the caller), actor (free text, e.g. "user" or an agent session id), event}; events are Commit {commands} (atomic, 8.4), Undo and Redo; a new commit clears the redo stack; idempotency_key and command id are UUIDs chosen by the caller; new ids are `Uuid::derive(idempotency_key, "command", ordinal)`; a commit containing an idempotency key already in the log is rejected with DuplicateCommand naming the earlier sequence, and nothing changes; (b) the same, but a repeated key is accepted silently as a no-op; (c) timestamps as RFC 3339 strings.
- Recommendation: (a). Integer time keeps the log free of parsing rules; rejecting a repeat tells the caller exactly what happened instead of hiding it.
- Answer: (a) integer-ms envelope; repeated idempotency key rejected with DuplicateCommand (owner, 2026-11-26).

## Q-12: Where a wall's orientation comes from (T-106, status: answered)
- Context: Layer A needs each wall's axis (X or Y) and direction (node_a to node_b) to know which coordinate its reference line and faces lie on and which side is left (6.1). The Wall entity has no orientation field; D-5 says every wall is parallel to X or Y.
- Options: (a) add `direction` (pos_x, neg_x, pos_y, neg_y) to Wall, set at creation and never changed by solving; the validity check (7.7) can then catch a move that flips a wall; (b) derive it from the stored node positions on each solve.
- Recommendation: (a). Orientation becomes intent rather than a by-product of the last solve, so a move that drags node_b past node_a is reported instead of silently swapping left and right.
- Answer: (a) stored direction field on Wall (owner, 2026-11-26).

## Q-13: Sign of Distance and of Fixed's axis (T-106, status: answered)
- Context: 7.1 gives Distance(refA, refB, axis, value) without a sign rule; an unsigned distance |b - a| = v has two solutions and cannot be solved by union-find. Fixed(ref, value) has no axis, so Fixed on a Node or a point Datum is ambiguous.
- Options: (a) Distance is signed: coordinate(refB) - coordinate(refA) = value along `axis`; Align is Distance 0; Fixed gains an `axis` field (schema change); a reference whose plane is not perpendicular to the given axis (a face of an X-direction wall used on the X axis) is an error; (b) unsigned distances with a direction inferred from current positions.
- Recommendation: (a). It is exact and order-free; the UI and agent can present the absolute value and direction.
- Answer: (a) signed distance; Fixed gains an axis (owner, 2026-11-26).

## Q-14: What Equal(distance1, distance2) means (T-106, status: answered)
- Context: in the model every Distance carries a value, so "equal" either copies a value or only checks one.
- Options: (a) Equal(first, second) makes `second` take the resolved value of `first`; second's own stored value becomes Derived; a cycle of Equals is a Conflict; (b) Equal only checks that two driving distances have the same value, raising a Conflict otherwise; (c) Equal ties two distances whose values are both free, which needs more than union-find (Layer B).
- Recommendation: (a). It is the useful case ("same spacing as that one") and stays within Layer A.
- Answer: (a) second copies first; cycles are Conflicts (owner, 2026-11-26).

## Q-15: Which constraint is the redundant one (T-106, status: answered)
- Context: 7.5 turns a redundant Measured constraint into Reference (within tolerance) or raises a Conflict naming both (beyond). Which of two clashing constraints is "redundant" depends on the order they are processed in, and results must not depend on insertion order (7.3).
- Options: (a) process driving constraints in a fixed order: by source authority (UserStated, Imported, Measured, Derived, Proposed, following D-11), then by constraint id; the later one in that order is the redundant one; (b) by constraint id only.
- Recommendation: (a). A measured or proposed value then never overrides a user-stated one, and the order is total, so shuffled input gives identical results.
- Answer: (a) authority order, then id (owner, 2026-11-26).

## Q-16: Solver scope and provisional positions in T-106 (T-106, status: answered)
- Context: 6.2 lists seven reference kinds; openings (T-108) and occurrences (T-111) come later. 7.4 requires a provisional model even when underconstrained.
- Options: (a) T-106 solves Node, WallFace, WallCenter and Datum references; OpeningEdge, ItemEdge and ItemCenter return UnsupportedReference until T-108 and T-111 extend the solver; an underconstrained class keeps its translation from the stored position of its lowest-id member, so a provisional model always exists; WallFace boundary indexes count from the named side's finish face inward (0 = that side's face); Reference-status constraints report their computed value and residual when both ends are in one class; (b) all seven kinds now, with item and opening geometry defined here.
- Recommendation: (a). Each later task adds its own reference kinds with its own geometry and tests.
- Answer: (a) as listed (owner, 2026-11-26).

## Q-17: Mitered L joins in exact integer arithmetic (T-107, status: answered)
- Context: 6.1 says an L join is mitered; T-107 asks for exact integer rectilinear polygon arithmetic. A miter cuts each wall end along the line from the inner-face corner to the outer-face corner. Those two corners are always integer points, so wall footprints stay exact (with one diagonal edge each), but a layer boundary inside the wall crosses that line at a non-integer point whenever the two walls have different thicknesses.
- Options: (a) miter as specified: footprints exact; a layer boundary point on the miter line is rounded half to even to the nanometer when it is not exact (at most 0.5 nm, only between unequal walls); (b) deviate (DECISIONS entry): treat L like T, the lower join_priority wall runs through and the other butts, so every polygon is rectilinear and exact; (c) rational coordinates for layer polygons.
- Recommendation: (a). It follows the spec, the footprints and every face are exact, and the only rounding is inside the wall at a scale far below anything drawn or built.
- Answer: (a) miter; interior layer points on the miter rounded half to even (owner, 2026-11-26).

## Q-18: Which wall "runs through" at T and X joins (T-107, status: answered)
- Context: 6.1: "at three or more, the wall with the lowest join_priority runs through and others butt". Walls meeting at a node from opposite sides form a run. At a T the stem is a run of one; it can have the lowest priority.
- Options: (a) the run containing the lowest-priority wall (ties by lowest wall id) runs through. A run of two collinear walls meets square at the node and is continuous; a run of one (a T stem) extends through the junction to the far face of the crossing walls. Every other wall butts, ending at the nearest face of the through run (with collinear walls of different thickness, the face that reaches farthest toward it); (b) at a T the collinear pair always runs through, and join_priority only decides between the two pairs of an X.
- Recommendation: (a). It is the rule as written and is fully deterministic.
- Answer: (a) the run with the lowest-priority wall runs through (owner, 2026-11-26).

## Q-19: Other node cases and where footprints live (T-107, status: answered)
- Context: 6.1 does not cover two collinear walls meeting end to end, or two walls leaving a node in the same direction. Q-7 stores derived node join types, but footprints were not listed.
- Options: (a) two collinear walls at a node meet with square ends at the node (a new join type `straight`, schema change); two walls leaving a node in the same direction, or more than four walls, are an error naming the node; footprints and layer polygons are computed on demand by a pure function, never stored; join types are stored on nodes; polygons are listed counterclockwise from the vertex with the lowest x, then lowest y; layers are listed left to right; (b) the same, but footprints stored in the document.
- Recommendation: (a). Footprints are cheap to recompute from nodes and layer sets, and storing them would put large derived data in every diff.
- Answer: (a) as listed: straight join type, errors, polygons computed on demand (owner, 2026-11-26).

## Q-20: How an opening is placed and solved (T-108, status: answered)
- Context: 6 gives an opening "host wall, along-wall reference and offset, width, height, sill"; T-104 added `anchor` (which opening edge sits at the offset). The sign of the offset, which edge is "start", which references are allowed, and where the solved position lives are not stated. Q-16 left OpeningEdge references for T-108.
- Options: (a) along coordinates run in the host's direction (node_a to node_b); the Start edge is the one nearer node_a; the anchor edge lies at coordinate(reference) + offset, measured in the host's direction; any reference with a coordinate on the host's along axis is allowed (nodes, datums, faces or centers of perpendicular walls, other openings' edges); the solver gives each opening one variable on that axis, so OpeningEdge references solve like any other; the solved start-edge coordinate is stored on the Opening as a derived field `start` (Q-7), written by apply_to; a clash involving a placement names the opening's id in the Conflict; (b) the same but the position is computed on demand and not stored.
- Recommendation: (a). It follows Q-7 and lets validation and export read positions without re-solving.
- Answer: (a) as listed, with the derived `start` stored on Opening (owner, 2026-11-26).

## Q-21: Default opening sizes and minimum jamb distance (T-108, status: answered)
- Context: 6.4 requires versioned defaults, always Proposed, and calls the examples "illustrative, to be confirmed". 7.7 requires a minimum jamb distance from the wall ends, "default Proposed". These numbers are the owner's.
- Options: (a) defaults catalog v1: door 3'-0" wide, 6'-8" high, sill 0"; window 3'-0" wide, 4'-0" high, sill 3'-0"; plain opening 3'-0" wide, 6'-8" high, sill 0"; minimum jamb distance 4"; (b) other values you give.
- Recommendation: (a): common US residential and light-commercial sizes, with 4" leaving room for king and jack studs at a corner. All are Proposed, so the user confirms each one.
- Answer: (a) door 3'-0" x 6'-8" sill 0; window 3'-0" x 4'-0" sill 3'-0"; opening 3'-0" x 6'-8" sill 0; minimum jamb distance 4" (owner, 2026-11-26).

## Q-22: The host profile, the void and "inside the host" (T-108, status: answered)
- Context: T-108 asks for "the void cut in the host profile" and sill and head heights; 7.7 requires every opening to lie fully inside its host with the minimum jamb distance from the wall ends.
- Options: (a) the host profile is the wall's elevation: along the wall from its start cut to its end cut, and up from its base (storey elevation + base_offset) to its top (storey elevation + floor_to_floor, or base + explicit height); each opening voids a rectangle from its start to end edge and from sill to head (head = sill + height), with sill measured from the storey elevation; "inside" means the opening's along span lies within the stretch where the wall has its full thickness on both faces, shrunk by the minimum jamb distance at each end, and sill and head lie within base and top; violations are typed and returned by a validation function that T-110 will gather with the other 7.7 checks; (b) sill measured from the wall base instead.
- Recommendation: (a). Sill above finished floor is how sills are specified; using the full-thickness stretch keeps an opening out of a crossing wall at a T and out of a miter at an L.
- Answer: (a) sill measured from the storey elevation (owner, 2026-11-26).

## Q-23: Implement CreateOpening now (T-108, status: answered)
- Context: Q-9 left CreateOpening returning NotYetImplemented "until its task"; T-108 asks for default sizes applied as Proposed, which happens at creation. MoveOpening belongs to T-113 (8.7).
- Options: (a) implement CreateOpening with args {kind, host, reference, anchor, offset, width, height, sill}, where width, height and sill may be null and then take the catalog default with source Proposed; the new id is the command's derived id; it fails if the host is unknown; (b) leave commands to a later task and expose defaults only as a function.
- Recommendation: (a). It is the one place defaults are applied, and it lets tests create openings the way the app will.
- Answer: (a) implement CreateOpening (owner, 2026-11-26).

## Q-24: What identifies a Space's room (T-109, status: answered)
- Context: 6 lists Space as "derived boundary, name, finishes", and T-109 derives the boundary "from the bounding wall faces". Nothing in the Space says which region of the plan it is, so there is no input to derive from.
- Options: (a) add `seed: Point` to Space, a point inside the room (as a room placement point in CAD); the boundary is the region containing the seed that the storey's wall footprints enclose; a seed inside a wall, or a region that is not closed, is an error; (b) add an ordered list of bounding walls and the side facing the room; (c) the user draws the boundary and it is only checked against the walls.
- Recommendation: (a). One point is the least the user or agent must supply, it survives walls moving, and the boundary follows from the walls deterministically.
- Answer: (a) seed point (owner, 2026-11-26).

## Q-25: A wall standing free inside a room (T-109, status: answered)
- Context: a wall that touches no other wall, inside a room, makes the room's region have a hole. Space stores one boundary polygon.
- Options: (a) v1 reports this as an error (IslandInSpace naming the walls), so every Space is one simple polygon; (b) add `holes` to Space; the area is the outer polygon minus the holes; slabs and ceilings from such a Space get the holes too.
- Recommendation: (a) for v1. The first use case has no free-standing walls, and it keeps Space, Slab and Ceiling single polygons; holes can be added later without changing anything else.
- Answer: (a) error in v1 (owner, 2026-11-26).

## Q-26: Representation choices for T-109 unless you object (T-109, status: answered)
- Choices: areas are exact i128 square nanometers (an i64 holds at most about 9.2e18 nm², which is only about 9.2 m² or 99 sq ft); boundaries are listed counterclockwise from the vertex with the lowest x, then lowest y, with collinear vertices removed; an explicit polygon must have at least 4 vertices, axis-aligned edges, positive area and no self-intersection or touching edges; a slab or ceiling from a space uses the space boundary unchanged (the room side of the wall faces); only walls on the space's storey bound it; the derived boundary is written to Space.boundary by an update function (Q-7).
- Recommendation: accept as listed.
- Answer: accepted as listed (owner, 2026-11-26).

## Q-27: The occurrence-overlap invariant before occurrences have footprints (T-110, status: answered)
- Context: 7.7's last invariant is "no Occurrence footprint overlaps a wall or another Occurrence unless marked as intentionally overlapping". T-110 depends on T-107 to T-109 only; occurrence placement geometry (what a Floor placement's x, y mean, wall-mounted depth, rotation) and any "intentionally overlapping" mark come in T-111. The document has no such mark yet.
- Options: (a) T-110 implements the other four invariants and reserves the violation kind `OccurrenceOverlap`; T-111 defines occurrence footprints, adds the `overlap_allowed` flag and the check with its test; (b) T-110 defines occurrence footprints now (Floor x, y as the footprint center, rotation by quarter turns, declared width and depth) and adds `overlap_allowed`, leaving wall-mounted footprints to T-111.
- Recommendation: (a). Footprint geometry belongs to T-111, whose Done when already covers rechecking items; defining it twice risks two definitions.
- Answer: (a) defer the occurrence check to T-111; the kind is reserved (owner, 2026-11-26).

## Q-28: Where an acknowledgment lives (T-110, status: answered)
- Context: violations "block commit unless the user marks them Acknowledged". Violations are computed, so the mark must be stored and must name the violation it covers.
- Options: (a) every violation has a key: its kind plus the sorted ids of the entities involved; the document stores `acknowledged`, a sorted set of keys; a violation whose key is in the set is reported with `acknowledged: true` and does not block; the mark stays while the same entities keep the same kind of violation and is dropped from the set when that violation no longer occurs (an update function prunes it); (b) the key also includes the violation's measured amount, so any change requires a new acknowledgment; (c) acknowledgments live in the proposal, not the document.
- Recommendation: (a). The key is stable across solves, the document records the decision, and pruning keeps old marks from silently covering a later, unrelated violation of the same entities.
- Answer: (a) key set in the document, pruned when the violation is gone (owner, 2026-11-26).

## Q-29: What counts as overlapping walls and a declared join (T-110, status: answered)
- Context: 7.7: "no two walls overlap or cross unless they form a declared join".
- Options: (a) two walls form a declared join when they share a node; any other two walls on the same storey violate if their exact footprints share area (touching along an edge or at a point is allowed); a wall that fails "positive length" (nodes not ordered along its direction, or zero length) is reported and left out of the other geometric checks, along with openings it hosts, so one bad wall does not hide everything else; Space and Slab outlines that cannot be derived or are not simple rectilinear polygons are reported with the reason; (b) also flag walls sharing a node that overlap beyond their join.
- Recommendation: (a). With orthogonal walls, two walls that share a node can only meet at that node (same-direction walls at a node are already an error), so (b) adds nothing.
- Answer: (a) as listed (owner, 2026-11-26).

## Q-30: Occurrence frame and placement geometry (T-111, status: answered)
- Context: 6.3 gives Floor (x, y, rotation, elevation), WallMounted (wall, side, along-wall reference and offset, elevation) and CeilingMounted (x, y), and ItemEdge names front, back, left and right, but none of these is pinned down: which point x, y is, which side is the front, which point the wall-mounted offset reaches.
- Options: (a) an item's footprint is its declared width along its local X and depth along its local Y; its front faces local -Y, back +Y, left -X, right +X; rotation turns that frame counterclockwise in quarter turns. Floor and ceiling x, y are the footprint center (a center on an odd number of nanometers is rounded half to even, as WallCenter). Elevation is the item's bottom above the storey elevation. A ceiling-mounted item has rotation 0 and its top at the storey's default ceiling height. A wall-mounted item has its back against the `side` face of the wall and its front facing away, and `offset` runs from the reference to the item's center along the wall, positive toward node_b; (b) the same, but x, y is the footprint corner with the lowest x and y, and wall-mounted offset reaches the item's start edge.
- Recommendation: (a). Center placement does not change under rotation, and it matches ItemCenter.
- Answer: (a) center placement (owner, 2026-11-26).

## Q-31: Occurrences in the solver; Fixed (T-111, status: answered)
- Context: Q-16 left ItemEdge and ItemCenter to T-111. 6.3: floor items do not move with walls; wall-mounted items move with their host; "a Fixed occurrence never moves as a consequence of another edit; an edit that would require it to move is a Conflict".
- Options: (a) floor and ceiling items get an x and a y variable (their center), like nodes: positions are solved, an unconstrained item keeps its stored position, and nothing ties it to walls, so it stays when a wall moves unless a constraint links them; a wall-mounted item gets one variable along its host (placed by reference and offset, like an opening) and its across coordinate is the host's face, so it follows the wall; ItemEdge and ItemCenter resolve through the item's rotation, and a reference with no coordinate on the requested axis is WrongAxis; a Fixed item is anchored at its stored position on both axes, so any constraint or wall move that would shift it is a Conflict naming the occurrence; the solved center is stored on the Occurrence as a derived `center` (Q-7) and floor and ceiling x, y are written back; (b) floor x, y with source UserStated are anchored like Fixed, and only Proposed or Derived positions are free.
- Recommendation: (a). It treats item positions exactly as node positions are treated, and Fixed is the one explicit way to pin something.
- Answer: (a) items solved like nodes; Fixed pins them (owner, 2026-11-26).

## Q-32: Clearance zones, MinClearance and occurrence overlap (T-111, status: answered)
- Context: T-111 asks for clearance zones and "MinClearance evaluated after solving" (7.1); Q-27 moved the 7.7 occurrence-overlap check here with an "intentionally overlapping" mark.
- Options: (a) a clearance zone is the footprint grown by its front, back, left and right extents (in the item's frame); it must not overlap any wall footprint or another occurrence's footprint on the storey; MinClearance(object, other, value) holds when the exact distance between the object's footprint and the other's (an occurrence footprint, or a wall footprint's bounding rectangle) is at least value, compared as squared distances in exact integers; two occurrences overlap when their footprints share plan area and their height ranges overlap (so a ceiling light over a bench is fine), and an occurrence overlaps a wall when their footprints share area; `overlap_allowed` on Occurrence exempts it; failures are validity violations of kinds ClearanceZone, MinClearance and OccurrenceOverlap that block commit unless acknowledged; (b) clearance zones only feed MinClearance and are not checked on their own.
- Recommendation: (a). It makes "floor items are rechecked" concrete and uses the acknowledgment mechanism already in place.
- Answer: (a) as listed (owner, 2026-11-26).

## Q-33: The parametric box type (T-111, status: answered)
- Context: T-111 asks for "a parametric box type at the Proxy tier" (10.1: Proxy is a parametric box or template). PlaceOccurrence and MoveOccurrence are in the 8.2 command set but T-111 does not mention them.
- Options: (a) a function that builds an ElementType box from a name, width, depth, height and authority, with fidelity Proxy, no model, empty properties, source "parametric box" and license "n/a"; PlaceOccurrence stays NotYetImplemented for a later task, and MoveOccurrence stays with T-113; (b) also implement PlaceOccurrence now.
- Recommendation: (a). T-111's Done when is about solving and checking placed items, which tests can build directly.
- Answer: (a) function only (owner, 2026-11-26).

## Q-34: Where a proposal lives between propose and commit (T-112, status: answered)
- Context: 8.3: "Nothing is persisted by propose"; 8.4: commit(proposal_id) succeeds only if base_version equals head. Core has no I/O and no store.
- Options: (a) propose returns a Proposal value and keeps nothing; the caller (app, CLI, MCP server) holds it and passes it to commit; proposal_id is the UUIDv5 of the base version and the resolved action, so it is deterministic, and commit recomputes it to make sure the proposal was not altered; (b) core keeps an in-memory table of pending proposals keyed by id inside a session object.
- Recommendation: (a). It is pure, it makes "propose persists nothing" literally true, and the id still identifies the proposal exactly; the hosts in T-114 and later can keep their own table of ids.
- Answer: (a) the caller holds the proposal; deterministic id (owner, 2026-11-26).

## Q-35: The commit pipeline and what blocks a commit (T-112, status: answered)
- Context: until now a Commit event only applied commands; solving, join types and space boundaries were separate functions. A committed document should be fully derived, and replay must give the same bytes. 7.7 says unacknowledged violations block commit; 9.2 says unresolved Referent, Direction and ReferenceSemantics ambiguities block it; 7.5 says a Conflict is for the user to decide.
- Options: (a) every commit, and every replay of one, applies the commands and then derives: solve and write back positions, store join types, store space boundaries (a space whose boundary cannot be derived keeps its previous one and shows up as a violation); propose runs the same pipeline; commit is refused while the proposal has an unacknowledged violation, a solver Conflict, or a blocking ambiguity; (b) the same, but solver Conflicts do not block.
- Recommendation: (a). A conflicted model has no consistent geometry, and committing it would store positions that no constraint set explains.
- Answer: (a) derive on every commit and replay; violations, Conflicts and blocking ambiguities block (owner, 2026-11-26).

## Q-36: Diff, flags and ambiguities in T-112 (T-112, status: answered)
- Context: 8.3 asks for a diff "per entity, before and after, in nanometers and display units", plus ambiguities and flags; 9.2 defines ambiguity kinds; 6.7 defines ExistingConditionEdit; 7.4 and 9.4 care about Proposed values. JSON alone cannot tell a length from another integer.
- Options: (a) the diff has one entry per changed entity: entity maps by collection and id, and project, building, labels, acknowledged and default_walk_start as single entries; each entry says added, removed or changed and carries the whole entity before and after in nanometers and in display form (every Length shown as feet-inches-fractions), plus the JSON paths that changed. Lengths are found through the JSON Schema, where Length becomes a named definition (schema change). Flags: ProposedValue for every changed or added field whose source is Proposed, and ExistingConditionEdit for a changed or removed entity with function existing, or hosted on such a wall. The Ambiguity type follows 9.2 exactly, and the list stays empty until T-113 resolves moves; (b) a diff of changed fields only, without whole entities.
- Recommendation: (a). Whole entities make the diff self-explanatory to the user and the agent, and finding lengths by schema keeps one source of truth for which values are lengths.
- Answer: (a) whole entities in nm and display units, lengths found via the schema (owner, 2026-11-26).

## Q-37: Cases (a) to (d) of 8.7 as precise rules (T-113, status: answered)
- Context: 8.7 describes the cases in words. To implement them they must be stated over the solver's graph for the move's axis: vertices are solver variables plus ground (Datums and Fixed values); edges are driving constraints and placements (editable dimensions), wall ties and Fixed-item anchors (not editable). The moved reference R is a variable plus a constant.
- Options: (a) rules: R's entity is "fixed through" the editable bridges that separate R from ground (edges whose removal disconnects R from ground), taken from the one nearest R. Case (a): the nearest such bridge touches ground directly (a Datum distance or a Fixed): change its value by the delta. Case (b): it does not (the chain passes through other entities): change it by the delta (the default), list as consequences every entity whose solved position changes, and offer one PolicyChoice per further editable edge leaving R's entity away from ground (the "far side"): change that edge by minus the delta, so what lies beyond it holds still, with the resulting value of every edited dimension. Case (c): no editable bridge separates R from ground because R reaches ground by two or more edge-disjoint routes: a ReferenceSemantics ambiguity naming each editable constraint at R's entity on those routes, and no edit until the user picks one. Case (d): R's entity, or any entity that the chosen edit would move, is a Fixed occurrence (or a wall anchored by one): a Conflict naming it. Consequences are found by solving the edited document and comparing positions, so they are exact; (b) a simpler reading: only the constraints directly attached to R's entity are ever edited, with no chain analysis.
- Recommendation: (a). It is the literal content of 8.7 expressed over the structure the solver already builds, and every case is decided deterministically.
- Answer: (a) graph rules (owner, 2026-11-26).

## Q-38: Moving something no constraint fixes (T-113, status: answered)
- Context: 8.7 covers references fixed by constraints. A reference in an underconstrained class (7.3) is held only by its provisional position (7.4).
- Options: (a) the move translates the stored positions of the whole free class by the delta (everything in it is rigidly linked), lists the other members as consequences, and edits no constraint; (b) the move adds a Proposed Fixed constraint at the new position.
- Recommendation: (a). It moves exactly what the user sees move and adds nothing they did not ask for.
- Answer: (a) translate the free class (owner, 2026-11-26).

## Q-39: Move command arguments and what is logged (T-113, status: answered)
- Context: 8.2 gives MoveWall(wall, delta or target, reference) and names MoveOpening and MoveOccurrence without arguments. 8.7 says moves are "shorthand for editing constraints". Replay must reproduce a resolved move exactly, and 9.2 needs a way to answer an ambiguity or pick a PolicyChoice.
- Options: (a) MoveWall {wall, reference (the wall's face or center whose coordinate the target names), delta or target (on the wall's perpendicular axis, positive toward +X or +Y), edit (optional: the constraint the user picked in case (c)), absorb (optional: the PolicyChoice the user picked)}; MoveOpening {opening, delta or target (the start edge, on the host's axis), edit, absorb}; MoveOccurrence {occurrence, axis, delta or target (the center), edit, absorb}, one axis per command, wall-mounted items only along their host. Resolution turns a move into explicit SetConstraintValue commands (now implemented, with a target that is a constraint's value, an opening's offset, a wall-mounted occurrence's offset, or, for Q-38, a stored position), and those are what the proposal's resolved commands and the log hold; (b) the log keeps the Move command and re-resolves it on replay.
- Recommendation: (a). The log then records exactly which dimensions changed, replay cannot drift if resolution rules change later, and SetConstraintValue is itself in 8.2.
- Answer: (a) log the resolved SetConstraintValue edits (owner, 2026-11-26).

## Q-40: Case (c): what happens to the other dimension (T-113, status: answered)
- Context: a wall held 10 ft from a west datum and 5 ft from an east datum is moved 1 ft east; the user picks which dimension changes.
- Options: (a) both update: the picked one becomes 11 ft and the other is updated to 4 ft so it stays consistent, both shown as resulting dimensions; (b) the other is demoted to Reference with a 1 ft residual; (c) the other holds its value, so whatever it connects to moves (a Conflict if that is anchored).
- Recommendation: (a).
- Answer: (a) both update (owner, 2026-11-26).

## Q-41: What required_parameters() lists, and in what order (T-114, status: answered)
- Context: 7.4 lists {entity, field, reason, proposed default if any, unit}, "ordered by dependency". Under Q-4 every parameter holds a value with a source, so nothing is ever absent: a value the user did not give is a catalog default with source Proposed. T-114's Done when speaks of "a plan with no wall thickness"; T-115 will add a roof's missing pitch or low edge.
- Options: (a) required_parameters() lists every value with source Proposed (reason: proposed default, with that value as the proposal) plus any parameter a task declares required that has no value and no default (reason: missing, no proposal; none exist until T-115); "no wall thickness" means the wall's layer thicknesses are catalog defaults; the model is provisional while the list is not empty, and the Proposal carries that flag; the Proposed items attached to exports are the same list; order by dependency is a fixed order of kinds, each depending only on earlier ones: storeys, layer sets, walls, openings, spaces, slabs, ceilings, roofs, element types, occurrences, materials, underlays, camera bookmarks; within a kind by label (or id), then by field path; units are length, lumens, kelvin, pitch or none; (b) list only truly missing values and keep Proposed values in a separate list.
- Recommendation: (a). It is the only reading in which "a plan with no wall thickness" can exist under Q-4, and one list serves 7.4, 11.3 and 12.4.
- Answer: (a) one list of Proposed values, ordered by kind (owner, 2026-11-26).

## Q-42: Defaults catalog v2 values (T-114, status: answered)
- Context: 6.4: "every optional geometric parameter has a versioned default"; the examples are "illustrative, to be confirmed". Catalog v1 (Q-21) has openings and the jamb distance. These numbers are the owner's.
- Options: (a) catalog v2 adds: interior stud wall = 1/2" gypsum, 3 1/2" stud (core), 1/2" gypsum, reference line on the stud center (left extent 2 1/4"); wall base offset 0"; storey floor-to-floor 10'-0" and default ceiling height 9'-0"; slab thickness 4"; ceiling thickness 1/2"; camera eye height 5'-4"; clearance extents 0"; roof thickness 8", fascia depth 6", eave overhang 12" on every side; (b) other values you give.
- Recommendation: (a): common US light-commercial values; each is Proposed, so the user confirms it.
- Answer: (a) the listed v2 values (owner, 2026-11-26).

## Q-43: How the user supplies a wall thickness (T-114, status: answered)
- Context: the Done when needs "supplying the value clears its Proposed flag". SetWallLayers is in 8.2 but not implemented; layer sets can be shared by several walls.
- Options: (a) implement SetWallLayers {wall, layers, left_extent}: the wall gets exactly those layers and left extent with the sources given; if its layer set is shared with other walls, the wall gets a new layer set (the command's derived id) so the others are untouched, otherwise its set is edited in place; then the document is solved like any commit; (b) add layer thickness as a SetConstraintValue target instead.
- Recommendation: (a). It is the 8.2 command made for this, and never changing other walls by surprise matches P4.
- Answer: (a) SetWallLayers, copying a shared layer set (owner, 2026-11-26).

## Q-44: Shed roof heights, run and pitch (T-115, status: answered)
- Context: 6.5 gives "high-edge and low-edge heights, or pitch as rise:run" and eave overhangs, with pitch-derived heights rounded per 5.1. It does not say where heights are measured or what the run is. The Done when needs "a missing pitch or low edge" to be possible, but Roof.low_edge_height is currently required.
- Options: (a) heights are above the storey elevation and are measured at the footprint (the bearing lines); the overhang extends the same plane beyond the footprint; the high edge is the footprint side facing up-slope (or the ledger face, Q-45) and the run is the horizontal distance from it to the footprint's low side along the slope direction; with a pitch, rise = run x rise / run rounded half to even to the nanometer, and low edge = high edge - rise, stored with source Derived; Roof.low_edge_height becomes optional (schema change); with only a low edge, pitch stays empty; with neither, required_parameters() lists the pitch as Missing with the low edge as its alternative (RequiredParameter gains `alternatives`); a user-stated pitch and a user-stated low edge that disagree are a violation (new kind RoofDefinition); (b) heights measured at the eave, including the overhang.
- Recommendation: (a). Bearing-line heights are what a builder measures and states, and they do not change when an overhang is adjusted.
- Answer: (a) heights at the footprint; low edge optional; RoofDefinition violation (owner, 2026-11-26).

## Q-45: The ledger and the derived slope direction (T-115, status: answered)
- Context: 6.5: a roof MAY name a ledger reference, "a face of an existing wall", where its high edge ends; in the lean-to case the slope direction is derived.
- Options: (a) a ledger must be a WallFace of a wall whose function is existing; the roof slopes down away from that face, so the slope direction is the face's outward normal, stored with source Derived; the high edge lies at the face's solved coordinate; a ledger that is not such a face is a RoofDefinition violation; (b) the same, but any wall may carry a ledger.
- Recommendation: (a). It follows 6.5 as written; a new wall can still take a roof through an explicit slope direction.
- Answer: (a) existing walls only (owner, 2026-11-26).

## Q-46: clearance_resolve semantics (T-116, status: answered)
- Context: 8.8 gives the operator in prose: inputs (movable Occurrences, an axis policy defaulting to the moved wall's normal, the violated constraints), minimal translations in label order, chained pushes "in the same direction", failure naming the blocking chain, shifts rounded "away from the violated clearance" to 1/16 in, ties by label order, and a proposal as output. These points are open: the policy's form, which violations are inputs, which way an item is pushed, which of two movable items moves, how "minimal" is measured for each kind, and what the output commands are.
- Options: (a) inputs: the movable occurrences, an axis (X or Y; a helper gives the axis normal to a named wall), and the violations to resolve (OccurrenceOverlap, ClearanceZone and MinClearance violations that involve a movable item). Violations are taken in label order (the moving item's label, then the other entity's label, then ids). The moving item is the movable one; when both are movable, the one with the later label moves and the earlier one holds (the tie rule). It moves away from the other entity along the axis (by the sign of the difference of their footprint centers; positive on a tie). The minimal translation is exact: overlap ends when the footprints just touch, a clearance zone when it just clears, a MinClearance when the exact Euclidean gap reaches the value (integer square root, rounded up). Each shift is then rounded up to a whole 1/16 in. After each shift the moved item is checked again against walls and every other occurrence on its storey (same three kinds, both directions); a new violation with a movable item pushes that item the minimal amount in the same direction; one with a wall, a Fixed item or an item not in the movable set fails with the chain of moved items and the blocker, in order. The result is a Proposal of MoveOccurrence commands (one delta per moved item, along the axis) made with propose, so constrained items resolve per 8.7 and consequences show; nothing is committed. Wall-mounted items move only if the axis runs along their host; (b) push every violating item regardless of labels, or move both items of a pair halfway.
- Recommendation: (a). Every step is determined by labels, exact integer arithmetic and the grid, and reusing MoveOccurrence keeps 8.7 in charge of constrained items.
- Answer: (a) as listed (owner, 2026-11-26).

## Q-47: Project layout on disk and the lock (T-117, status: answered)
- Context: 3.1: one host at a time; without a host, a client opens the project "directly under an exclusive file lock". The spec does not say what a project is on disk. The log is append-only and replay is byte-identical (T-105).
- Options: (a) a project is a folder holding genesis.json (the canonical genesis document), log.jsonl (one canonical entry per line) and project.lock; opening a project takes an exclusive OS lock on project.lock (std's File::try_lock, no dependency) for the whole invocation and replays the log; committing appends one line and flushes it before answering; snapshots stay in memory for now; (b) the same plus a snapshot file rewritten after every commit; (c) a single file.
- Recommendation: (a). The log is the source of truth (Q-10), replay of a few thousand commands is fast, and nothing can disagree with the log; a snapshot file can be added when load time needs it.
- Answer: (a) folder with genesis.json, log.jsonl and project.lock; replay on open (owner, 2026-11-26).

## Q-48: How the CLI takes JSON in and gives JSON out (T-117, status: answered)
- Context: C2: "JSON in, JSON out. Used by tests, scripts and external agent harnesses."
- Options: (a) one invocation per request: `archviz <subcommand> <project-folder>`, the request as one JSON object on stdin (empty for subcommands without input), and one JSON object on stdout: {"ok": true, "result": ...} or {"ok": false, "error": {"code": "...", "message": "...", "details": ...}}; the exit code is 0 on success and a fixed number per error code; (b) a long-running session reading one request per line.
- Recommendation: (a). It is the simplest contract for scripts and harnesses, and the app (T-201) becomes the long-running host later.
- Answer: (a) one request per invocation (owner, 2026-11-26).

## Q-49: Subcommand semantics, ids and timestamps (T-117, status: answered)
- Context: T-117 lists new, apply, propose, commit, undo, query, solve, validate and required-parameters. Core needs ids for a new project and a timestamp and actor for each log entry; golden transcripts must be deterministic.
- Options: (a) new {name, building, project_id?, building_id?} creates the folder with a genesis document; apply {action, timestamp_ms?, actor?} proposes and commits in one step (refused when blocked, returning the proposal); propose {action} returns the full proposal; commit {proposal_id, base_version, action, timestamp_ms?, actor?} re-proposes and commits only if the id and base version match; undo {timestamp_ms?, actor?} proposes and commits an Undo; query {collection?, id?} returns the document, a collection or one entity; solve returns the solver's report; validate returns the violations; required-parameters returns the list. Missing ids are random UUIDv4 and a missing timestamp is the system clock, both generated in the CLI, never in core; tests always pass them. Core's proposal, solver and validation types gain JSON serialization and JSON Schemas (no behavior change); (b) the same without random ids: new requires both ids.
- Recommendation: (a). Scripts get sensible defaults, transcripts stay deterministic by passing values, and core stays free of clocks and randomness.
- Answer: (a) as listed (owner, 2026-11-26).

## Q-50: Stable error codes (T-117, status: answered)
- Options: (a) codes and exit statuses: BAD_REQUEST 2, NOT_A_PROJECT 3, PROJECT_EXISTS 4, LOCKED 5, CORRUPT_PROJECT 6, COMMAND_FAILED 7, STALE 8, ALTERED 9, BLOCKED 10, NOTHING_TO_UNDO 11, NOT_FOUND 12, IO 13; every response's `error.code` is one of these and never changes meaning once released; (b) other names or numbers you give.
- Recommendation: (a).
- Answer: (a) the listed codes (owner, 2026-11-26).

## Q-51: DXF version, writer and independent reader (T-118, status: answered)
- Context: 11.1 asks for a version AutoCAD 2018 reads, R2013 or older, fixed by S-7, with INSUNITS 1, LUNITS 4 and LUPREC 4. INSUNITS exists only from R2000 (AC1015) on, and R2000 and later need the full file structure (tables, block records, handles, an objects dictionary) to open without a repair prompt. The Done when needs "an independent DXF reader" to parse the output.
- Options: (a) write R2000 (AC1015) with our own writer in crates/export (no runtime dependency): the oldest version with INSUNITS, read by AutoCAD 2018 and by most other readers; check it in tests with the `dxf` crate (0.6.2, MIT, test-only, licenses pass cargo deny) as the independent reader; record the choice in docs/DECISIONS.md as a draft for G-3 and S-7 to confirm; (b) write AC1027 (R2013) instead; (c) use the `dxf` crate to write as well, with no truly independent reader in tests.
- Recommendation: (a). Our writer controls every byte, so the golden file is meaningful, and the reader that checks it shares no code with it.
- Answer: (a) R2000 with our own writer; dxf crate as test-only reader (owner, 2026-11-26).

## Q-52: DIMENSION entities or the fallback (T-118, status: answered)
- Context: 11.1 asks for DIMENSION entities for Driving constraints, falling back to "dimension lines, extension lines and text on a DIMENSIONS layer" if the writer cannot produce rendering geometry AutoCAD 2018 accepts reliably (S-7). DIMENSION entities need anonymous blocks with their own geometry; a mistake shows up only in AutoCAD.
- Options: (a) v1 writes the fallback for every driving Distance constraint: a dimension line, two extension lines and the value in feet-inches as text, all on DIMENSIONS; X dimensions are stacked above the plan and Y dimensions to its right, 24 in out and 12 in apart, in constraint id order; true DIMENSION entities follow only if G-3 shows the fallback is not enough; (b) write DIMENSION entities now and keep the fallback for later.
- Recommendation: (a). It is certain to open, it is what 11.1 allows, and G-3 then tells us whether real DIMENSION entities are worth the risk.
- Answer: (a) the fallback first (owner, 2026-11-26).

## Q-53: Layers, content and number format (T-118, status: answered)
- Context: T-118 lists wall footprints, openings, slab outlines and labeled equipment footprints on layers per entity class, coordinates in decimal inches with at least six decimals, and coordinates that "round-trip to the nanometer". Six decimals of an inch are 25.4 nm, so they cannot round-trip to the nanometer.
- Options: (a) layers WALLS (new), WALLS-EXISTING, WALLS-DEMOLISHED (by function), OPENINGS (each opening's void through its wall, as a closed outline), SLABS, EQUIPMENT (every occurrence footprint), EQUIPMENT-LABELS (each label as text at the footprint center, 6 in high) and DIMENSIONS; every outline a closed LWPOLYLINE; numbers written with 8 decimals of an inch (0.254 nm steps, so every stored nanometer reads back exactly), computed in integer arithmetic; layer names in this plain form rather than an AIA standard; (b) AIA-style names (A-WALL, A-DOOR, A-GLAZ, A-FLOR, A-EQPM, A-EQPM-IDEN, A-ANNO-DIMS); (c) 6 decimals only.
- Recommendation: (a), with layer names easy to change if the client's own drawings use a standard.
- Answer: (a) plain layer names, 8 decimals (owner, 2026-11-26).

## Q-54: The L-room fiducials (T-119, status: answered)
- Context: 5.4 requires an asymmetric L-shaped room with labeled fiducials to pass in every exporter (S-3). The model has no fiducial entity, and the CLI-built fixtures/l-room arrives with T-121.
- Options: (a) fiducials are Point datums: each is exported as an empty glTF node named after the datum, at the datum's (x, y) and the storey elevation; T-119's test builds the L-room in code (an L whose arms differ in length, fiducials at four corners, plus a raised marker box so Z and the sign of every axis are checked); T-121 rebuilds the same room through the CLI; (b) add a Fiducial entity with x, y, z.
- Recommendation: (a). Datums already are named reference points, and the raised box covers Z.
- Answer: (a), owner, 2026-11-26.

## Q-55: What the GLB contains (T-119, status: answered)
- Context: T-119 asks for one mesh per element in element-local coordinates with a node transform, glTF = (x, z, -y) in meters, meshes from walls, slabs, roofs and openings, and equipment as boxes or referenced models.
- Options: (a) walls: the footprint extruded from base to top, split along the wall around each opening's void (below the sill and above the head stay solid), mitered ends kept; slabs: outline extruded down from the slab elevation by its thickness; ceilings too: outline extruded up from the ceiling elevation; roofs: the footprint grown by the overhangs, an inclined top through the high and low edge heights and a bottom one vertical thickness below, fascia not modeled yet; doors: a 1 3/4 in panel, windows: a 1/4 in pane, both centered in the wall's thickness and filling the void; plain openings: nothing; equipment: boxes from declared dimensions at the footprint and elevation, with an element type's model asset id kept in the node's extras for the Scene Package (T-120) to resolve; flat-shaded triangles with normals, no materials yet; each node named by the element's label or name with extras {id, kind}; element-local coordinates with the node translation at the element's lowest corner, so vertex data stays small and precise in 32-bit floats; (b) the same without ceilings or door and window fillers.
- Recommendation: (a). It is what a walkable UE scene needs, and every piece is an exact extrusion of geometry the core already computes.
- Answer: (a), owner, 2026-11-26.

## Q-56: The Khronos glTF validator (T-119, status: answered)
- Context: the Done when asks for no errors from the Khronos validator, or a note in DECISIONS.md if it is not installed. It is not installed; Node and npm are. The validator is published by KhronosGroup on npm as gltf-validator (Apache-2.0).
- Options: (a) install gltf-validator with npm into a tools folder outside the Rust build (not a crate dependency), run it on the golden GLB, record the result in DECISIONS.md, and also check the GLB in tests with the `gltf` crate (MIT OR Apache-2.0, test-only) so CI checks structure on every push; (b) do not install it: record that in DECISIONS.md and rely on the `gltf` crate in tests.
- Recommendation: (a). It answers the Done when exactly, and the `gltf` crate keeps a check running in CI.
- Answer: (a), owner, 2026-11-26.

## Q-57: Package shape, GLB granularity and imported models (T-120, status: answered)
- Context: 11.3 asks for "a folder or zip" with scene.json, assets/\*.glb and manifest.sha256, each mesh in element-local coordinates placed by a transform. T-119's write_glb puts every element in one GLB. 12.5 (v1.x) applies diffs by stable id. Imported model assets (ElementType.model) are only an id and content hash in the document; no asset store exists yet (Phase 3), so their bytes are not available to a pure writer.
- Options: (a) a pure `write_scene_package(document) -> Result<BTreeMap<path, bytes>>` in crates/export plus a thin `write_scene_package_dir(document, dir)` that writes the map to a folder (zip later if needed); one GLB per mesh-bearing element at `assets/<element id>.glb`, holding that element's mesh in element-local coordinates with no node transform, built by the same code as T-119 (refactored, write_glb output unchanged); occurrences always get their proxy box GLB, and scene.json records the type's model asset id and content hash for a later task to resolve, with no model bytes copied; (b) one `assets/scene.glb` (the T-119 file) with scene.json transforms duplicating its node translations; (c) as (a) but the writer takes a resolver for model asset bytes now.
- Recommendation: (a). Per-element files match path C in T-401 (one mesh component per element), keep a reload or diff by id simple, and need nothing that does not exist yet.
- Answer: (a) per-element GLBs, proxy boxes, model references recorded only (owner, 2026-11-26).

## Q-58: SHA-256 and the manifest format (T-120, status: answered)
- Context: manifest.sha256 needs SHA-256; the workspace has no hashing crate. ContentHash already uses `sha256:<hex>`.
- Options: (a) add `sha2` (RustCrypto, MIT OR Apache-2.0, default features off) to archviz-export; manifest.sha256 in `sha256sum` format, one line per file `<64 lowercase hex>  <path>\n`, sorted by path, covering scene.json and every asset but not itself, so `sha256sum -c manifest.sha256` verifies it; tests recompute every hash; (b) the same with our own SHA-256 implementation checked against NIST vectors.
- Recommendation: (a). A widely reviewed implementation, and a format any machine can check with standard tools.
- Answer: (a) sha2 crate, sha256sum-format manifest (owner, 2026-11-26).

## Q-59: What scene.json contains (T-120, status: answered)
- Context: 11.3 lists schema_version, unit, coordinate system, storeys, elements with ids, labels, transforms, footprints (for collision), material slots, variant slots and options, lights and a Proposed-items list; T-120 adds camera bookmarks. 12.1 builds collision only from footprints. Several of these need a concrete form.
- Options: (a) canonical JSON (sorted keys, no whitespace, core's writer), all lengths integer nanometers in world coordinates (right-handed, X east, Y north, Z up; the UE mapping stays in the plugin), generated from Rust types with schemars into schemas/scene.schema.json by `cargo xtask golden`:
  - `schema_version` 1, `unit` "nanometer", `coordinate_system` {handedness right, x east, y north, z up};
  - `project` {id, name}; `storeys` [{id, name, elevation, floor_to_floor, default_ceiling_height}];
  - `fiducials`: Point datums [{id, name, x, y, z}] (z as in T-119) for S-3;
  - `elements` [{id, kind (wall, door, window, slab, ceiling, roof, occurrence), label (walls and occurrences; else null), name, storey, mesh ("assets/<id>.glb"), translation [x, y, z] (the lowest corner, as T-119), collision, material_slots {slot name: material id}, plus for occurrences element_type, fidelity, fixed and model {asset id, content_hash} or null}], ordered by kind then id;
  - `collision`: a list of prisms {outline [[x, y]...] counterclockwise, z_min, z_max}: one per solid wall piece (so door and window voids stay open), none for doors, windows and plain openings, the slab or ceiling outline, the roof's grown footprint from its lowest bottom to its highest top, the occurrence box;
  - `material_slots`: walls "left" and "right" (the first and last layer's material), slabs "floor" and ceilings "ceiling" (the space's finish when the boundary is a space, else omitted), roofs their own material_slots, occurrences none;
  - `variant_slots` [{id, owner, kind, options, selected}] as in the document;
  - `lights` [{id (the occurrence), kind, lumens, kelvin, ies (asset id and content hash, or null), position [x, y, z] at the fixture's footprint center and bottom, direction "down" for spot and rect}];
  - `proposed_items`: core's proposed_items list as is;
  - `camera_bookmarks` [{id, name, storey, x, y, z (storey elevation plus eye height), heading_millidegrees, eye_height_proposed}] and `default_walk_start` (id or null);
  (b) the same with UE coordinates (centimeters, Y flipped) written directly; (c) collision as one footprint per element only, ignoring openings.
- Recommendation: (a). World nanometers keep the package exact and the plugin owns the one mapping in 5.4; per-piece wall prisms keep doorways walkable without the plugin re-deriving geometry (12.1).
- Answer: (a) world nanometers, per-piece collision (owner, 2026-11-26).

## Q-60: The CLI cannot build a fixture yet (T-121, status: answered)
- Context: T-121 builds fixtures/l-room and fixtures/shop "by a script of CLI commands". CreateWall, AddConstraint and PlaceOccurrence are in the 8.2 set but still take no arguments and return NotYetImplemented, and no task in PLAN.md implements them. 8.2 has no command at all that creates a Datum, Space, Slab, Ceiling, Roof or ElementType. So neither fixture can be built through the CLI today.
- Options: (a) add a task before T-121 (for example T-120b "Entity-creating commands", depending on T-117): arguments, apply, schemas and tests for CreateWall, AddConstraint and PlaceOccurrence, plus a DECISIONS.md entry adding the creation commands 8.2 lacks (CreateDatum, CreateSpace, CreateSlab, CreateCeiling, CreateRoof, CreateElementType); T-121 then only writes the scripts and the fixture tests; (b) do all of (a) inside T-121; (c) build the fixtures with a Rust builder instead of CLI commands (contradicts T-121's Build line).
- Recommendation: (a). The commands are a public contract that needs its own tests and schemas, and keeping them apart keeps each session to one task.
- Answer: (a) a new task T-120b before T-121, added to PLAN.md (owner, 2026-11-26).

## Q-61: The shop's outline does not fit its openings (T-121, status: answered)
- Context: G-2 gives an 18 ft (N-S) x 36 ft (E-W) exterior. The west wall would then be 216 in long, yet its openings sit 42, 138, 323 and 377 in from the north wall's front edge (the last ends at 413 in), the first new wall meets the east wall 312 in from the north, and the extension leaves 36 in at each end of the east wall. Everything fits if the building is 36 ft N-S x 18 ft E-W: north and south walls 216 in (garage door 144 in centered), west and east walls 432 in.
- Options: (a) 36 ft N-S x 18 ft E-W; (b) 18 ft N-S x 36 ft E-W, with the west-wall openings and new walls on other walls (owner to say which).
- Recommendation: (a). It is the only reading in which every other measurement fits.
- Answer: (a) 36 ft N-S x 18 ft E-W (owner, 2026-11-26).

## Q-62: Where each G-2 measurement is taken (T-121, status: answered)
- Context: offsets along a wall and the new walls' positions need named references (6.2).
- Options: (a) "from the front edge of the north wall" is from the north wall's exterior face to the opening's nearer (north) rough-opening edge; centered openings are centered between the host's exterior ends; window sills are 35 in and heads 80 in above the floor (height 45 in); new wall 1's north face is 312 in from the north exterior face and it runs between the east and west walls' interior faces (T joins); new wall 2's east face is 144 in from the east exterior face and it runs from the south wall's interior face to new wall 1's south face; no doors in the new walls; all walls 4 in thick, exterior walls function existing, the two new walls function new; (b) other references (owner to state).
- Recommendation: (a). It is the plain reading of the G-2 wording.
- Answer: (a) the plain reading of the G-2 wording (owner, 2026-11-26).

## Q-63: The extension (T-121, status: answered)
- Context: G-2 gives the extension's outline (on the east wall from 36 in off the north exterior face to 36 in off the south exterior face, 64 in out) and a shed roof with its high edge at 108 in on the east wall and its low edge at 96 in at the outer side (rise 12 in over a 64 in run, 10.6 degrees). It does not say whether the extension has walls, and the east wall has no opening into it.
- Options: (a) enclosed: three new 4 in walls (north, east, south) whose exterior faces lie on the outline, no openings, and the shed roof over the outline with its ledger on the east wall's exterior face, high edge 108 in, low edge 96 in, overhang, thickness and fascia Proposed; (b) open lean-to: the roof only, on the same footprint; (c) as (a) with a door or opening the owner specifies.
- Recommendation: (a), unless the extension is open.
- Answer: (c) enclosed, with a door 48 in wide and 96 in tall whose near edge is 103 in from the north wall's front edge, in the shop's east wall, opening into the extension (owner, 2026-11-26).

## Q-64: Equipment sizes and positions (T-121, status: answered)
- Context: G-2 sizes the table (48 x 82 x 36 in), tool chest (20 x 42 x 56 in) and four storage racks (24 x 80 x 76 in) as X x Y x Z, but not the band saw, belt sander, bench grinder, CO2 laser, drill press or file cabinet, and gives no positions. Each occurrence needs a size and a stored position; the agent may not compute coordinates (P2), and the defaults catalog has no equipment sizes.
- Options: (a) the owner gives a footprint and height for the six and a position for every item (for example "against the east wall, 24 in from the north wall"); (b) sizes for the six from the owner, positions left free so the items are listed as underconstrained, each starting at a position the owner states roughly; (c) leave the six unsized items out until models are chosen.
- Recommendation: (a). The shop is the vertical slice, and an unplaced item is either a guess or a clash.
- Answer: sizes are not important now; Claude proposes realistic sizes, all with source Proposed (owner, 2026-11-26). Proposed, X x Y x Z in inches: band saw 30 x 26 x 68, belt sander 30 x 20 x 48, bench grinder on pedestal 20 x 14 x 44, CO2 laser 56 x 36 x 42, drill press 24 x 16 x 66, file cabinet 15 x 28 x 52. Positions (owner, 2026-11-26): any positions within the large room (north of new wall 1). The fixture script states a fixed position for each item, with source Proposed, chosen so no footprint overlaps a wall or another item; they are written into the script, not drawn at random when it runs, so the same script gives the same document (5.5). Items carry no dimensions to the walls, so they are listed as underconstrained.

## Q-65: Unsure measurements and wall height (T-121, status: answered)
- Context: the Done when needs every measurement the owner marked unsure to be a Measured constraint with a tolerance. G-2 marks none. G-2 also gives no wall height; the catalog proposes 120 in floor to floor (above the 109 in garage door and the 108 in ledger).
- Options: (a) every G-2 value is UserStated, so no Measured constraints; wall height stays Proposed and is listed by required-parameters; (b) the owner names the unsure values with tolerances and states the wall height.
- Recommendation: (b) if any value was taken off the paper plan by scale rather than measured; otherwise (a).
- Answer: no unsure measurements, so every G-2 value is UserStated and the Measured line of the Done when has nothing to check; wall height 120 in, UserStated (owner, 2026-11-26).

## Q-66: Arguments of the entity-creating commands (T-120b, status: answered)
- Context: T-120b gives CreateWall, AddConstraint and PlaceOccurrence their arguments and adds creation commands 8.2 lacks (Q-60). Every new id is `Uuid::derive(idempotency_key, "command", ordinal)` (8.1). A wall's layers name materials, and no command creates a material either.
- Options: (a) the following, where every optional size left null takes the catalog default with source Proposed (6.4), references are checked to exist (UnknownEntity otherwise), a new error InvalidArguments covers inconsistent arguments, and solving, joins, space boundaries and roof derivations happen at commit as now (CreateOpening and PlaceOccurrence also solve once to store their start or center):
  - CreateWall {storey, node_a, node_b, direction, function, layers (null = catalog interior stud wall), left_extent (required with layers; null with the catalog wall = its 2 1/4"), base_offset (null = catalog 0), top (null = storey), join_priority (null = 0; ties go to the lowest id, as today)}: ordinal 0 the wall, 1 its new layer set; label W-nnn. With the catalog wall, materials "Gypsum board" and "Wood stud" are created on first use with ids derived from the project id, so later walls share them;
  - AddConstraint {kind (any of 7.1, as stored), status (null = driving), source, provenance (null)}: Equal must name two Distance constraints; a tolerance only with source Measured (null tolerance on Measured = the 7.5 default 1/4"); conflicts show in the proposal and block commit as now;
  - PlaceOccurrence {storey, element_type, placement (as stored, 6.3), clearance (null = catalog 0 on every side), fixed (false), overlap_allowed (false), light (null)}: label EQ-nnn;
  - added (DEC-3): CreateDatum {name, geometry}; CreateMaterial {name, tile_size (null), properties ({})}; CreateSpace {storey, name, seed, finishes (none)}; CreateSlab {storey, boundary, thickness (null = catalog 4"), elevation (null = 0, the slab top at the storey floor)}; CreateCeiling {storey, boundary, thickness (null = catalog 1/2"), elevation (null = the storey's default ceiling height)}; CreateRoof {storey, footprint, slope_direction (required without a ledger, derived with one), high_edge_height, low_edge_height, pitch, ledger, overhang (null = catalog 12" each side), thickness (null = catalog 8"), fascia_depth (null = catalog 6"), material_slots ({})}; CreateElementType {name, declared_dimensions, fidelity (null = proxy), properties ({}), source, license}, with no model (assets arrive in Phase 3);
  - schemas/cli regenerated; tests per command (ids, defaults, errors, round trip) plus a CLI transcript that builds a one-room document with all of them and solves with no Conflicts;
  (b) the same but every optional value required (no catalog defaults); (c) one generic CreateEntity {collection, entity} instead of the added commands.
- Recommendation: (a). It follows CreateOpening's existing pattern, keeps 7.4's provisional model working, and named commands get exact schemas that the agent (Phase 4) can be checked against.
- Answer: (a) (owner, 2026-11-26).

## Q-67: Slab extent in the 3D model (found at G-4 preparation, status: answered)
- Context: every slab in both fixtures uses `Boundary::FromSpace`, which is the Space outline (the walls' inner faces, T-109). Walls stand on z = 0 and the slab runs from z = 0 down by its thickness, so under every door void, the wall thickness has no floor and the outside shows. Measured in target/slice: shop slabs stop at x = 4 and 212 and y = 4 and 428, inside the 0 to 216 by 0 to 432 shell; the L-room slab spans 3 to 237 inside walls whose faces are at -3 and 243. 6.1 gives the slab boundary as "explicit or from Space" only.
- Options:
  - (a) Add a boundary `FromSpaces { spaces }`: the union of the listed Spaces and the walls that bound them, out to the bounding walls' far faces. It is derived from the solved walls, so it follows them when they move (P2). Each fixture gets one slab per contiguous floor: the shop gets one slab over its four rooms and the extension (out to x = 280), and the L-room one over its room. Ceilings keep `FromSpace`. The DXF SLABS layer then shows the outer outline. This needs a DEC, since 6.1 lists only explicit or from-Space boundaries.
  - (b) Keep FromSpace and also add a thin slab piece under each door and opening void in the glTF only. Then the 3D model and the document disagree on where the floor is.
  - (c) Explicit slab outlines at the exterior faces, written into the fixture scripts. This needs no code, but the slabs would not follow the walls if the walls move.
- Recommendation: (a).
- Answer: (a) (owner, 2026-11-27). Recorded as DEC-5.

## Q-68: Shed roof placement (status: answered)
- Context: two separate defects.
  - The overhang (catalog 12 in, Proposed) is applied to all four edges, including the ledger edge. The shop roof therefore starts at x = 204, 12 in west of the east wall's exterior face (216), passing through the 4 in wall and 8 in into the shop.
  - Heights are the roof's top surface at the bearing lines (Q-44, Q-55), and the 8 in thickness hangs below. At the ledger the top is 108 and the underside 100. At the low side the top is 96, the same as the extension walls' 96 in tops, so those walls pass through the whole roof thickness.
  - In the L-room fixture (my numbers, T-121), the footprint is the Space (the inner faces, 3 in inside the walls), and the high edge of 132 in with 2:12 over 174 in brings the low side down to 103 in. That is 17 in below the 120 in wall tops and below the 108 in ceiling.
- Options:
  - (a) Change the roof's own rules:
    - a ledger edge takes no overhang (6.5 says eave overhang, and a ledger edge is not an eave);
    - the stated heights are the roof's underside (the bearing surface) at the bearing lines, with the thickness above it;
    - a footprint should be the bearing walls' exterior outline, so the L-room roof uses the Q-67 (a) outline and the extension keeps its outline at the extension walls' exterior faces;
    - the L-room roof is re-dimensioned to bear on its walls: low edge 120 in at its low side, high edge from the 2:12 pitch, and its walls follow the roof (Q-69).
    This changes the answers of Q-44 (the surface measured) and Q-55 (where the thickness goes).
  - (b) Only make the ledger edge's overhang zero, and keep heights on the top surface. Then for G-2's 108 and 96 to hold as stated, the walls would need tops at 100 and 88.
- Recommendation: (a). A builder states where the rafters bear, which is the underside.
- Answer: (a) (owner, 2026-11-27). This supersedes Q-44 on the surface measured (now the underside) and Q-55 on where the roof thickness goes (now above the underside).

## Q-69: Gaps between flat wall tops and a sloped roof (status: answered)
- Context: wall tops are flat (WallTop::Storey or Height). Under a sloped roof, walls that run along the slope leave a wedge-shaped gap above them, or pass up through the roof. On the shop extension, the north and south walls (96 in tops) have up to 4 in of gap near the east wall and stick up through the roof further out. D-4 and 6.5 make the roof the one exception to flat tops.
- Options:
  - (a) Add `WallTop::Roof { roof }`: the wall's elevation profile (already 2D, T-108) takes the roof underside as its top edge. For a wall along the slope that edge is a sloped line. For a wall across the slope, the top is level at the underside's height on the wall's higher face, so no gap opens (it reaches at most one wall thickness times the pitch into the roof, hidden inside it). Walls stay extruded 2D profiles (D-4), but they are a second non-flat exception to 6.5, so this needs a DEC. The extension walls' Proposed 96 in tops become derived from the roof.
  - (b) A separate infill element (a triangular prism) between each flat wall top and the roof underside, generated in the exports only.
  - (c) Leave the gaps for v1.
- Recommendation: (a). The wall is one element in the model, the DXF and UE, rather than two.
- Answer: (a), provided it is as predictable as the rest (owner, 2026-11-27). Recorded as DEC-6, which fixes the arithmetic: integer nanometers, heights along the slope rounded half to even (5.1), the same input giving the same profile.

## Q-70: Shared vertices in the GLB (status: answered)
- Context: each element is one mesh, but every triangle face has its own copies of its corner vertices so that each face carries its own normal (flat shading, Q-55). A box corner is therefore stored three times (24 vertices for 8 corners). Tools that do not merge vertices on import see disconnected faces, not a closed solid.
- Options:
  - (a) Shared, indexed vertices with no NORMAL attribute. The glTF 2.0 spec says that when normals are missing, clients must calculate flat normals. Each element becomes one closed, welded solid, and the files shrink by about two thirds. Risk: whether UE 5.8's glTF importer computes flat normals rather than smoothing them is not verified. G-4 would check it, and if it smooths, fall back to (b).
  - (b) Keep the split vertices (the usual glTF way to carry flat shading) and document that importers should merge vertices.
  - (c) Both: welded shared vertices with no normals in the Scene Package element GLBs, which UE is the only reader of, and split vertices with normals in the whole-model GLB for other tools.
- Recommendation: (a), confirmed at G-4. The Scene Package's collision prisms are unaffected either way.
- Answer: (a), with UE 5.8 import checked at G-4 and (b) as the fallback (owner, 2026-11-27). This supersedes Q-55 on normals.

## Q-71: Where the Q-67 to Q-70 fixes go (status: answered)
- Context: the defects are in T-109 (slabs), T-115 (roof), T-119 (GLB) and the T-121 L-room fixture, not in T-122. CLAUDE.md allows one task per session. G-4 should not run on the current GLBs.
- Options: (a) add T-122b "Slice geometry fixes" to docs/PLAN.md before G-4, covering the answers to Q-67 to Q-70 and regenerating fixtures and goldens. T-122 stays open until G-4 passes on its output. (b) a separate task per question.
- Recommendation: (a). The four fixes share the goldens and are checked together at G-4.
- Answer: (a) T-122b added to docs/PLAN.md before G-4 (owner, 2026-11-27).

## Q-72: How to close REVIEW-1 C-2, the Phase 1 exit criteria (status: answered)
- Context: the Phase 1 exit (PLAN section 6) needs T-101 to T-122 done, gates G-2, G-3 and G-4 passed, and S-1, S-3 and S-7 recorded in docs/DECISIONS.md. Spec 14 makes the Phase 1 exit "S-1, S-3 and S-7 pass for DXF and glTF". Where things stand:
  - G-2 and G-3 have passed, and S-7 is recorded (DEC-1).
  - S-1 is recorded as DEC-4, which is still a draft. Its first evidence line says 102 Proposed values. The T-122b re-run line below it gives the current 92.
  - G-4 has not run. It is a hand check in the UE 5.8 editor (docs/SLICE.md), so only the owner can do it. T-122 stays open until G-4 passes (Q-71).
  - S-3 is not recorded. glTF has a test (`l_room_fiducials_land_at_the_expected_gltf_coordinates`), and the Scene Package lists the fiducials. UE is checked at G-4. The DXF writes no datums or fiducials (REVIEW-1 H-2), so S-3 cannot pass for DXF as built.
  - None of this is a code task except H-2.
- Options:
  - (a) Close C-2 in this order:
    1. Add a task T-191 "L-room fiducials in the DXF" (H-2). The DXF writes each Point datum on a DATUMS layer as a POINT plus its name as TEXT. A test reads the L-room DXF back and finds F-A to F-D at (0, 0), (240, 0), (240, 96) and (0, 180) in inches, to the nanometer. Goldens are regenerated.
    2. The owner runs G-4 on the regenerated `cargo xtask slice` output.
    3. Claude Code drafts DEC-7, "S-3 result". It covers the DXF (T-191 test), the glTF (existing test) and UE (G-4 readings), plus the G-4 outcomes SLICE.md asks for: the measured dimension, the Q-70 shading and screenshots.
    4. The owner approves DEC-4 and DEC-7.
    5. C-2 is marked closed and `phase-1` is tagged.
  - (b) Run G-4 now. Record S-3 for glTF and UE only, and defer S-3 for DXF to a later phase. This changes spec 14's Phase 1 exit, so it needs a DEC approved by the owner. AutoCAD registration was already checked against a drawing at G-3 (S-7), but on the shop, not on the L-room fiducials.
  - (c) As (a), but also check the DXF fiducials by hand in AutoCAD 2018 (ID command on each point) at a repeat of G-3. This adds an owner step and checks nothing the T-191 read-back test does not.
- Recommendation: (a). It meets the exit criteria as written, needs no change to the spec, and keeps the DXF check automated. G-4 can run before or after T-191, because T-191 does not change the GLB. Running it after means only one regenerated slice to check.
- Answer: (a) (owner, 2026-11-27). T-191 added to docs/PLAN.md.

## Q-73: How to close REVIEW-1 H-3, a torn log line (status: answered)
- Context: Q-47 (a) has each commit append one line to log.jsonl and flush it before answering. A crash or power loss during that append can leave a partial last line, and `open` then fails with CORRUPT_PROJECT on every subcommand, with no way to recover the good entries (REVIEW-1 H-3). Spec 8.4: "Commit is atomic."
- Options:
  - (a) Keep Q-47's append and flush. A commit is answered only after its whole line, ending in a newline, is flushed, so a final segment with no trailing newline was never committed. `open` ignores that segment (it may be any bytes, including invalid UTF-8), and the next append truncates the log back to its last newline before writing. A newline-terminated line that does not parse is still CORRUPT_PROJECT. Read-only subcommands never write the file.
  - (b) Each commit writes the whole log to a temporary file, syncs it and renames it over log.jsonl, so the file is always the old log or the new one. `open` stays strict. Each commit costs the size of the log, and a project already torn stays unopenable.
  - (c) Both (a) and (b).
- Recommendation: (a). It keeps the Q-47 layout and cost, matches what "committed" already means (the answer comes only after the newline is flushed), and recovers projects torn before the fix.
- Answer: (a) (owner, 2026-11-27). T-193 added to docs/PLAN.md.

## Q-74: How to triage REVIEW-1 M-1 to M-10 and close Phase 1 (status: answered)
- Context: PLAN section 11 says each review finding is either accepted as a task (T-190 and up) or recorded in docs/DECISIONS.md as not needed, and `phase-N` is tagged when the findings are closed. C-1, C-2 and H-1 to H-5 are closed (T-190 to T-195; T-196 fixed zero-length DXF dimensions from an owner report). M-1 to M-10 have not been triaged. `phase-1` was tagged at `737f67c` when C-2 closed (Q-72), before T-192 to T-196. Two later changes also touch outputs a gate checked by hand: T-195 adds a PROPOSED layer to provisional DXFs (G-3 opened the DXF in AutoCAD 2018), and T-195 and T-196 change the L-room slice files G-4 imported (only GLB root `extras` and DXF content, not geometry).
- Proposed triage, item by item:
  - M-1 (13.2 inverse deltas): accept. Core has no inverse delta at all (`grep -i inverse crates/core/src` is empty), so the task builds the inverse of MoveWall, MoveOpening, MoveOccurrence and SetConstraintValue and a proptest that applying it restores a byte-identical document.
  - M-2 (T-106 timing never enforced): accept. `cargo xtask check` runs the timing test in release, on a mixed workload of 500 walls, openings and occurrences with 1,500 constraints, under 50 ms.
  - M-3 (stale Khronos validator result): accept as an owner step, not a task. Re-run the Khronos glTF Validator on the current golden and on the slice shop.glb and l-room.glb, and add the hashes and results to DEC-2.
  - M-4 (float lint gaps): accept. The lint also flags decimal literals and any identifier containing `f32` or `f64` in core.
  - M-5 (no tooling for "no panics" and "never wraps"): accept, scoped. `overflow-checks = true` in the release profile, and core denies `clippy::unwrap_used`, `expect_used`, `panic` and `indexing_slicing` outside tests, rewriting the indexed paths the review lists. `arithmetic_side_effects` is left out: it would flag every i128 operation that is already bounded, and checked arithmetic at the boundaries (H-1, T-101) is the rule.
  - M-6 (6.7 baseline value): accept. ExistingConditionEdit carries the baseline value (first committed state) for each changed field, with a test for an edit made after an earlier edit.
  - M-7 (no migrations): decision, not a task. DEC entry: schema_version stays 1 and the parser rejects others; the migration hook and its test come with the first schema change, which must add them before the version bumps.
  - M-8 (unbounded CLI output): decision, defer to Phase 3. DEC entry: the 8 KB bound and pagination of 9.8 are built with the tool surface (T-301 to T-308), which the CLI then shares; until then the CLI is a development interface.
  - M-9 (fallback error built by string formatting): accept. Small fix with a test that a message containing `"` and `\` gives valid JSON.
  - M-10 (9.4 echo rule): split. Accept the echo text: Proposal carries the resolved commands rendered in canonical plain language, with a table test. Decision for the confirmation step: the app confirms in Phase 2 (T-2xx) and `apply` stays a one-call commit for scripts and fixtures; an interactive CLI prompt is not built (DEC entry).
- Options for the tag:
  - (a) When the accepted tasks are done, move `phase-1` to that commit (delete and re-push the tag; anyone who fetched the old tag keeps it until they fetch with --force).
  - (b) Keep `phase-1` at `737f67c` and tag `phase-1-review` at the commit that closes the last finding.
  - (c) Keep `phase-1` where it is and record in DECISIONS.md that the medium findings are closed in Phase 2's first tasks.
- Options for the gates: (i) the owner re-opens the slice shop.dxf in AutoCAD 2018 (repeat of G-3, no repair prompt, PROPOSED layer readable) together with M-3; (ii) no repeat, since T-195 adds only TEXT entities and a layer of the kinds G-3 already accepted.
- Recommendation: the triage as proposed (T-197 to T-203 for M-1, M-2, M-4, M-5, M-6, M-9 and the M-10 echo; DEC entries for M-7, M-8 and the M-10 prompt), tag option (b), which closes the findings as section 11 asks without rewriting a published tag, and gate option (i), done in the same sitting as M-3.
- Answer: as recommended (owner, 2026-11-27): the triage as proposed, tag option (b), gate option (i). PLAN section 11 gives review tasks only T-190 to T-199, and T-201 and up belong to Phase 2, so the recommendation's T-197 to T-203 are numbered T-197, T-198, T-199 and T-199b to T-199e, following the T-122b precedent. Tasks added to docs/PLAN.md; DEC-8 (M-7), DEC-9 (M-8) and DEC-10 (M-10 confirmation) added to docs/DECISIONS.md.

## Q-75: What the inverse delta of a move cannot restore (T-197, status: answered)
- Context: 13.2 says that for move and set-value commands "the inverse delta" restores a byte-identical document, and T-197 asks for a proptest over random documents showing that. Two parts of the current model make that false for some documents, whatever the inverse is:
  1. Provenance. `set_dimension` (crates/core/src/command.rs) stamps `source: user_stated` on an opening's offset or a wall-mounted occurrence's offset whenever it sets one, because a move states the dimension (Q-39, grid.rs). If that offset was Measured, Proposed or Imported before the move, the forward move makes it UserStated, and no MoveOpening, MoveOccurrence or SetConstraintValue can set it back: the value returns, the source does not. Constraint values, node coordinates and floor or ceiling centers keep their source, so they are not affected.
  2. Acknowledgments. `derive` prunes an acknowledgment whose violation is gone (Q-35). If a move clears an acknowledged violation, the inverse brings the violation back unacknowledged, so the document differs and the inverse proposal is blocked. No command adds acknowledgments yet, so this arises only for a document that already holds them.
  Stored-state undo (8.4) restores both exactly and is unaffected.
- Options:
  - (a) The inverse restores values only. Core computes the inverse of a move as the same move (same reference, axis, edit and absorb) by minus the displacement measured in the document before the commit, and of a SetConstraintValue as the prior value. The proptest generates documents whose movable offsets are UserStated and which hold no acknowledgments, and asserts byte-identity there; unit tests pin the two exceptions (the offset comes back UserStated with its old value; the pruned acknowledgment does not come back). A DEC entry records that 13.2's inverse-delta byte-identity holds under those two conditions, and that undo is the exact restore.
  - (b) As (a), and SetConstraintValue gains an optional `source` (omitted means user_stated, so existing logs, fixtures and goldens are unchanged); the inverse of an offset edit carries the prior source. Exception 1 then closes for every document; exception 2 stays as in (a). Cost: a command can write a Measured, Proposed or Imported source, which today only creation and defaults do, and the grid rule (5.3) must decide whether a non-user-stated value is checked.
  - (c) Moves stop restamping offsets, so an offset keeps its source when moved. This reverses Q-39's "a move states the dimension": a moved Proposed offset would stay Proposed and keep the model provisional (7.4).
- Recommendation: (a). It changes no command or log format, keeps Q-39, and the two exceptions are provenance and acknowledgment bookkeeping rather than geometry; the exact restore already exists as undo.
- Answer: (a), as recommended (owner, 2026-11-27). Recorded as DEC-11.

## Q-76: What the echo text says (T-199e, status: answered)
- Context: T-199e asks for "each resolved command in a Proposal" to get a canonical plain-language rendering, for example "Move L-003 4 in toward the east along W-007", using labels, never ids, where a label exists. Three points are not fixed by 9.3, 9.4 or the plan:
  1. Moves. Q-39 resolves a move into SetConstraintValue commands, and those are what `Proposal.resolved` and the log hold. A move therefore never appears in `resolved`, so rendering `resolved` alone can never produce the plan's "Move ..." sentence; rendering only the submitted move hides which dimensions change, which is what is committed.
  2. Directions. Commands carry an axis and a sign (5.4: X east, Y north). 9.3 says compass terms are used only if the user uses them, but a command does not record the user's words, and core has no view context, so the spec example's "(east is your right in the current view)" cannot come from core.
  3. Names. Only walls and occurrences have labels. Datums, storeys, spaces, materials and element types have names; openings, constraints, nodes, slabs, ceilings, roofs and variant slots have neither.
- Options for moves:
  - (a) One sentence per resolved command: a move reads only as its edits, e.g. `Set the distance from datum "West" to W-002 left face along X from 10'-0" to 11'-0"`.
  - (b) One entry per submitted command: a move reads `Move W-002 left face 1'-0" toward +X`, followed by its resolved edits as in (a), e.g. `Move W-002 left face 1'-0" toward +X: set the distance from datum "West" to W-002 left face along X from 10'-0" to 11'-0"; W-005 moves with it`. Other commands read as in (a). A Target motion shows the displacement measured on the derived state the move saw (`edit::displacement`, as T-197 uses), plus "to <target>".
- Options for directions: (i) axis terms, "toward +X", "toward -Y"; (ii) compass terms always, "toward the east" (5.4); (iii) both, "toward +X (east)".
- Proposed naming rule (one option, unless the owner wants another): a label where one exists (W-002, EQ-012); otherwise a name in quotes with its kind (datum "West", storey "Level 1", space "Shop", material "Oak", type "Band saw"); otherwise a description from labeled or named things and display lengths: an opening as `the door in W-002 at 3'-6" from <its reference>`, a constraint as its kind and two references (`the distance from datum "West" to W-002 left face along X`), a node as `node at (10'-0", 4'-0")`, a slab, ceiling or roof as `the slab of storey "Level 1"` with its first boundary vertex if the storey holds more than one. Every length in feet-inches-fractions at 1/16 in, with a leading ~ off the grid. Default-filled values are marked `(Proposed)`. The seven kinds with no arguments yet (split_wall, merge_walls, rotate_occurrence, delete_entity, remove_constraint, apply_operator, remove_operator) cannot reach a proposal (`apply` returns NotYetImplemented); they render as their kind in words until their tasks define arguments. Undo and redo render as "Undo commit <n>" and "Redo commit <n>".
- Shape: `Proposal.echo: Vec<String>`, after `resolved`, built by `propose` (so it is covered by the proposal id check in `commit`). The four CLI response schemas gain the field; no other golden changes. The app (Phase 2) adds the view-relative part (9.3, 9.4) and the confirmation (DEC-10).
- Recommendation: (b) with (i), and the naming rule as proposed. (b) keeps the user's intent (the plan's example) and shows exactly what is committed; (i) is exact and never introduces compass terms the user did not use (9.3), leaving view-relative wording to the app, which knows the view.
- Answer: (b) with (i), and the naming rule as proposed (owner, 2026-11-27).

## Q-77: Licenses, the session token and "save" for the app host (T-201, status: answered)
- Context: T-201 asks for an eframe app with open, save and autosave that serves the command API over a named pipe with a per-session token (3.1, D-14), with the CLI attaching when the app runs. Three points block it:
  1. Licenses. A cargo-deny probe in a scratch crate (deny.toml copied from the repository): eframe 0.37 with `default-features = false, features = ["glow"]` passes. Its defaults do not: `default_fonts` pulls epaint_default_fonts (`(MIT OR Apache-2.0) AND OFL-1.1 AND Ubuntu-font-1.0`), and the clipboard (arboard, clipboard-win, error-code) is BSL-1.0. Without default fonts egui has no font to draw text with; without the clipboard, text fields have no copy and paste. For the pipe, the `interprocess` crate (2.x) pulls recvmsg and doctest-file (0BSD). BSL-1.0 and 0BSD are both on the FSF's list of GPL-compatible licenses; OFL-1.1 and the Ubuntu Font Licence are free font licenses that the FSF does not list as GPL-compatible.
  2. How a client finds the host and its token. 3.1 says a client attaches "over a local named pipe with a per-session token" but not how the CLI, started on its own, learns the pipe name and token. Writing them to a file breaks the CLAUDE.md hard rule "Never write secrets (API keys, tokens) to files".
  3. Save. Each commit is already flushed to log.jsonl before it is answered (Q-47, Q-73), so the app never holds committed work that is unsaved. The task doesn't say what "save" and "autosave" mean on top of that.
- Options for licenses:
  - (a) Add BSL-1.0 and 0BSD to deny.toml; use eframe without `default_fonts` and load a system font (Segoe UI from the Windows fonts folder) at run time, so no font ships in the build; keep the clipboard; use `interprocess` for the pipe.
  - (b) Leave deny.toml as it is: eframe without `default_fonts` or the clipboard, a system font at run time, and the pipe written directly against `windows-sys` (MIT OR Apache-2.0) with `unsafe` FFI in the app and CLI crates (core stays free of unsafe).
  - (c) As (a), and also allow OFL-1.1 and Ubuntu-font-1.0 so egui's bundled fonts ship (needed anyway for the later wasm32 build, which has no system fonts).
- Options for the token:
  - (i) While the app has a project open, it writes `host.json` (pipe name and a random 256-bit token) next to project.lock and deletes it on close. Any client that can read the project folder can attach. A DEC entry records that this session token is a local capability that lasts only as long as the app runs, not a credential for an outside service, so the hard rule doesn't cover it.
  - (ii) The token is never written. The app shows it, and the user passes it to the CLI in an environment variable (`ARCHVIZ_TOKEN`); the pipe name is derived from the project folder. Every CLI call then needs a manual step.
  - (iii) No token. The pipe's OS security descriptor admits only the current user. This deviates from 3.1 and needs a DEC entry.
- Options for save:
  - (x) Open opens a project folder (and New creates one). "Save" is "Save a copy as": it copies genesis.json and log.jsonl to a new folder. Autosave is the existing rule that a commit is on disk before the app shows it. A proposal that hasn't been committed is not saved.
  - (y) As (x), and the app also autosaves its pending proposal (the draft commands under review) to `draft.json` in the project folder every N seconds and offers it back on reopen.
- Recommendation: (a), (i), (x). (a) adds two short permissive licenses the FSF lists as GPL-compatible and keeps unsafe FFI out of our code; the font question for wasm32 can wait for that task. (i) is the usual local-host pattern; the token only stops other local programs that can't read the project folder, and it is gone when the app closes. (x) adds no second store next to the log.
- Answer: (a), (i), (x), as recommended (owner, 2026-11-27). Recorded as DEC-12 (licenses) and DEC-13 (host.json and the token).

## Q-78: How the user gets four walls in the app, and what "a wall thickness" sets (T-203, status: answered)
- Context: T-203's Done-when is "a user can build a rectangular room from four typed dimensions and a wall thickness". T-203's Build adds Distance constraints (pick two references, type a value, see the parser echo), underconstrained and conflict highlighting, and an interview panel for required parameters. It adds nothing that creates the room itself. After T-201 and T-202 the app can open or create a project, draw it, select, and propose drags; it cannot create a storey, datum, node or wall. No Phase 2 task (T-201 to T-208) adds wall creation either, yet G-5 has a non-expert "model a small plan in the app". Three further points:
  1. Commit. T-202 only proposes ("review and commit are T-204"). A dimension that never commits cannot build a room, and T-203 depends on T-202, not T-204.
  2. Thickness. A wall's thickness is its layers: the catalog wall is 1/2" gypsum, 3 1/2" stud (core), 1/2" gypsum, left extent 2 1/4", all Proposed (6.4). The interview panel lists each layer of each wall (12 rows for four walls). "A wall thickness" is one value.
  3. The four dimensions. With an origin datum, a rectangle is fixed by four Distances: datum to the west wall and datum to the south wall (both 0 when the datum is at a corner), plus width and depth. Which faces the width and depth measure (6.2) is the user's choice when picking references.
- Options for creating the walls:
  - (a) Add a task T-202b "Draw walls" before T-203: a plan-view tool that places a storey and an origin datum on first use if the project has none, then draws axis-aligned walls by clicking snapped points (3.1, 5.3), each a catalog wall with Proposed layers, chained into closed rectangles or open runs. T-203 then starts from walls drawn this way. Covers G-5.
  - (b) T-203 adds only a "New rectangular room" button: one proposal that creates the storey and origin datum if missing, four nodes at a provisional 10'-0" x 10'-0" square (Proposed placeholders, which the dimensions then drive), and four catalog walls with no constraints. The four typed dimensions and the thickness make it the user's room. Smaller, but G-5 would still need a general wall tool later.
  - (c) T-203 adds no creation tool: the room's walls come from the CLI or the agent, and the Done-when test starts from four walls created through the command API. A non-expert could not do it alone in the app.
- Options for commit: (i) adding a dimension or setting a thickness commits once the user confirms the parser echo and the proposal echo in the dimension box (the app confirmation of DEC-10); T-204 later routes these through its review panel; (ii) T-203 proposes only, and the Done-when is checked after T-204.
- Options for thickness: (x) the interview panel groups walls with the same layer set, and typing a total thickness sets the core layer to (total - the non-core layers), keeping the finishes and the reference line on the core center, through SetWallLayers with source UserStated, for every wall in the group; each layer can still be edited on its own; (y) the user types each layer of each wall.
- Recommendation: (a), (i), (x). (a) is what G-5 needs and keeps T-203 as written; (i) lets T-203 meet its Done-when on its own, with the confirmation the user already sees; (x) matches "a wall thickness" (a 6" wall sets the stud to 5") without hiding the layers.
- Answer: (a), (i), (x), as recommended (owner, 2026-11-27). T-202b "Draw walls" added to docs/PLAN.md before T-203; T-203 now depends on T-202b and its Build states (i) and (x).

## Q-79: Which grid a pointer snaps to (T-202, T-202b, status: answered)
- Context: owner testing T-202b. The plan view draws the finest grid step at least 12 px apart (1/16 in up to 500 ft), but a click or drag always snaps to the 1/16 in grid, so zoomed out a point lands between the drawn lines at values such as 12'-1 11/16". Spec 3.1 and 5.3 require only that a pointer value lie on the 1/16 in grid before it becomes a command argument; neither they nor T-202 or T-202b say which grid the pointer snaps to. The drawn steps 3 in, 5 ft, 50 ft and 500 ft are not powers of 2.
- Options: (a) snap to the visible grid step, an on-grid reference within 8 px still winning; every step is a multiple of 1/16 in, so 5.3 holds. (b) keep 1/16 in at every zoom. (c) the visible step, with a modifier key for 1/16 in.
- Recommendation: (a): the point lands on the line the user sees, precision is unchanged, and exact values come from dimensions (T-203).
- Answer: (a) (owner, 2026-11-27), and the steps are always usable values, powers of 2 where possible. T-202c added to docs/PLAN.md.

## Q-80: App tests hang intermittently when Sessions run in parallel (T-203, status: answered)
- Context: while checking T-203, `cargo xtask check` hung in the app test binary, which spun on CPU with several Session tests "running for over 60 seconds", including T-202b's `a_discarded_or_stale_proposal_commits_nothing`. The hang is on main without the T-203 changes: three runs of `cargo test -p archviz-app` on main gave ok, a hang (killed at 240 s), ok. With `--test-threads=1` all 50 app tests (T-203 included) pass every time, as do all other workspace tests; fmt and clippy are clean. Likely cause, not yet confirmed: `host::Server::drop` (T-201) wakes its accept loop with one `connect` and then joins the thread; if that connect fails (no pipe instance listening at that moment) the join never returns, and the accept loop's `Err(_) => continue` can spin. T-203 adds three tests that open Sessions, so the race comes up more often.
- Options: (a) add a task T-201b before committing T-203: make host shutdown wait-free (retry the wake connect with a bound, or stop the accept loop without a connect) and add a test opening and dropping many Sessions in parallel; T-203 commits after it. (b) Commit T-203 now with the app's Session tests serialized (a shared test mutex), and fix the host in a later task. (c) Commit T-203 now as is; the check may need re-running.
- Recommendation: (a): the hang is a real bug in the host the app ships with (closing a project could hang the app), and (b) or (c) would let the check pass while hiding it.
- Owner (2026-11-27): confirm the cause first, then (a).
- Investigation (2026-11-27): the cause is not confirmed; the hang was not reproduced. Not one hang in 69 runs of the app tests after the first 3 hangs in about 6 runs: parallel runs with and without a timestamped log at each step of Session open, request, Server drop and the accept loop; three test binaries at once; and runs straight after 4 forced rebuilds. A new cli stress test started and stopped 320 hosts across 8 threads in 1.3 s with no failed wake connect. One mechanism fits the code but was never observed: interprocess 2.4.10's default `Stream::connect` has no timeout (`connect_spin_loop` waits on `WaitNamedPipeW` forever and retries while the pipe is busy), so the single wake connect in `Server::drop` could block, or fail and leave `join` waiting. The 73 s of CPU on the hung binary may have been earlier proptest work, so it does not show a spinning thread. No debugger was installed, so no stacks were taken; the owner will install Debugging Tools for Windows (cdb) and ProcDump so the next hang can be dumped and read. The diagnostics and the stress test were removed.
- Open: whether to add T-201b as a defensive fix (a bounded wake connect, with the parallel start/stop stress test as its regression test) without a reproduced failure, or to wait for the next hang and take its stacks.
- Answer: wait for the next hang (owner, 2026-11-27). T-203 commits once `cargo xtask check` passes; no T-201b for now. When the app tests next hang, dump the test process with ProcDump and read every thread's stack with cdb before killing it, then reopen this question with the stacks.
- Reopened (2026-11-27): the next `cargo xtask check` hung, and cdb (attached non-invasively) gave the stacks. Two test threads (`a_discarded_or_stale_proposal_commits_nothing`, and `four_walls` under `underconstrained_walls_include_walls_with_a_free_end`) wait in `JoinHandle::join` inside `host::Server::drop`, so the wake `connect` had returned. Their two accept threads wait in `ConnectNamedPipe`, called from interprocess's `listener::block_on_connect`, so the wake never reached them. Cause: `Server::drop` connects and drops the stream at once. When that happens before the accept thread first enters `ConnectNamedPipe` (a Session dropped right after it opened, with thread start-up slow under load), the server's `ConnectNamedPipe` gets `ERROR_NO_DATA`; interprocess 2.4.10 handles that by disconnecting and calling `ConnectNamedPipe` again, which waits for a client that never comes. The guess above had the place right (a lost wake-up between drop and the accept loop) but the mechanism wrong: the connect succeeds, and its immediate close is lost. A likely fix: keep the wake stream open until `join` returns, so the server's connect completes and the loop sees the stop flag. This affects the app too: closing a project soon after opening it can hang.
- Open: fix it now as T-201b before committing T-203, as first recommended (a).
- Answer: (a) (owner, 2026-11-27). T-201b added to docs/PLAN.md after T-201; T-203 commits after it. The owner also accepts source Derived for the left extent T-203 sets from a typed thickness.

## Q-81: Owner user test of T-203 and T-204: what to change before T-205 (T-203, T-204, status: answered)
- Context: the owner ran the user test script for T-203 and T-204 on build 0807c86 (2026-11-27). All 12 scenarios passed. Notes, in the owner's words where short:
  1. A1: the project folder, name and building text boxes need to be 4x wider.
  2. A2: in the status bar, put the instruction ("pick the first reference") before the coordinates, otherwise unreadable.
  3. A2: highlight the reference under the pointer while picking a dimension, and the picked one once selected.
  4. A3: status text should not be at both the top and the bottom of the window; pick one. Focus on readability.
  5. A4: show dimensions on the plan as measurements that can be selected and deleted, like in AutoCAD.
  6. A6: both faces in the conflict read "right face"; ensure this is correct. It is: the room was drawn counterclockwise, so the west wall runs -Y and the east wall +Y, and each one's right side (6.2, WallFace side) is its outer face. No change.
  7. B4: with auto-commit on, dragging the east wall committed at once. This follows 9.4 as built: the move edits one dimension (8.7 (a)) and nothing else is listed as moving; the north and south walls change length, but core does not count a wall that only stretches as a consequence move. No change unless the owner wants stretched walls counted (then a core change to `consequences`, and a decision entry, since 8.7 defines the list).
- The spec does not cover items 1 to 5 (app layout and drawing), so they are plan changes only. Item 5 uses RemoveConstraint (8.2) through the review panel (T-204) and draws only what the document already holds.
- Open choices, with a recommendation each:
  - (a) Where status lives (item 4). (i) One line in the bottom bar: the mode's instruction first, then the last message (a commit, a refusal, an error), then the pointer coordinates; the top bar keeps only the project controls. (ii) Everything in the top bar. Recommendation: (i), next to the plan where the eye already is.
  - (b) Where a dimension is drawn (item 5). (i) Laid out by the app from the document alone, nothing stored: each Distance is drawn outside the plan's bounding box on the side nearer its references, stacked outward in rows by value then label so the same document always draws the same way. (ii) The user drags a dimension line to place it, and the offset is stored, which needs a schema field and a spec change. Recommendation: (i) now; (ii) can follow if placements prove poor.
  - (c) What a selected dimension can do (item 5). (i) Delete only (the Delete key proposes RemoveConstraint, reviewed in the panel). (ii) Also edit its value by double-click (SetConstraintValue). Recommendation: (i), as asked; editing can come with T-208.
- Recommendation: (a)(i), (b)(i), (c)(i); add T-204b (status and inputs), T-204c (pick highlighting) and T-204d (dimensions on the plan) before T-205. The tasks are written to these recommendations in docs/PLAN.md; change them if the answer differs.
- Answer: (a)(i), (b)(i), (c)(i), as recommended (owner, 2026-11-27). T-204b, T-204c and T-204d added to docs/PLAN.md before T-205; items 6 and 7 need no change.

## Q-82: RemoveConstraint has no arguments yet, and T-204d needs it (T-204d, status: answered)
- Context: T-204d says "Delete proposes RemoveConstraint for it, which goes through the review panel", and its Done when needs Confirm to remove the constraint. In core, `Action::RemoveConstraint` still takes `NoArgs` and `apply` returns NotYetImplemented (command.rs; Q-9 left it for "the task that implements it", and Q-76 renders it as "Remove a constraint" until then). No task in docs/PLAN.md implements it, so a proposal for it cannot be made today. Defining it changes the command contract: the Action schema, the CLI request and response schemas and their goldens, and the echo.
- Also open: 7.1 lets Equal(distance1, distance2) name Distance constraints by id. The spec does not say what removing one of those does.
- Options:
  - (a) Implement RemoveConstraint inside T-204d. Args `{constraint: <uuid>}`. `apply` removes that constraint; an unknown id is UnknownEntity. If an Equal names it, the command is refused with a new error, ConstraintInUse, which names the Equal (remove the Equal first). The echo reads `Remove the distance from <a> to <b> along <axis> (<value>)`, in the words of `describe_constraint`. It has no inverse (inverse.rs reports NotInvertible); undo (8.4) restores it exactly. Schemas and goldens gain the args and the error code.
  - (b) Same as (a), but removing a Distance that an Equal names also removes the Equal, and the diff lists both.
  - (c) Split the core change into its own task (T-204d0, core RemoveConstraint as in (a) or (b)) before T-204d, so the app task stays app-only.
- Recommendation: (a), done inside T-204d. Refusing is more predictable than a cascade (priority order: precision, predictability), and the change is small enough for one task. Choose (c) only if you want the contract change reviewed apart from the app.
- Minor, for the layout in Q-81 (b)(i), unless you say otherwise: "the side nearer its references" compares the midpoint of the references' extents along the dimension line's normal with the center of the plan's bounding box; a tie, or a reference with no extent (a datum line), goes below for an X dimension and left for a Y dimension. Only constraints in the document are drawn; a conflicting constraint that a proposal would add appears in the review panel only, not on the plan.
- Answer: (a), inside T-204d (owner, 2026-11-27); the minor layout points as written.

## Q-83: How an underlay enters the project, is placed, and how its residual is computed (T-205, status: answered)
- Context: T-205 asks for PNG or JPEG import, two-point calibration against a known distance, a residual from a second known distance, and transcribed dimensions entered as Measured constraints with provenance Transcribed. Core already has the types (document.rs `Underlay`, `KnownDistance`, `CalibrationCheck`, `Provenance::Transcribed`; the canonical fixture has one underlay whose `image` is an Asset). What is missing is not in the spec:
  1. No command creates or calibrates an underlay. 8.2 lists none, and DEC-3 (Q-66) added creation commands only for datums, materials, spaces, slabs, ceilings, roofs and element types. Without one, the app cannot put an underlay in the document through the command API, and the agent (6.6, "MAY propose transcriptions") cannot see it.
  2. Where the image file lives. `Underlay.image` names an Asset, but 10 defines exactly two asset kinds (model, texture set), and nothing in the store writes asset files yet.
  3. How the image is placed. `Underlay` stores `origin` (the world point of `calibration.pixel_a`) and `heading` (the world direction of pixel_a to pixel_b). 6.6 says "placed and calibrated by two points and a known distance" but not how the user sets the origin and heading.
  4. How the residual is computed. The scaled length of the check is `calibration.distance x |check pixels| / |calibration pixels|`, a ratio of two square roots, and core has no floats. 5.1 says rational scaling rounds half to even to the nearest nanometer; the sign and what is shown are not stated.
- Options:
  - (1)(a) Add two core commands, recorded in docs/DECISIONS.md: `CreateUnderlay {name, storey, image (asset id), calibration, origin, heading}` and `SetUnderlayCalibration {underlay, calibration, origin, heading, check (optional KnownDistance)}`; core derives and stores `check.residual` (Q-7). Both go through propose and the review panel, undo restores them, and they touch no geometry collection (the done-when test compares every other collection and the solve before and after). Schemas and goldens gain them. (1)(b) Keep the underlay in the app only, in a sidecar file in the project folder outside the log; no contract change, but `Document.underlays` stays unused and the agent cannot see it.
  - (2)(a) Copy the image into the project folder as `assets/<sha256>.<png|jpg>` (written before the proposal, removed by nothing; an unreferenced file is harmless) and record an Asset with `license "client-provided"`, `fidelity Proxy`, `source_url null`, as the fixture does; record in DECISIONS that an underlay image is a third use of Asset outside 10. Decode with the `image` crate (MIT/Apache-2.0, png and jpeg features only), refusing images over 16,384 px on a side or 64 megapixels as a failed import. (2)(b) Add an `image_hash` field to Underlay instead of an Asset (schema change).
  - (3)(i) The user clicks two image points and types the known distance (the parser of T-203, Measured), then picks which plan axis direction that line runs (+X, -Y, -X, +Y; default the one nearest the image vector), so `heading` is an exact quarter turn and the image is rotated to fit; `origin` is a plan point the user clicks, snapped as in 5.3 (default the origin datum). A line on the paper that is not parallel to a wall is then not usable for calibration. (3)(ii) The heading is the image vector's own angle (no rotation), and the user moves and rotates the image afterward by dragging.
  - (4)(i) `residual = check.known.distance - scaled`, signed (positive: the image reads short), with `scaled` computed exactly as round-half-even of sqrt(d^2 x c2 / k2) in integer arithmetic (d the calibration distance in nm, c2 and k2 the squared pixel lengths; pixel coordinates limited to 0..=65,535 so the product fits a 256-bit intermediate). Shown in feet-inches with ~ when off the 1/16 in grid, plus the ratio as a percentage to one decimal in the app only. No threshold or warning, since 6.6 states none. (4)(ii) Unsigned magnitude only.
- Transcribed dimensions, unless you say otherwise: the Dimension tool (T-203) gains a "Transcribed" toggle, available while an underlay exists, that proposes the same Distance with source Measured and provenance Transcribed; it goes through the review panel and Confirm, which satisfies "MUST be confirmed by the user". References are still picked on walls and datums, not on the image (an underlay never drives geometry).
- Recommendation: (1)(a), (2)(a), (3)(i), (4)(i). Commands keep the underlay in the one contract every client sees and make the done-when test a plain comparison; quarter-turn headings keep placement exact and predictable (precision, predictability); a signed residual tells the user which way the scan is off. Choose (3)(ii) if your paper plan is skewed on the photo by more than a degree or two. Since (1)(a) changes the command contract, you may prefer to split it into T-205a (core commands and residual) before T-205 (app import, calibration UI, transcribed toggle).
- Answer: (1)(a), (2)(a), (3)(i), (4)(i), as recommended, inside T-205 (owner, 2026-11-27).

## Q-84: How a wall's function changes, what a user baseline is, and what the diff view shows (T-207, status: answered)
- Context: T-207 asks for "a baseline snapshot; function tags; the ExistingConditionEdit flag on proposals; a diff view showing all three states". Core already has most of the flag: `Wall.function` (existing, new, demolished), `History::baseline` (each entity's first committed state, rebuilt by replaying the log and following undo, T-105 and T-199c) and `Flag::ExistingConditionEdit` with the baseline value of every changed path (proposal.rs, for walls, openings hosted on existing walls and occurrences mounted on them). The app lists flagged elements by name only (review.rs `existing`), not their baseline values; the plan draws existing walls gray and demolished walls red. What is missing is not in the spec:
  1. No command changes a wall's function. 8.2 has none, and CreateWall takes the function only at creation (the app's wall tool always passes New). Without one, a user cannot mark an existing wall for demolition, or correct a wall drawn with the wrong tag, through the command API.
  2. 6.7 allows "a snapshot the user creates" as the baseline, but not how it is stored or what it replaces. The project is genesis.json plus log.jsonl (Q-12), and snapshots are in memory only (Q-10), so a user baseline would be lost on reopen unless the log records it.
  3. What "the diff view" is. 8.3's diff is per proposal (already in the review panel, T-204). 6.7 says it "shows existing, new and demolished elements together", which reads as a whole-plan view by function rather than a per-proposal list.
  4. What a demolished wall does elsewhere. Today it is solved, checked by 7.7 and exported like any wall (only the DXF puts it on WALLS-DEMOLISHED). A new wall built where a demolished one stood is an overlap violation (7.7) that blocks commit.
- Options:
  - (1)(a) Add `SetWallFunction {wall, function}` to the v1 command set, recorded as DEC-15 like DEC-3. Any function to any other; on an Existing wall it is an ExistingConditionEdit whose baseline shows the old function. Its echo reads `Mark W-003 demolished (was existing)`. The seven CLI schemas that carry the Action gain it (reviewed by hand). The app: the wall tool gets an Existing/New toggle (default New), and a selected wall gets "Mark existing", "Mark new", "Demolish" buttons, each a proposal through the review panel. (1)(b) Demolish only (Existing to Demolished) with no other change of function; a wrongly tagged wall is deleted and redrawn. Recommendation: (a).
  - (2)(i) Keep only the first-committed baseline that exists now; no user snapshot in T-207. (2)(ii) Add a log event `set_baseline` (like undo and redo events, no command, no document change) that makes the baseline the document at that version for every entity then present; entities created later still take their first committed state; undo past it restores the earlier baseline. The app gets "Set baseline here" with a confirmation. Recommendation: (i) for T-207. The shop is drawn as existing first and then edited, so the first committed state is the survey; (ii) changes the log format and can be its own task if a real need appears.
  - (3)(a) A "Phases" toggle in the plan view that draws every wall by function with a legend: existing gray, new solid dark, demolished red dashed, and an existing wall changed since the baseline drawn with its baseline footprint as a thin gray ghost under the current one. Plus, in the review panel, each flagged element shows `<path>: <baseline> -> <after>` in feet-inches. (3)(b) Review panel only (baseline values on each flagged element), no plan view mode. Recommendation: (a).
  - (4)(i) No change in T-207: demolished walls stay in the solve, 7.7 and export; a user who builds in their footprint gets the overlap violation and must acknowledge it. (4)(ii) Demolished walls are left out of 7.7 overlap checks and of the GLB export (still solved, still in the DXF on WALLS-DEMOLISHED, still referencable by constraints), recorded as DEC-16. Recommendation: (ii); otherwise the most common renovation edit, replacing a wall, is blocked by a violation that is not real.
- Recommendation: (1)(a), (2)(i), (3)(a), (4)(ii), inside T-207. Done-when test as planned: on the shop, an existing wall is moved through the app; the proposal carries ExistingConditionEdit and the review panel shows its original position from the baseline; plus SetWallFunction on an existing wall shows `function: existing -> demolished`, and the Phases view draws the three states. If you prefer the contract change reviewed apart from the app, split (1)(a) and (4)(ii) into T-207a (core) before T-207.
- Answer: (1)(a), (2)(i), (3)(a), (4)(ii), as recommended, inside T-207 (owner, 2026-11-28).

## Q-85: The six 8.2 commands no task implements, and how the app offers them (plan change, status: answered)
- Context: T-105 left SplitWall, MergeWalls, RotateOccurrence, DeleteEntity, ApplyOperator and RemoveOperator as `NoArgs` variants that return NotYetImplemented "until its task" (Q-9), but no task in docs/PLAN.md implements them. This is the same gap Q-60 closed for CreateWall, AddConstraint and PlaceOccurrence. The app cannot delete a wall, opening or occurrence today; the only removals are RemoveConstraint (T-204d) and Demolish (T-207). T-303's Done when ("echo text for every v1 command matches golden strings") cannot be met while these commands have no arguments. 8.2 names the commands but gives none of them arguments, and the spec does not say what each does to what depends on its target. On 2026-11-28 the owner asked for the plan to gain tasks for them, with app support where it fits. The new tasks are in docs/PLAN.md (T-209 to T-211, T-506b) and wait on this answer.
- Shared by every option: each command goes through propose and the review panel (T-204); undo restores the exact prior state (8.4); a change to an existing element is flagged ExistingConditionEdit (6.7); labels of removed entities are never reissued (T-103); new ids are UUIDv5 of the idempotency key and ordinal (8.1); and the CLI schemas that carry the Action gain the arguments (reviewed by hand).
- Items and options:
  1. DeleteEntity: arguments and which kinds.
     - (a) `{entities: [uuid, ...]}`: a non-empty set, deduplicated and sorted on parse so order never matters. A multi-entity delete is then one command whose cascades are computed once. Allowed kinds: wall, node, opening, occurrence, slab, ceiling, space, roof, datum, underlay, storey, layer set, material, element type, variant slot, camera bookmark. Refused with a new error naming the command to use instead: a constraint (RemoveConstraint), a feature (RemoveOperator), a feature's derived child (its feature regenerates it; remove the feature), the project and the building.
     - (b) `{entity: uuid}`, one per command; the app sends one command per selected entity in one proposal.
     - Recommendation: (a). One set gives one diff and one echo. It also avoids a second command failing with UnknownEntity because the first one's cascade already removed its target.
  2. DeleteEntity: what happens to dependents.
     - (a) Owned dependents cascade; shared definitions refuse.
       - Deleting a wall also removes: its nodes that no other wall uses; the openings it hosts; the occurrences mounted on it; constraints that name the wall, its faces or center, its removed nodes, or its removed openings and occurrences; Equal constraints that name a removed constraint; and feature targets that name it. A feature left with no target is removed with its children.
       - The same rule applies to an opening or occurrence (its constraints go), a datum (its constraints go), a space (its finishes go with it; slabs and ceilings whose boundary is that space are removed) and a storey (everything on it).
       - Every cascaded entity is listed by label in the proposal as a consequence, before Confirm.
       - A layer set, material, element type or asset still used by anything that remains is refused with InUse, naming the users.
       - Deleting the last datum on an axis is refused (6 requires one per axis).
       - Nodes shared with walls that stay are kept, and their joins re-derive (6.1).
     - (b) Refuse whenever anything depends on the target (as RemoveConstraint does in Q-82), naming every dependent; the user removes them first.
     - (c) Cascade everything, including shared definitions.
     - Recommendation: (a). Under (b), deleting one dimensioned wall would take a dozen manual steps. (a) is still predictable because nothing is removed until the user has seen the full list and confirmed.
  3. DeleteEntity on an existing wall, given Demolish.
     - (a) Allowed, flagged ExistingConditionEdit as 6.7 requires, and the echo adds a hint: `Delete W-003 (existing; Demolish keeps it on the plan as removed work)`.
     - (b) Refused for existing walls; only Demolish is allowed.
     - (c) Allowed, with no hint.
     - Recommendation: (a). A wrongly traced survey wall should be deletable. The easy mistake is deleting real removed work instead of demolishing it, so the echo names the alternative.
  4. SplitWall.
     - (a) `{wall, from: node_a | node_b, offset}`: split at `offset` along the wall from that end. The offset is a user-stated length on the 1/16 in grid (5.3, T-190), strictly between the ends.
       - The original wall keeps its id and label and runs from the chosen end to a new node. A new wall, with a new label, runs from the new node to the far end, with the same layer set, extents, base offset, top, join priority, storey and function.
       - A Distance constraint from the chosen end node to the new node along the wall axis is added, with value `offset` and source UserStated. The new node is then driven by a dimension, not a placeholder.
       - Constraints naming the wall's faces or center (across the axis) stay on the original wall; both halves are coplanar, so they stay true. Constraints naming the far node are unchanged.
       - Openings and wall-mounted occurrences re-host to the half that contains them, keeping their world position. Their along-wall reference is re-pointed to a node of the new host, and the offset changes by the exact distance. An opening that would straddle the new node is refused with a violation naming it.
       - The new node is a straight (collinear) join of two walls. 6.1 defines only L joins (two walls) and T joins (three or more), so a straight join is drawn with square ends that meet flush.
     - (b) `{wall, at: Reference}`: split where a reference (a datum or another wall's face) crosses the wall.
     - Recommendation: (a). It keeps the split point a typed dimension, as P2 requires. (b) can be added later as an app convenience that computes the offset from the picked reference.
  5. MergeWalls.
     - (a) `{walls: [a, b]}`.
       - The two walls must share a node that no other wall uses, be collinear, and have the same layer set, extents, base offset, top, join priority, storey and function. Anything else is refused with a reason naming the field that differs.
       - The wall with the earlier label keeps its id and label and takes the other wall's far node. The other wall and the shared node are removed.
       - Constraints that named the removed wall's faces or center are re-pointed to the kept wall (coplanar, so values are unchanged). Constraints that named the shared node are removed and listed as consequences.
       - Openings and wall-mounted occurrences on the removed wall re-host to the kept wall, keeping their world position, as in (4)(a). Feature targets are re-pointed the same way.
     - (b) Same as (a), but refuse if any constraint names the shared node.
     - Recommendation: (a). Merging undoes a split. Under (b), the split's own dimension would block the merge, so undoing (4)(a) would need a manual RemoveConstraint first.
  6. RotateOccurrence.
     - (a) `{occurrence, turns: 1 | 2 | 3}`: counterclockwise quarter turns about the footprint center (QuarterTurns, Q-8), for Floor placement only.
       - WallMounted and CeilingMounted occurrences are refused: a wall-mounted item faces away from its wall, and a ceiling-mounted one has no rotation.
       - The center stays fixed, so x and y change by the exact difference between half the width and half the depth. The result is on the 1/16 in grid when both declared dimensions are on the 1/8 in grid; otherwise it is off-grid and shown with ~ (5.3).
       - Constraints that name the item's edges or center:
         - A constraint on the center is unchanged.
         - A constraint on an edge whose normal stays on the same axis (a half turn) has its value changed by the edge's exact displacement.
         - A constraint on an edge whose normal changes axis (one or three turns) makes the command refuse, naming each such constraint, so the user removes or replaces those dimensions first.
       - A Fixed occurrence is a Conflict (6.3). Clearance zones turn with the item, and 7.7 runs as usual.
     - (b) As (a), but quarter-turn edge constraints are re-pointed to the edge that now faces the old direction, with their values adjusted.
     - (c) Rotate about the placement point instead of the center.
     - Recommendation: (a). It never silently changes what a dimension measures. (b) can follow if refusals prove frequent.
  7. ApplyOperator and RemoveOperator. These belong with T-506, which builds the Feature framework and the four v1 operators but does not mention the commands. clearance_resolve (T-116, Q-46) produces MoveOccurrence commands and is not a stored Feature, so it does not need ApplyOperator.
     - (a) T-506 also implements both commands:
       - `ApplyOperator {operator, version, parameters, targets}` creates a Feature. Its children are derived and regenerated as 8.5 says, and its parameters are checked against the operator's schema, with units and Proposed defaults.
       - `RemoveOperator {feature}` removes the Feature and all its children. Constraints that name a child are removed and listed.
       - A new task, T-506b, adds the app UI.
       - T-303's Done when covers every command implemented by then, and T-506 adds the echo goldens for these two.
     - (b) Move T-506 into Phase 3, before T-303, so T-303's Done when holds as written.
     - Recommendation: (a). The operators need the Phase 5 material pipeline to be useful, and T-303's goldens for the other 18 commands are not affected.
  8. App UI. Selection today is one entity in the plan view (wall, opening, occurrence or slab), and Delete removes a selected dimension (T-204d).
     - (a) Single selection, one action per entity kind:
       - Delete on a selected wall, opening, occurrence or slab proposes DeleteEntity, and the review panel lists every cascaded entity. Dimension selection keeps working as T-204d built it.
       - A selected wall gets "Split". This is a mode: the pointer shows a snapped point on the wall and its distance from the nearer end; the user clicks, then types or accepts the offset with parser echo, as in T-203.
       - A selected wall also gets "Merge with W-xxx" for each wall it can merge with under (5).
       - A selected Floor occurrence gets "Rotate 90° left", "Rotate 90° right" and "Rotate 180°".
       - A selected wall, slab or space gets the operators whose targets fit it (T-506b).
       - No multi-selection in Phase 2; the set form of (1)(a) is used by the agent and the CLI.
     - (b) Also add shift-click multi-selection, so several entities can be deleted at once.
     - Recommendation: (a). Multi-selection is a usability-pass item for T-208 if G-5 shows a need.
  9. Order.
     - (a) T-209 to T-211 run after T-207 and before gate G-5, so the non-expert test includes deleting and splitting. G-5 moves to after T-211, and T-208 depends on them.
     - (b) Run them after T-208.
     - Recommendation: (a). A G-5 tester with no way to delete a mis-drawn wall will report that first.
- Recommendation: (1)(a), (2)(a), (3)(a), (4)(a), (5)(a), (6)(a), (7)(a), (8)(a), (9)(a). Each core command gets its own task, with its app work in a "b" task (as T-120b did for the creation commands), so every contract change is reviewed apart from its UI. RotateOccurrence is small enough to do core and app in one task.
- Answer: (1)(a), (2)(a), (3)(a), (4)(a), (5)(a), (6)(a), (7)(a), (8)(a), (9)(a), as recommended (owner, 2026-11-28).

## Q-86: Core features the app does not expose, and the one missing command (plan change, status: answered)
- Context: of the 24 commands core implements, the app uses 13 (CreateNode, CreateWall, CreateDatum, SetStorey on first use, SetWallLayers, MoveWall, MoveOpening, MoveOccurrence, AddConstraint for Distance only, RemoveConstraint, CreateUnderlay, SetUnderlayCalibration, SetWallFunction). T-208's Done when is "a non-expert completes the shop slice without help", and spec 14 defines that slice as walls, openings, a slab, a shed roof and equipment, but the app cannot create openings, equipment, spaces, slabs, ceilings or roofs. No task in docs/PLAN.md adds them; T-208 says only "fix the top issues found at G-5". On 2026-11-28 the owner asked for these gaps to be added to the plan. The new tasks are in docs/PLAN.md (T-212 to T-219, T-510b) and wait on this answer. The gaps:
  - Undo and redo. Core's log has both (8.4); the CLI has `undo` only; the app has neither.
  - Choices in the review panel. It lists ReferenceSemantics candidates and PolicyChoice alternatives (8.7) as text only. The app's drag always sends `edit: None, absorb: []`, so a move that 8.7 (c) makes ambiguous can never be committed from the app.
  - Acknowledging violations. 7.7 blocks commit "unless the user marks them Acknowledged", and Q-28 stores the marks as `Document.acknowledged`, a set of ViolationKey {kind, entities}. No command, CLI call or app control adds a mark, so a violation the user accepts (for example a machine deliberately against a wall) blocks commit everywhere. This is a core gap, not only a UI one.
  - Editing a dimension. SetConstraintValue is unused: a dimension's value changes only by dragging. The Dimension tool makes Distance constraints only; Align, Equal and Fixed (7.1) have no UI.
  - Creation: openings, doors and windows (CreateOpening); equipment (CreateElementType, PlaceOccurrence); spaces, slabs and ceilings (CreateSpace, CreateSlab, CreateCeiling); the shed roof (CreateRoof).
  - Settings: the project's default unit (SetProjectUnits) and storey heights (SetStorey) cannot be edited.
  - Materials and variants: CreateMaterial and SetVariantSelection are unused, and no command creates a VariantSlot.
- Shared by every option: every edit goes through propose and the review panel (T-204), typed lengths use the parser with echo (T-203), clicked positions snap to the visible grid or a reference (T-202c), and a clicked position that no dimension drives yet is a Proposed placeholder, as T-202b does for wall nodes.
- Items and options:
  1. Acknowledging violations (core).
     - (a) Add `AcknowledgeViolations {keys: [ViolationKey, ...], acknowledged: bool}` to the command set, recorded as DEC-17 like DEC-15. True adds the keys to `Document.acknowledged`; false removes them. A key that names no current violation is refused (a mark can only cover a violation the user has seen), checked after the other commands in the same proposal are applied, so the app can append it to the proposal that raises the violation. Pruning (Q-28) is unchanged. Echo: `Accept overlap of EQ-004 and W-002`. The CLI schemas gain it.
     - (b) The commit request carries the keys and commit writes them. No new command, but the document then changes outside the command log, against P2 and 8.1.
     - Recommendation: (a).
  2. Acting in the review panel (app).
     - (a) Each violation gets an "Accept" checkbox; ticking it re-proposes the same commands plus AcknowledgeViolations, so the echo and diff show the acceptance before Confirm. Each ReferenceSemantics candidate becomes a radio button and each PolicyChoice a checkbox; choosing one re-proposes the move with `edit` or `absorb` set, and the resulting dimensions are shown. A Conflict (7.5) shows both constraints, each with "Make reference", which re-proposes with that constraint's status set to Reference (SetConstraintValue cannot do this; see (4)).
     - Recommendation: (a).
  3. Undo and redo.
     - (a) A `redo` CLI subcommand beside `undo`, with schemas. The app gets Undo and Redo buttons and Ctrl+Z / Ctrl+Y (Ctrl+Shift+Z too), disabled with a reason when there is nothing to undo or redo, and inactive while a text box has focus. Undo and redo apply at once, without review: they restore an exact earlier state (8.4) and are themselves undoable. The status line names what was undone or redone by its echo text. A pending proposal is discarded first, with a message.
     - (b) As (a), but undo goes through the review panel showing the diff.
     - Recommendation: (a). Every common editor undoes at once, and nothing is lost because redo restores it exactly.
  4. Editing dimensions and the other constraint kinds.
     - (a) Double-clicking a dimension on the plan (T-204d) opens its value with parser echo and proposes SetConstraintValue. A selected dimension also gets "Make reference" / "Make driving", which needs a status change that no command makes today: SetConstraintValue gains an optional `status`, recorded in DEC-17 with (1). The Dimension tool gains a kind selector: Distance (as now), Align (two references, no value), Equal (pick two existing dimensions) and Fixed (one reference, typed value measured from the origin datum on the chosen axis).
     - (b) Value editing only; constraint kinds and status stay with the agent and CLI.
     - Recommendation: (a). A conflict (7.5) is otherwise impossible to settle in the app, since "the user decides which is driving".
  5. Openings, doors and windows.
     - (a) An Opening tool with a Door / Window / Opening selector. The user clicks on a wall: the snapped point gives the along-wall position. The reference defaults to the face of the nearest wall that meets this wall's nearer end, measured to the opening's nearer edge, both highlighted and changeable by clicking another reference (as in T-204c). The offset box is filled from the click and can be retyped. Width, height and sill are left blank to take catalog defaults with source Proposed (6.4), or typed. Selecting an opening shows its fields for editing. The Dimension tool's `pick` gains OpeningEdge.
     - (b) The user types every value; no clicked placement.
     - Recommendation: (a). It matches how walls and dimensions are already entered.
  6. Equipment.
     - (a) An Equipment panel lists the project's element types. "New type" takes a name and typed width, depth and height (authority UserStated, fidelity Proxy, source "entered in the app", license "none (Proxy box)"). Placing: choose a type, click a snapped point for its center (Floor placement, rotation 0, elevation 0 unless typed; Proposed position until dimensioned), with Fixed and "may overlap" checkboxes and the clearance zone shown. Ceiling-mounted placement is offered with a Light option (kind, lumens, kelvin; Proposed defaults), since `light` is a field of the occurrence. Wall-mounted placement waits for T-208 unless G-5 needs it. Dimensions to item edges and centers use the Dimension tool, whose `pick` (today datums, wall faces and wall centers only) gains ItemEdge and ItemCenter.
     - (b) As (a), with wall-mounted placement too.
     - Recommendation: (a). The shop's equipment and fixed obstructions (6.3) are all Floor placements with an elevation.
  7. Spaces, slabs and ceilings.
     - (a) A Room tool: click inside walls to name a space (CreateSpace, seed at the click), with "Floor slab" and "Ceiling" boxes checked by default that add CreateSlab and CreateCeiling with Boundary FromSpace and Proposed thickness and elevation, all in one proposal. A click where no closed boundary exists is refused with the reason. Selecting a space, slab or ceiling shows its fields for editing.
     - Recommendation: (a).
  8. Shed roof.
     - (a) With a space selected, "Shed roof" opens a form: footprint (that space, or that space plus its walls, Boundary FromSpaces as DEC-5), an optional ledger picked as an existing wall face (the lean-to case of 6.5, slope direction then derived), pitch as rise:run or low-edge height, and overhang, thickness and fascia left blank for Proposed defaults. Missing values appear in the interview panel (7.4).
     - Recommendation: (a).
  9. Settings.
     - (a) The default unit (inches or feet, 5.2) in the top bar's project controls (SetProjectUnits). A Storey panel for name, elevation, floor-to-floor and default ceiling height (SetStorey).
     - Recommendation: (a).
  10. Materials and variants. Materials need the Phase 5 pipeline (T-509, T-510) to be more than a name, and no command creates a VariantSlot, so neither can be offered now.
     - (a) Leave them out of Phase 2. Add T-510b, "Materials and variants in the app", after T-510: a material picker for wall layers, finishes and roof slots (CreateMaterial for Proxy materials), and the question of how variant slots are created raised in T-510b's own QUESTIONS entry.
     - (b) A name-only CreateMaterial in Phase 2.
     - Recommendation: (a).
  11. Order.
     - (a) T-212 to T-219 run after T-211 and before gate G-5, which moves to after T-219; T-208 depends on them. (b) Only T-212 to T-214 (undo, review choices, dimensions) before G-5, and the creation tools after T-208.
     - Recommendation: (a). G-5 and T-208 test the shop slice, which needs openings, equipment, a slab and the roof.
- Recommendation: (1)(a), (2)(a), (3)(a), (4)(a), (5)(a), (6)(a), (7)(a), (8)(a), (9)(a), (10)(a), (11)(a). The two contract changes (AcknowledgeViolations and SetConstraintValue's status) share one core task, T-213, ahead of their UI, as Q-85 did.
- Answer: (1)(a), (2)(a), (3)(a), (4)(a), (5)(a), (6)(a), (7)(a), (8)(a), (9)(a), (10)(a), (11)(a), as recommended (owner, 2026-11-28).

## Q-87: No command edits an opening's width, height or sill (T-215, status: answered)

- Context: T-215 says "a selected opening shows its fields for editing". The app shows a selected opening's host, reference, anchor, offset and sizes, and retypes the offset through MoveOpening. Width, height and sill can be typed only when an opening is created. No command in the 8.2 set changes them afterwards, and the app may not edit the document any other way.
- Options:
  1. Add a core command `SetOpeningSize {opening, width, height, sill}` (each optional, user-stated), as its own task with schemas, echo and tests, then an app form on the selected opening. Needs a DECISIONS.md entry for the contract change, as AcknowledgeViolations had.
  2. Leave sizes fixed after creation: to change one, delete the opening and place it again. The opening's id changes and any dimension on its edges is removed with it.
- Recommendation: 1. Sizes are the most common correction after a first entry, and option 2 loses dimensions.
- Until answered, the selected-opening panel shows the sizes and their sources as read-only text.
- Answer: 1, add SetOpeningSize, as recommended (owner, 2026-11-28). Task T-215b; contract change recorded as DEC-18.


## Q-88: Defaults of a light's lumens and kelvin (T-216, status: open)

- Context: T-216 offers a Light option on ceiling-mounted items with "Proposed defaults" (Q-86 (6)). Core has no catalog default for `light.lumens` or `light.kelvin` (6.4 lists geometric parameters only) and `PlaceOccurrence.light` requires both. The app therefore sends blank boxes as constants in `crates/app/src/equipment.rs`: 800 lumens and 3000 K, source Proposed. These two values are my choice, not the spec's.
- Options: (a) keep the app constants; (b) add the two defaults to core's catalog (versioned, listed by required_parameters) and let `PlaceOccurrence` take them null; (c) require typed values.
- Recommendation: (b), because 6.4 and 7.4 say every default is versioned and listed as Proposed, and the CLI and agent need the same values. Until answered, (a) stays and the values are listed as Proposed in every review.


## Q-89: Editing a space, slab or ceiling after creation (T-217, status: answered)

- Context: T-217 says "A selected space, slab or ceiling shows its fields for editing". Core has no command that changes a space's name, seed or finishes, or a slab's or ceiling's thickness or elevation (the 24 commands create them only; DeleteEntity removes them). The app cannot edit without one, and an app-side edit that bypassed the command log would break P2 and 8.1. Spaces and ceilings are also not selectable on the plan (only slabs are), so "selected" has nothing to attach to yet.
- Options: (1) add `SetSpace`, `SetSlab` and `SetCeiling` (or one `SetRoomFields`) to core as its own task, recorded in DECISIONS.md as DEC-18 was, then an app form; (2) leave them fixed after creation: to change one, delete it and make it again.
- Recommendation: (1), since thickness and elevation are the usual corrections after a first entry, as with Q-87.
- Until answered, the Room tool's panel lists every space, slab and ceiling with its fields and their sources as read-only text, and a room is made only with typed or blank (Proposed) values.
- Answer: 1, add the commands (owner, 2026-11-28). Task T-217b; the contract change is recorded as DEC-19 by that task, as DEC-18 was.


## Q-90: The shed roof's footprint cannot equal the shop fixture's roof (T-218, status: answered)

- Context: T-218's Done when says the roof entered in the app "equals the fixture's roof (tested by comparing with fixtures/shop)", and Q-86 (8)(a) offers two footprints: the space (`FromSpace`) or the space and its walls (`FromSpaces`, DEC-5). I replayed the shop fixture and read what core derives for its "Extension" space:
  - Fixture roof: `Explicit` footprint x 18'-0" to 23'-4", y 3'-0" to 33'-0"; ledger W-005 right face (x = 18'-0"); high 9'-0", low 8'-0"; overhang, thickness and fascia Proposed.
  - `FromSpace(Extension)`: x 18'-0" to 23'-0", y 3'-4" to 32'-8" (inner faces of the new walls).
  - `FromSpaces([Extension])`: x 17'-8" to 23'-4", y 3'-0" to 33'-0" (out to the far face of every bounding wall, including the existing wall W-005 that carries the ledger).
  - The fixture's footprint is the second one with its west edge cut back 4" to the ledger face. Neither offered choice produces it, so the test cannot show equality of the footprint, and a FromSpaces roof would reach 4" into W-005 (the ledger face, which is where the high edge and the roof's run start, is unaffected).
- Options:
  1. Core clips a ledger roof's footprint at the ledger face: when a roof names a ledger, the outline derived for its footprint stops at the ledger coordinate on the up-slope side (a small core task T-218a before T-218, recorded as DEC-20). FromSpaces then equals the fixture's footprint, and Explicit footprints already at the ledger are unchanged.
  2. The app sends an `Explicit` footprint it builds from `FromSpaces` with the ledger edge moved to the ledger face. The app would compute coordinates (P2 and CLAUDE.md forbid it) and the footprint would stop following the walls.
  3. Change the fixture to `FromSpaces([Extension])` so it matches what the app can send. The 3D shop and its goldens would then show the roof 4" inside W-005.
  4. Keep the two footprints as they are and have the test compare everything but the footprint (ledger, direction, heights, run, overhang, thickness, fascia), accepting the 4" difference.
- Also needed, not in T-218's text: core requires a high-edge height (or a low edge and a pitch) and, with no ledger, a slope direction (`CreateRoof`, 6.5). So the form also has a High edge height box, and a slope direction choice (+X, -X, +Y, -Y) shown only when no ledger is picked. With a ledger the direction is derived. Pitch and low-edge height stay optional; left blank they show in the interview panel (`/pitch` needs a value).
- Recommendation: 1, since 6.5 says the high edge ends at the ledger and the roof should follow the walls (P2); and the two extra form fields as above.
- Until answered, T-218 is not started: no code or commit was made.
- Answer: 1, plus the High edge height and slope direction fields, as recommended (owner, 2026-11-28). Task T-218a (core, DEC-20) runs before T-218.


## Q-91: A roof with no pitch and no low edge height blanks the whole 3D view (T-218, status: answered)

- Context: Q-90 left pitch and low-edge height optional on the Shed roof form, so a blank roof appears in the interview panel as `/pitch` "needs a value" (7.4). The plan shows it. But `solids` in crates/export (`roofs`) returns `RoofWithoutLowHeight` for such a roof, so `Model::build` fails for the whole document and the 3D view shows nothing, not only the roof. 7.4 says "The System MUST provide a provisional model using Proposed values so exploration is never blocked." Core has no catalog default pitch (6.4 lists none), so there is no Proposed value to draw it with. The form says so beside its boxes. Tested in `a_roof_missing_its_pitch_shows_in_the_interview_panel`.
- Options: (a) leave as is, the form's note says it; (b) add a catalog default pitch (versioned, Proposed, for example 3:12) so the model is always provisional and the interview row becomes a ProposedDefault; (c) export skips a roof it cannot size and lists it in the proposed/missing items, so every other element still shows; (d) the form requires a pitch or a low edge height.
- Recommendation: (b), as Q-88 recommends for lights: 7.4 asks for a provisional model and 6.4 says every default is versioned and listed as Proposed. (c) is the smaller change if the owner does not want a guessed pitch. Until answered, (a).
- Answer: (b) (owner, 2026-11-28). Catalog default pitch 3:12, Proposed; task T-228.


## Q-92: Walls entered in the app cannot take a roof as their top (T-218, status: answered)

- Context: the shop fixture's three extension walls have `top: Roof {roof}`, so their tops follow the roof's underside (DEC-6). That is settable only in CreateWall's `top`, and a wall's top cannot name a roof created in a later proposal. A roof entered in the app after its walls (T-218 form) therefore leaves those walls at the storey height or an explicit height; the roof equals the fixture's (tested), the walls do not. No command changes a wall's top afterwards. T-218's Done when does not cover the walls.
- Options: (1) add `SetWallTop {wall, top}` to core, with its own task, schemas and DEC entry, and a "Top follows roof" control on the selected wall; (2) the Shed roof form's proposal also re-tops the walls bounding the space, through the same new command; (3) leave it: walls under a roof get an explicit height typed by the user.
- Recommendation: (1), with (2) as a checkbox on the form, because without it the first-use-case extension cannot be modelled in the app as the fixture is. Until answered, (3).
- Answer: (1) with (2), through the Q-94 triage (2026-11-28). SetWallTop is drafted as DEC-22 in T-229, for owner approval.


## Q-93: Which ceilings "take the default" ceiling height (T-219, status: answered)

- Context: T-219's Done when says changing the storey's default ceiling height "moves every ceiling that takes the default and no other". Core has no such link. `CreateCeiling` with a blank elevation copies the storey's default into `Ceiling.elevation` once, as `Sourced {value, source: Proposed}` (`fill_ceiling`, create.rs). After that the ceiling holds its own number, so `SetStorey` changes the storey and no ceiling moves. `SetCeiling` (Q-89) stores a given elevation as UserStated, so the app cannot move a Proposed ceiling without turning it into a stated one. The default ceiling height is read live only by ceiling-mounted equipment (`items.rs`), not by ceilings. Nothing in the spec (5.2, 6, 6.4) says whether a ceiling follows the storey.
- Options:
  1. Core: a ceiling created without an elevation follows the storey. `Ceiling.elevation` becomes optional (None means "storey default"), geometry, export and echo read the storey's value when it is None, and a typed elevation (CreateCeiling or SetCeiling) is UserStated and fixed. The ceiling the app makes with a blank box then follows `SetStorey`, and one with a typed elevation does not. Needs a DEC entry, a task before T-219 (like T-218a), schema and golden regeneration (document format change).
  2. Core: `SetStorey` also rewrites the elevation of every ceiling whose source is Proposed and whose value equals the old default, keeping the source Proposed. No format change, but a ceiling that was Proposed and happens to equal the old default moves, and one that was moved by hand does not. Needs a DEC entry.
  3. App only: the Storey panel, after a changed default ceiling height, appends a core command for each such ceiling. No command can set a Proposed elevation today (SetCeiling makes it UserStated), so this is not possible without core changes.
  4. Drop the second Done-when line: the default only applies to ceilings made afterwards, and the Storey panel says so.
- Recommendation: 1. "Takes the default" is then a fact of the document and not a coincidence of values, and 6.4 says defaults are Proposed and listed as such. 2 is the smaller change.
- The rest of T-219 (the default unit control, the Storey panel through SetStorey, and the unit test) has no open question.
- Answer: 1 (owner, 2026-11-28). Recorded as DEC-21. New core task T-219a runs before T-219; T-219 then depends on it.

## Q-94: Owner's app notes before gate G-5: triage (T-208, plan change, status: answered)

- Context: on 2026-11-28 the owner tried the app at T-219 and listed 18 issues, then asked for each to be analysed against the spec and plan, for tasks to be created for those worth fixing, and for every decision to be reported. The tasks are T-220 to T-233 in docs/PLAN.md, run after T-219 and before T-208; G-5 is best run after them. Spec 3.1 leaves app layout to the plan, so items 1 to 4, 7, 8 and 11 to 16 are plan changes only. Items 9, 10 and 5 follow 6.1 and 6.2. Item 17 needs two core commands, drafted as DEC-22 and DEC-23 for owner approval.
- Items, each with the decision and its task:
  1. Open fullscreen. Decision: open maximized (title bar and taskbar kept; true fullscreen hides the window controls). T-222.
  2. Status bar overflows. Decision: the bottom bar becomes two rows, buttons then the status line. T-222.
  3. Scene properties table in the way. Decision: it moves to the bottom of the side panel as "Project contents", collapsed. T-222.
  4. Selection hidden by the orange highlight. Cause: in plan_view.rs a conflict and underconstrained outrank selection. Decision: selection wins the stroke; the state stays as a thin halo and is named in the selection panel. T-223.
  5. A wall cannot be moved along its own axis by a dimension. Cause: `pick` offers a wall's faces and center (across its length) but not its ends, though 6.2 lists Node as a reference and core supports it. Decision: pick a wall end as its Node on the along axis. T-225.
  6. No way to create a floor. Withdrawn by the owner; no change. (The Room tool's "Floor slab" box, T-217, makes one.)
  7. "Required parameters" panel confusing. Decision: thickness is set where the user already is, in the wall tool before drawing and on a selected wall; the panel keeps its name (owner) and shows only values that still need the user, each in a sentence with Select; the layer editor is collapsed. T-227.
  8. Selection panel lacks dimensions. Decision: list the selected element's own sizes and every constraint naming it, retypable. T-226.
  9. Wall overlaps; split where needed. Decision: a drawn point on another wall splits it (SplitWall, T-210) for a T join, a crossing makes an X, and a collinear overlap is refused. Owner marked it low priority; it is scheduled late but kept, because the G-5 card's interior wall meets two walls mid-length. T-231.
  10. Corners join only within one drawn run. Not intended: draw.rs creates a new node at every click, and 6.1 joins walls only at a shared node, so separately drawn walls never join. Decision: a click on an existing node reuses it. Nodes are picked by the wall tool and the Dimension tool but are not a selection of their own: their x and y are solved (6), so there is nothing to edit on one. T-224.
  11. 3D drag stops at the window edge. Decision: grab and hide the cursor while dragging, turn by raw motion. T-232.
  12. "Fit" and "Fit 3D" do the same. Confirmed: "Fit" already fits both views. Decision: remove "Fit 3D". T-222.
  13. 2D tools shown in 3D; 3D controls in their own toolbar. Decision: the bottom bar shows the current view's tools only, the 3D controls among them. T-222.
  14. Frame selected. Decision: a button and the F key, in both views. T-223.
  15. Ceilings cannot be selected in 3D. Cause: the 3D pick maps element kinds to selection and has no "ceiling" or "roof" arm (main.rs, view_3d). Decision: map them. T-223.
  16. Shed roof not selectable on the plan, and nothing in the panel when selected in 3D. Cause: no Roof entity in the app. Decision: add it, with its fields shown. T-223; editing in T-230.
  17. Walls do not rise to meet the shed roof. Cause: Q-92. The gap was closed for the fixtures and the glTF export by DEC-6 (`WallTop::Roof`, T-122b): their scripts create the roof, with an explicit footprint, and its walls in one apply, so each wall names the roof at creation. In the app the walls come first, because the roof's footprint is derived from their space, and no command sets a wall's top afterwards. Decision: Q-92 (1) with (2): SetWallTop (DEC-22), reusing DEC-6 unchanged, and a "Walls follow the roof" box on the Shed roof form, T-229. A roof also cannot be edited after creation; slabs and ceilings have their own edit commands (SetSlab, SetCeiling, DEC-19), so the roof gets SetRoof on the same pattern (DEC-23), T-230.
  18. Remember the last project or pick a folder. Owner marked it low priority. Decision: "Browse…" and a five-entry Recent menu, stored outside any project. T-233, last.
  19. Owner, 2026-11-28: fix the tests that fail or stall intermittently, before the other tasks. T-220.
  20. Owner, 2026-11-28: split crates/app/src/main.rs, before the other tasks and after T-220. T-221.
- Answer: as above (triage at the owner's request, 2026-11-28; task numbers from T-220 at the owner's request). DEC-22 and DEC-23 still need owner approval in their tasks. Q-91 answered (b), T-228. Q-88 (light defaults) stays open.

## Q-95: Two app-test failures that did not recur: a stall in `derive` and an access violation (T-220, status: answered)

- Context: T-220 asks that each cause be named, and that one that cannot be found be written here with the evidence, not hidden by a retry or a longer timeout. The flaky layout test has a cause and a fix (see PROGRESS.md). These two do not recur.
- Evidence gathered:
  1. Stall (T-219): one full `cargo test -p archviz-app` run sat for over 10 minutes with the CPU busy in the equipment test's `derive`; that test passes alone in 12 s. No stacks were taken at the time (cdb was not yet attached). At T-220, 20 further full runs of the same test binary (10 with exit codes not captured, 10 with them) all finished in 78 to 99 s; a watchdog was set to attach cdb (`~*kn 30`) to any run over 240 s and never fired. So there is no stack, only the observation that `derive` was busy.
  2. Access violation (T-211): the test binary exited with STATUS_ACCESS_VIOLATION after all 112 tests had passed. In the 10 captured runs at T-220 every exit code was 0 (181 tests), and 4 runs after T-211 were clean.
- Options:
  (a) Leave both open, record here, and attach cdb at once if either recurs (the memory note on cdb has the command). No code change.
  (b) Run the app test binary single-threaded (`--test-threads=1`) in `cargo xtask check`, trading time for less contention. This hides a stall's cause, so it needs your approval.
  (c) Add a watchdog to the test harness that dumps all thread stacks after a limit. This is a new feature the plan does not ask for.
- Recommendation: (a). Neither failure has been seen twice, and a change without a cause would be the hiding the task forbids.
- Answer: (a), by the owner, 2026-11-28. Leave both open, change nothing, and attach cdb (`~*kn 30`) at once if either recurs.

## Q-96: A 6" Thickness box cannot both keep the finishes Proposed and leave no wall-thickness row (T-227, status: answered)

- Context: T-227's Done when says drawing the G-5 shed with 6" in the Thickness box "commits four walls whose total thickness is 6" UserStated and leaves no wall-thickness row in the panel", and that "every row shown corresponds to one `required_parameters()` item". Q-78 (x), the T-203 rule the Build cites, sets only the core layer to the total less the other layers, UserStated, and keeps the finishes Proposed (`with_total`, asserted by `a_total_sets_the_core_and_keeps_the_finishes`, and by the T-203 room test: gypsum 1/2" Proposed, stud 5" UserStated). `required_parameters()` (core, params.rs) lists every Proposed value, so after the rule is applied each wall's two gypsum layers are still items, `/layers/0/thickness` and `/layers/2/thickness`. Those are wall-thickness rows. Both statements cannot hold at once.
- Options:
  (a) Keep Q-78 (x). The finishes stay Proposed and stay in the panel after a typed total, each as a row ("W-001 finish 1/2 in proposed, type a value to confirm it"). Done when is read as "no row for the total". The "no wall-thickness row" test then checks only the core layer and the left extent.
  (b) A typed total confirms the whole wall: the core is UserStated at total less the finishes, and the finishes are marked UserStated at their current values, because the user has seen the total built from them. No row is left. This changes the T-203 rule and its two tests (the Interview panel's group total too, for the same reason).
  (c) Keep (x) in the interview panel as it is, and make (b) apply only to the Thickness box (drawing, and a selected wall), so the two entry points differ.
- Recommendation: (a). It changes nothing already approved, and the finishes really are catalog guesses the user has not stated; hiding them would make the model look final when `is_provisional` still says it is not. The panel stays honest, and the cost is two short rows per wall group, not per wall, if rows for walls with equal layers are one sentence naming all their labels (that grouping also needs your OK, since "each `required_parameters()` item once" could mean one row per item).
- Answer: (a), by the owner, 2026-11-29. Keep Q-78 (x): the finishes stay Proposed and stay in the panel. Rows are one per `required_parameters()` item (not grouped); no row remains for the core layer after a typed total.

## Q-97: Owner's app notes after T-233: triage (T-208, plan change, status: answered)

- Context: on 2026-11-30 the owner tried the app at T-233 and listed 10 issues, then asked for each to be analysed against the spec and plan, for tasks to be created for those worth fixing, and for every decision to be reported. All 10 are kept. The tasks are T-234 to T-238 and T-245 to T-247 in docs/PLAN.md (renumbered on 2026-12-01, when T-239 to T-244, a faster `cargo xtask check`, were inserted after T-238), run after T-233 and before T-208; G-5 is best run after them. Items 1 to 9 are app layout and behaviour, which spec 3.1 leaves to the plan. Item 10 needs a core change, drafted as DEC-24 for owner approval in T-246.
- Items, each with the cause, the decision and its task:
  1. Esc does not cancel tools. Cause: Esc is handled per tool (plan_view.rs, view_ui.rs) and only cancels the work in progress; nothing leaves the tool, and the Room tool keeps its mode. Decision: Esc steps back one level everywhere: work in progress, then the tool (to Select or Orbit), then the selection; it never discards a pending proposal. T-234.
  2. Status text wraps to a second line and moves the UI. Cause: the status line is a plain `ui.label` (bar_ui.rs), which wraps. Decision: one fixed-height row, coordinates in a fixed slot at the right, instruction and message cut with "…" and shown whole on hover, and instructions shortened to fit at 1280 px. T-235.
  3. Dimensions look like walls. Decision: all dimension and extension lines dashed. Reference dimensions are already dashed gray with the value in parentheses; they keep the gray and parentheses, Align becomes dotted. Demolished walls are dashed too but red and filled, so they still differ. T-238.
  4. Pending operations are not shown. Cause: the plan draws only the committed document; a proposal is only text in the review panel. Decision: while a proposal is pending, the plan draws core's `apply` of it on a copy (no app geometry, P2): added and changed elements in a proposed color, removed ones as dashed ghosts, moved ones faded at their old place. The 3D view is left as is for now: a 3D preview would rebuild meshes for every pending proposal, and the plan is where proposals are made. T-245.
  5. Pending changes should be at the top of the panel. Cause: the review is drawn after the selection and every tool form (info_ui.rs). Decision: the review is first whenever a proposal is pending. T-236.
  6. Existing and Thickness sit in the bottom bar between Room tool and Phases. Decision: they move to a "Draw walls" section of the side panel shown while the tool is active, as the other tools' forms are. T-236.
  7. Hotkeys, shown on hover. Decision: one table drives both keys and hover texts (plan W, D, O, E, R, S, P; both views 3, Home, F; 3D O, W, M, X), letter keys inactive in text boxes and with modifiers. No key for Confirm: a commit stays a deliberate click. T-237.
  8. No way to delete a room; Propose greyed out when re-adding a slab or ceiling. Causes: `Scene::pick` (scene.rs) never returns a space or a ceiling; they are reached only by cycling from a slab or roof, so a room without a slab cannot be selected, though core's DeleteEntity already removes a space with its `FromSpace` slab and ceiling. The Room tool always makes a new space and disables Propose with no reason while the name is blank. Decision: pick returns slab, ceiling, space, roof in turn; the Room tool inside an existing space offers only its missing slab or ceiling; a disabled Propose always says why. T-247.
  9. Side panel too narrow. Cause: `default_size(300.0)` (main.rs). Decision: one quarter of the window width, at least 300 px, still resizable. T-236.
  10. The slab does not go under the walls. History: Q-67 found this before G-4 and DEC-5 answered it with the `FromSpaces` boundary, out to the bounding walls' far faces, one slab per contiguous floor; the fixtures use it. T-217 then had the Room tool make `FromSpace` slabs, and its Done when even tests the inner-face outline, so the app reintroduced the defect. Decision: the Room tool makes `FromSpaces` slabs. Two rooms each with its own `FromSpaces` slab would overlap under their shared wall and at its doors, so a new room joins an adjacent slab of the same thickness and elevation instead; that needs `SetSlab` to take `spaces` and DeleteEntity to drop a space from a multi-space slab rather than refuse (Q-85 (2)). Drafted as DEC-24 for owner approval. Ceilings keep `FromSpace` (DEC-5). T-246, before T-247 because T-247's delete behaviour depends on it.
- Answer: as above (triage at the owner's request, 2026-11-30). DEC-24 still needs owner approval in T-246.

## Q-98: The optimized dev profile more than doubles the rebuild after touching core (T-239, status: answered)

T-239 says to stop and write this if `cargo test --workspace --locked --no-run`, after touching crates/core/src/lib.rs, takes more than twice its 56 s. With `[profile.dev]` at opt-level 1, `debug-assertions = true`, `overflow-checks = true` and `[profile.dev.package."*"]` at opt-level 2, it took 130 s (2.3x), measured once on 2026-12-01 after the first cold build under the new profile (10.5 min, dependencies rebuilt). The new xtask test (dev profile keeps overflow checks and debug assertions) passes. archviz-app's test time and `cargo xtask check` were not run, because the task says to stop here.
- Options:
  (a) Keep the dev profile as built. Every edit to core costs about 75 s more to rebuild, and clippy shares the profile; app tests fall from 779 s to about 131 s (measured earlier in the plan).
  (b) Set the levels on `[profile.test]` only (same keys, opt-level 1 and `"*"` at 2). `cargo clippy` and `cargo build` keep the fast debug profile; `cargo test` pays the cost. The xtask test then reads `[profile.test]` as well as `[profile.dev]`.
  (c) Keep (a) but lower workspace crates to opt-level 0 and leave only dependencies at 2. The plan measured that this gains little.
- Recommendation: (b). The 779 s to 131 s gain is in the tests; clippy and day-to-day builds need none of it. First re-measure (a) once more on a quiet machine, since one run may be noisy; if it is under 112 s, take (a).
- Answer: (b), by the owner, 2026-12-01. Set the levels on `[profile.test]` only.

## Q-99: Four points the query tools leave open (T-301, status: answered)

- Context: T-301 depends only on T-117, which is done; T-208 is not a dependency. Spec 9.1 and 9.8 name the six tools but leave the following undefined, and each changes what a tool returns and what T-302 to T-308 build on.

- 1. What a "region" is. 9.8 wants a "region index" from get_scene_summary and "region" queries from find_entities. No entity or section defines one.
  (a) A region is a Space: the index lists each space (id, name, storey, counts by type), plus one "outside any space" entry per storey. A wall bounding two spaces counts in both; an opening goes with its host wall; an occurrence goes with the space holding its center. A region query is `{space}` or `{storey, outside: true}`.
  (b) A region is a cell of a fixed grid (for example 20' x 20') on each storey; a query names a cell or a rectangle.
  (c) A region is a storey. With v1's one storey the index would have one entry.
  - Recommendation: (a). Users and the agent speak in rooms, and it needs no coordinates (9.8).

- 2. Which strings are "from outside the project". 9.6 lists asset and material names and descriptions, source page titles and imported notes, but the document records no origin for any string, so a typed name and a downloaded one look the same.
  (a) Mark every free-text string stored in the document (project, building, storey, datum, layer set, space, material, element type, underlay and camera bookmark names; element type source and license; asset URL, license and converter log; string property values; roof material slot names). A marked string is `{"untrusted": "..."}` in every tool result. Labels, enum words, ids and lengths are never marked.
  (b) Mark only the strings of materials, element types and assets; room, storey and project names stay plain.
  (c) Record origin per string in the document and mark only outside ones. This changes the schema, so DEC-8 requires a migration first.
  - Recommendation: (a). It cannot miss an injected string, and it needs no schema change.

- 3. What measure and list_violations cover. 9.1 says only "Distances, constraint and clearance status".
  (a) measure takes two References (6.2) and an axis and returns the signed distance between them, as a Distance constraint would; or two walls or occurrences and returns the gap between their footprints on X and on Y, as MinClearance measures it. No diagonal distance. list_violations returns the validity violations (7.7, including clearance zones and MinClearance, with their acknowledged flag) and the solver's conflicts. Underconstrained classes are not listed; they are missing inputs.
  (b) As (a), plus a straight-line distance between two items (a rounded integer square root).
  (c) As (a), and list_violations also lists the underconstrained classes.
  - Recommendation: (a). A diagonal can be added when an evaluation case needs it.

- 4. Whether the CLI changes in T-301. DEC-9 says the bounds are built with the tool surface "which the CLI then shares", but T-301 does not mention the CLI, and `query` currently returns the whole document.
  (a) T-301 builds the six tools as pure functions in crates/core (for mcp, agent and the CLI to call) and leaves the CLI as it is; a later task moves the CLI to them.
  (b) T-301 also adds one CLI subcommand per tool, with schemas, and leaves `query`, `validate` and `required-parameters` unbounded.
  (c) T-301 replaces `query`, `validate` and `required-parameters` with the bounded tools.
  - Recommendation: (a). It keeps T-301 to its Done when and breaks no fixture or script.

- Note, no answer needed to start: 9.1 lists get_view_context as a T0 tool, but no task from T-301 to T-304 names it, although T-304 exposes "every tool". Suggest adding it to T-302, which depends on T-206.
- Answer: (a) for all four, by the owner, 2026-12-04.

## Q-100: Five points view context and resolution leave open (T-302, status: answered)

- Context: T-302's dependencies (T-206, T-301) are done. Spec 9.1 to 9.3 fix the frame, the 0.7 ratio and the compass rule, but not the points below. Each changes a tool's input or output, which T-304 publishes as JSON Schema and T-305 writes evaluation cases against. No code is written yet.

- 1. The frame. 9.3 uses the 3D camera "when a 3D view is active, otherwise the 2D screen axes", and 9.1 says get_view_context returns a "viewport frame". The T-206 `ViewContext` is {camera, selection, hovered}: it cannot say which view is active, and the app shows it only for the 3D view.
  (a) Add a required `view: "plan" | "three_d"` to `ViewContext`; `camera` stays required and is ignored when the view is "plan". The 2D screen axes are right = +X, forward (screen up) = +Y. The app sets the field and its selection in both views.
  (b) Replace `camera` with a tagged `frame: {plan} | {three_d: CameraPose}`, so a plan context carries no meaningless camera.
  (c) Leave `ViewContext` alone and have resolve_direction take the active view as a separate argument. The agent would then have to know it from somewhere else.
  - Recommendation: (b). It cannot be misread, and nothing is stored in this shape yet, so there is nothing to migrate.

- 2. What resolve_reference accepts. "Candidates with confidence for a phrase" does not say who parses the phrase, or whether a reference is an entity or a 6.2 reference (a face or center).
  (a) The input is structured; the language model does the language: {label?, kind?, name?, pointed? ("this"/"that"), selected? ("the selected ..."), region? (Q-99 1), nearest_to?: entity id, context}. Core matches it deterministically. `name` matches stored space, element type, material and datum names, ignoring case; no synonyms. It resolves entities only (Referent); faces and centers stay with propose (ReferenceSemantics, 8.7).
  (b) The input is the raw phrase, and core parses a fixed English vocabulary (labels, kind words, "this", "that", names).
  (c) As (a), and it also resolves 6.2 references ("the north face of W-001").
  - Recommendation: (a). It is predictable and testable, and a word list in core would be a second, weaker language model. (c) can be added when an evaluation case needs it.

- 3. What "confidence" is, and when a result is ambiguous. No scale or rule is stated, and core has no floats.
  (a) No scores: each candidate carries the `basis` it matched on (label, pointed, selected, name, kind) and `confidence: "certain" | "possible"`. Exactly one match is certain. Two or more are all possible and the result carries a Referent ambiguity with no default; ties are never broken by distance. With `nearest_to`, candidates are ordered nearest first and stay possible unless one is strictly nearest. A label match beats everything else; "this"/"that" takes the hovered entity, then the selection, among those matching `kind`.
  (b) An integer percentage per candidate from a weighted score, with a threshold for ambiguity. The weights would be invented here and tuned against T-305.
  - Recommendation: (a). P4: the System never silently picks.

- 4. What resolve_direction takes and returns. 9.3 names the cases but not the shapes, and does not say what happens when "toward X" is diagonal.
  (a) Input: {term, context, subject?: entity id, target?: entity id, wall?: entity id}, with term one of left, right, forward, back, north, south, east, west, along_wall, toward. Output: {resolved?: {axis, sign}, ambiguity?, frame: "camera" | "plan" | "compass" | "target"}. Relative terms use the frame of point 1; in 3D, forward is the snapped right vector turned 90 degrees counterclockwise. A compass term is passed only when the user used it, and ignores the view. toward: from the subject's footprint to the target's, using the gaps on X and Y; one nonzero gap gives that direction, two give it only if minor/major is at most 0.7 (the 9.3 ratio), else Direction ambiguity; touching or overlapping on both is ambiguous with all four. along_wall: the two senses of the wall's axis; with a target, the sense toward it.
  (b) As (a), but any diagonal "toward" is ambiguous, however slight.
  - Recommendation: (a). One threshold everywhere.

- 5. "Each ambiguity kind" in the Done when. 9.2 has five kinds. These two tools can only produce Referent and Direction: Magnitude comes from approximate quantities, and ReferenceSemantics and PolicyChoice already come from propose (T-112), whose `Ambiguity` candidates are move-specific {choice, edits, moved}.
  (a) "Each kind" means every ambiguity these tools produce: Referent (several matches), Direction by diagonal view, by diagonal "toward", by touching target, and by along-the-wall without a target. The tools return their own {kind, candidates, default} shape, using the existing `AmbiguityKind`; `Proposal`'s `Ambiguity` is unchanged. "Mirrored views" means a camera facing back toward -Y or -X, where screen right is a negative world axis.
  (b) All five kinds of 9.2 need a producer in this task, including a Magnitude input for approximate quantities.
  - Recommendation: (a). (b) overlaps T-303.

- Answer: the recommendation for all five (1b, 2a, 3a, 4a, 5a), by the owner, 2026-12-04.

## Q-101: Gate G-5 report: triage (T-208, plan change, status: answered)

- Context: on 2026-12-04 the owner reported gate G-5: finished without help in 27:37, with 12 points of confusion (the card's step numbers are inaccurate; tester field, differences and closing questions blank). The owner asked for tasks for the relevant issues, aimed at actual bugs, not one fix per note, with the walkthrough left to T-208. Causes below were read from the code, not reproduced in the running app.
- Decisions:
  1. Sill shown on a door (17:40). Cause: opening_ui.rs shows Sill for every kind. T-248.
  2. Shed roof not editable or deletable (27:37). Delete cause: walls that follow the roof (checked by default, DEC-22) make DeleteEntity refuse with InUse, shown as raw ids. Editing exists (T-230: size, pitch, overhang, thickness, fascia; footprint, slope direction and ledger by delete and redraw, DEC-23), but the roof is fourth in the click cycle. T-249, app only.
  3. Confirming (06:08, 08:49, 16:46) and units that would not set in a tool (02:29). Cause of the first three: the review is easy to miss. Likely cause of the fourth: a unit click is itself a proposal, so nothing visibly changes, and it silently replaces any pending proposal. T-250 (frame, buttons by the echo, refuse a second proposal); the idea of confirming is also walkthrough material.
  4. Room labels and equipment names (24:50, 27:37). Cause: the plan draws wall and equipment labels only. Read as: show names on the plan. T-251.
  5. No task, walkthrough (T-208): selecting while in a tool (12:54), dimensioning to the origin (14:49), the first storey confirmation (06:08), required parameters feeling like too much (07:25; T-227 already cut the list).
  6. Placing a door or window (18:53). The owner chose two clicks, one per side, rather than drag, and a preview of the opening while the panel is edited (today nothing is drawn). T-252. Choices made here: one click then Propose still gives the catalog width; the width from two clicks is UserStated, as the clicked offset already is.
  7. Owner, 2026-12-04, after the triage: with "Commit unambiguous proposals without review" on, some changes still ask. Added to T-250 as a review; no change may be needed. The rule in the code (review.rs `unambiguous`, matching spec 9.4) asks when there is any ambiguity (an optional PolicyChoice alternative counts), any Proposed value that is added or changed (so most new elements with blank fields), any consequence (another element moved, removed or re-hosted), or anything blocking (conflict, unaccepted violation). Editing an existing element does not by itself ask.
- Answer: as above (triage at the owner's request, 2026-12-04). The refusal of a second proposal in T-250 and the name-only equipment label in T-251 are choices made here; change them before those tasks run if wanted.

## Q-102: A door's sill after its box is removed (T-248, status: answered)

- Context: T-248 removes the sill box for doors and requires a door's sill to be the catalog value, Proposed, with core unchanged. Two things follow that the task does not cover.
  1. The Required parameters panel (T-203, spec 7.4) then lists every app-made door as "openings sill: 0'-0\" proposed, type a value to confirm it", and Select opens fields with no sill box. The value cannot be confirmed in the app, so a model with such a door stays provisional and exports keep listing the door sill as Proposed.
  2. The T-215 shop test fails: fixtures/shop states each door sill (0) as UserStated, which the app can no longer send. Values still match; only the source differs.
- Options:
  1. Build T-248 as written, and the app also leaves door sills out of the Required parameters panel. The T-215 test compares a door's sill by value (0, Proposed) and everything else exactly. Core, CLI and exports are unchanged and still list the door sill as Proposed.
  2. Build T-248 as written and leave the panel row, with the same test change. The row cannot be acted on until a later task.
  3. Change core so that an omitted door sill is not Proposed (source Derived). This needs a plan change (T-248 says core is unchanged and asks for Proposed) and a docs/DECISIONS.md entry, since 6.4 applies every default as Proposed.
- Recommendation: 1. It removes the dead-end row without changing the contract or claiming that the user stated a value.
- Answer: 1 (owner, 2026-12-04).

## Q-103: How strict "unambiguous" is for auto-commit (T-250, status: answered)

- Context: Q-101 (7): with "Commit unambiguous proposals without review" on, some changes still ask. T-250 ran the common edits (table in docs/PROGRESS.md) and found no behaviour that departs from spec 9.4, so nothing about the rule changed. Everything that asks does so because it adds Proposed values (draw walls, a door with blank sizes, place equipment, make a room), moves another element (move a wall) or removes one (delete a wall, delete a room), or leaves a violation. Drawing and placing ask most often, because catalog defaults are Proposed (6.4); typing every size avoids it for openings but not for walls, which keep Proposed finishes and heights. The other way round, retyping a dimension commits without review although walls move: core lists consequences only for the move commands (8.7), and this is a direct edit of the dimension.
- Options:
  1. Keep the rule. The "Asks because" line now says why a review asks.
  2. Let Proposed values on newly created elements not count; a Proposed value changed on an existing element still does. Walls, openings, equipment and rooms would then commit at once, and their values stay listed as Proposed in Required parameters. Looser than 9.4, so it needs a docs/DECISIONS.md entry.
  3. A second checkbox, off by default, for (2). Same DECISIONS entry, plus one more setting.
- Recommendation: 1 until the walkthrough (T-208) has been tried with the new line; take 2 if drawing still asks too often. It is not a change the app should make on its own, since 9.4 names Proposed values explicitly.
- Answer: 1, keep the rule (owner, 2026-12-04).

## Q-104: A plan preview cannot show every opening field (T-252, status: open)

- Context: T-252's Done when says "changing each field changes the drawn preview (tested)", its Build says the draft "follows every change to kind, reference, anchor, offset and sizes", and the drawn geometry comes from core's apply. The preview is on the plan (the 3D view is unchanged, Q-97 (4)), which draws an opening only as the rectangle of its void through the wall. Found by reading the code, before any T-252 code was written:
  - Height and sill do not appear in plan, so changing them cannot change the drawing.
  - Door and cased Opening have the same catalog size (3'-0" x 6'-8", sill 0), so switching between them draws the same rectangle.
  - Re-picking the reference keeps the opening where it was clicked and recomputes the offset (T-215), so the rectangle does not move.
  - After two clicks the anchor only changes which edge the offset is measured to, so the rectangle does not move either.
- Options:
  1. The preview also draws a short caption beside the opening, for example `Window 3'-0" x 4'-0", sill 3'-0"` and `6'-0" from W-001 left face to start edge`. The rectangle still comes from core's apply; the caption repeats the draft's fields, blank sizes showing the catalog value. Every field change is then visible and testable. A door's caption has no sill (T-248).
  2. No caption. The Done when is read as "each field that changes the plan geometry changes the preview"; the tests also pin that height, sill, reference and Door/Opening leave it unchanged.
- Recommendation: 1. It meets the Done when as written, and gives height and sill, the two values a plan cannot show, a place on screen before Propose.
- Choices that go with either option, taken unless you say otherwise:
  - While the second side is awaited, a click on another wall (its faces included) starts again there; re-picking a reference by clicking a crossing wall therefore needs the second side first. A datum clear of every wall still re-picks, and the second click keeps it.
  - A second click at the same snapped point as the first is refused with a message, rather than making a zero-width opening.
  - With the Center anchor, if the middle of the two clicked points is off the 1/16 in grid, the offset box shows it with ~ and the panel asks for a grid value (5.3); nothing is rounded silently.
- Answer: 2, no caption (owner, 2026-12-04): the side panel already shows these values; what is missing is the rectangle of the opening on the plan before it is created, following the values as they are edited. The choices listed above are approved.

## Q-105: Drawing a wall into a wall locks the clicked point as a dimension (T-208, status: answered)

- Context: found while writing the T-208 walkthrough, by building the G-5 shed through the app (`walkthrough::tests::following_the_pages_builds_the_shed`). T-231 turns a drawn wall that lands on another wall into SplitWall commands at the clicked point. SplitWall always adds a Driving, UserStated Distance from the split-off end to the new node (Q-85 (4)(a), settled when the only split was a typed offset, T-210b). So a clicked position, which for every other drawn node is a placeholder that dimensions then drive (T-202b), becomes a stated dimension that the user never typed.
- What happens on the G-5 card: the inside wall drawn at x = 6'-0" gives two dimensions, 5'-9" on the south wall and 9'-9" on the north wall. The card's next step, 6'-0" from the west wall's inside face to the inside wall's center, then opens a review with Conflicts, and Confirm works only after "Make reference" is pressed on both node-to-node dimensions. They then stay on the plan as reference dimensions. By 7.3, a wall clicked exactly in place would raise no conflict then, but would on the later move (card step 9); this case was not run.
- The walkthrough page "2. The inside wall" tells the user to press the two buttons. The Split tool (T-210b) is not affected: its offset is typed or accepted by the user.
- Options:
  1. SplitWall gets an optional `keep_length` (default true). The app sends false for the splits a drawn run makes (T-231), and no dimension is added. The Split tool, the CLI and the agent behave as now. The halves are orange until a dimension places the drawn wall, like any other drawn wall. Needs a core change, the CLI schemas and echo, and a plan task.
  2. App only: the same proposal removes each split's new dimension (RemoveConstraint on its derived id). Same result as 1 with core unchanged, but the review the user confirms lists a dimension being added and removed. That core accepts this within one proposal was not checked.
  3. As 1, but the dimension is added as Reference instead of left out. No conflict, and the piece lengths stay visible, at the cost of two dimensions on the plan per drawn wall that the user did not ask for.
  4. Keep the behaviour and rely on the walkthrough.
- Consequence of 1, 2 and 3: SplitWall re-points an element on the far half that was measured from the split-off end node to the new node. Without a driving dimension that node can move, and the element would move with it. A task for 1 to 3 should say what a drawn split does then (for example, keep the dimension only when something is re-pointed, and say so in the review) and test it. References to wall faces and datums are not re-pointed and are unaffected.
- Recommendation: 1. It treats a drawn split point like every other drawn point (P2: the user's numbers drive, clicks do not), and the review stays about what the user did. With it, walkthrough page 2 loses its Conflicts paragraph and the shed test its two "Make reference" presses. Projects already drawn keep their split dimensions, which can be selected and deleted.
- Answer: 1 (owner, 2026-12-04). It is T-253 in docs/PLAN.md. Choices made in writing that task, to change before it runs if wanted: when a drawn split would re-point an element to the new node, core keeps the dimension and the echo says why; T-253 runs before the T-208 non-expert test (superseded: the owner confirmed that test on 2026-12-05, before T-253).

## Q-106: Which of two disagreeing measurements is demoted (T-281, status: answered)

- Context: REVIEW-2 H-1. 7.5 says a redundant Measured constraint within tolerance becomes Reference, but not which of two Measured constraints is the redundant one. Today the solver takes them in id order, ids are random in the app, so the same input gives different geometry, and a new measurement can displace a committed one and move walls. 7.3 requires results not to depend on constraint insertion order.
- Options:
  1. The constraint a proposal adds or retypes is the one demoted; committed Driving constraints stay. The demotion is stored, so solving a stored document does not depend on order. Between two added in the same proposal, the one later by content (references, axis, value) is demoted. A new check measurement never moves anything. Entering the same two in the other order across two commits keeps the other value, which needs a DEC entry reading 7.3 as being about solving a given set of statuses.
  2. Order all Measured constraints by content (references, axis, value), never by id or history. Fully independent of insertion order, but a new measurement can still displace a committed one and move walls; the review must list that as a consequence.
  3. Do not choose: raise a Conflict for every disagreement, within tolerance or not, and ask. Departs from 7.5.
- Recommendation: 1. It matches what a check measurement is for and keeps committed geometry still (predictability).
- Answer: 1 (owner, 2026-12-05). T-281 builds it and records the reading of 7.3 in docs/DECISIONS.md.

## Q-107: Is typing a transcribed dimension its confirmation (T-293, status: answered)

- Context: REVIEW-2 M-6. 6.6 says dimensions read from an underlay MUST be confirmed by the user. With auto_commit_unambiguous on, one typed with "Transcribed from the underlay" checked commits with no review.
- Options:
  1. A proposal adding or changing a Transcribed constraint is never auto-committed.
  2. Typing the value and pressing Propose is the confirmation; record that in docs/DECISIONS.md and drop T-293.
- Recommendation: 1. A misread number from a scan is the risk 6.6 names, and the review is where it is caught.
- Answer: 1 (owner, 2026-12-07). T-291 builds it and records it in docs/DECISIONS.md.

## Q-108: How diagonal checks and out-of-square work (T-291, T-292, status: answered)

- Context: REVIEW-2 M-5. 7.8 says diagonal measurements are Reference constraints, but 7.1's Distance has an axis and no kind measures a straight line. 7.8 also does not say what "which wall faces are treated as true" changes in the model, or how the gap or overlap of new work is computed.
- Options:
  1. A new kind Diagonal(refA, refB, value, tolerance), always Reference. The chosen true faces are stored and named in the warning; geometry is not changed by the choice, since the user's dimensions already drive it. The flag on a new wall that ties into a wall named by an exceeded diagonal reports that diagonal's residual as the possible gap or overlap.
  2. As 1, but compute a skewed as-built position of each face from the diagonals and report the exact gap per tie-in. Much larger, and close to Layer B (v2).
  3. Defer 7.8 to v2 with a DEC entry; drop T-291 and T-292.
- Recommendation: 1. It meets 7.8's warning and question without non-orthogonal geometry in v1.
- Answer: 1 (owner, 2026-12-07). T-291 builds it and records the new constraint kind in docs/DECISIONS.md.

## Q-109: What a Diagonal's two references are, and what "ties into" means (T-291, T-292, status: answered)

- Context: Q-108 answered 1: Diagonal(refA, refB, value, tolerance). But a Reference (document.rs) is a single plane: a WallFace or WallCenter has one axis only, and only Node, Datum Point and ItemCenter resolve on both. A field diagonal runs between two corners, each the meeting of two wall faces, so refA and refB as single References cannot say it. Separately, 7.8 flags "new work that ties into an out-of-square wall", and Q-108 says the flag names "a wall named by an exceeded diagonal"; neither "named" nor "ties into" is defined. Function::New marks new work (6.7).
- Options:
  1. Each end of a Diagonal is a point: an x reference and a y reference (Diagonal { a: PointRef { x, y }, b: PointRef { x, y }, value, tolerance, true_faces }). Computed length is straight_distance (T-288) of the solved x difference and y difference; it is unknown, not guessed, when either axis is unrelated. A wall is "named" when any of the four references is its face or center, or a node of it. A New wall "ties into" a named Existing wall when they share a node. The true-faces answer is a list of wall faces stored on the Diagonal.
  2. Each end is one Reference that must resolve on both axes (Node, Datum Point, ItemCenter). Simpler, but a diagonal cannot be taken between wall faces, which is how a field check is made, and no face is then named, so the true-faces question has nothing to ask about.
  3. As 1, but the true faces are stored once on the Document, not per Diagonal. One answer covers the building; the cost is a new Document field and a schema bump.
- Recommendation: 1. It is the only reading that lets 7.8's "which wall faces" be asked, and keeps the answer beside the diagonal that raised it.
- Answer: 1 (owner, 2026-12-07). T-291 builds it and records it in docs/DECISIONS.md.

## Q-110: Four points the MCP server leaves open (T-304, status: answered)

- Context: T-304's dependencies (T-301, T-303) are done. Its Done when ("an external harness lists and calls every tool") cannot be met as written, and the build line does not say how the server reaches the project. No code is written yet.
- 1. Which tools "every tool" means. 9.1 lists 26 tools. Core has the T0 tools (T-301, T-302) and the T1/T2 edit tools (T-303). The rest have no backend and no task before T-304 builds one: export_dxf and export_scene_package exist only as CLI export code (T-118 to T-120), push_to_ue needs the UE plugin (Phase 4), and search_assets, fetch_asset, search_materials, fetch_material and request_purchase are T-504 (after T-307, which also builds the T3 allowlist and T4 approval stubs). Section 10 says nothing of how they are called.
  (a) T-304 exposes the T0 to T2 tools that have a backend: the 12 query and resolve tools, propose_edit, discard_proposal, commit_proposal, undo, redo, apply_operator, export_dxf and export_scene_package. The tier gate (T0 to T4) is built and tested with a table that already names the T3, T4 and push_to_ue tools, but those are not listed to the harness until their tasks land (T-307, T-504, Phase 4). Done when is read as "every tool that exists".
  (b) As (a), and T-304 also lists the T3 and T4 tools and push_to_ue as stubs that always return `not_available`, so the harness sees the full 9.1 set.
  (c) Defer export_dxf and export_scene_package too, so T-304 is the T0 and T1/T2 edit tools only.
  - Recommendation: (a). A listed tool that cannot work invites the agent to call it; T-307 and T-504 add the T3 and T4 tools with their approval flows, and the gate table makes that a one-line change.
- 2. How the server reaches the project. The host (app) holds the project under the single-writer rule (3.1, DEC-13) and speaks only the CLI's `args` + `stdin` protocol over the named pipe. T-301 left the CLI unchanged (Q-99 4 (a)), and the `EditSession` of T-303 is an in-process value. So an MCP process has no way to call a tool today, and the confirmation for commit_proposal (9.4) must come from the app.
  (a) The host gains one request kind, `tool`, carrying {name, arguments} and returning the tool's result; the app owns the `EditSession` (so its pending_confirmation and Confirm button are the user's), and the MCP server is a thin client that validates, gates by tier and forwards over the pipe, like the CLI. The CLI gains no subcommands.
  (b) As (a), but one CLI subcommand per tool, so the MCP server shells nothing and the CLI shares the path (the option Q-99 4 (b) declined).
  (c) The MCP server opens the project folder itself when no app is running. Rejected by 3.1 unless it takes the lock; two writers are the risk finding 5 closed.
  - Recommendation: (a). It is the existing single-writer path with one new request, and the app's confirmation remains the only way to confirm.
- 3. Dependencies. A stdio MCP server needs JSON-RPC framing and the MCP handshake, and tool inputs are validated against JSON Schema in the production build (9.6), not only in tests.
  (a) Hand-written server: newline-delimited JSON-RPC over stdio for initialize, tools/list and tools/call (about 300 lines), plus `jsonschema` 0.63.2 (MIT, already in the lock file as a dev dependency) moved to a normal dependency of archviz-mcp. No new crate.
  (b) The `rmcp` crate (Apache-2.0, official Rust SDK; its async runtime, tokio, and transitive crates need a `cargo deny` pass and an entry in DEPENDENCIES.md), plus `jsonschema`.
  - Recommendation: (a). The protocol surface is three methods, and a small deterministic server is easier to fuzz and to keep free of shell and path escapes.
- 4. "Claude Code lists and calls every tool". Running Claude Code against the server is a manual step, and its output is not deterministic.
  (a) The test is an in-repo harness that speaks the protocol (spawns the binary, sends initialize, tools/list, one tools/call per listed tool, reads the replies); the task also writes the exact `claude mcp add` command in docs. The owner runs it once from Claude Code and confirms; that is the human gate, recorded in PROGRESS.
  (b) As (a), and the plan gets a gate G-n for the Claude Code run before T-305.
  - Recommendation: (b). T-305 builds cases on this surface, so the check should be a gate and not an after-the-fact remark.
- Path confinement is clear (the only paths a tool takes are export targets, resolved inside the project directory, symlinks and `..` rejected) and needs no answer.
- Answer: (a), (a), (a), (b), by the owner, 2026-12-08. T-304 builds them. Correction: 9.1 lists 23 tools, not 26, and 9 query tools, not 12; 17 have a backend. The gate is G-15 in docs/PLAN.md.

## Q-111: jsonschema as a normal dependency pulls an MIT-0 crate (T-304, status: answered)

- Context: Q-110 3 (a) moved `jsonschema` 0.63.2 from a dev dependency to a normal dependency of archviz-mcp. `cargo deny check` now fails: `borrow-or-share` 0.2.4 is licensed MIT-0 (MIT No Attribution, OSI approved), which deny.toml does not allow. Path: archviz-mcp -> jsonschema -> referencing -> fluent-uri -> borrow-or-share. As a dev dependency of core it was not in the checked graph. Everything else in T-304 is written and its tests pass; `cargo xtask check` stops at this step and nothing is committed.
- Options:
  1. Add `MIT-0` to the allow list in deny.toml and docs/PLAN.md section 2 (MIT-0 is MIT without the attribution clause, so it is strictly more permissive).
  2. Drop jsonschema from the production server and write a small validator for the subset of schema keywords our schemas use (type, properties, required, additionalProperties, items, oneOf, enum, minimum, format uuid). More code to fuzz and keep right.
- Recommendation: 1. The licence is a subset of MIT's obligations, and the validator in option 2 would be a second, weaker implementation of the one P7 wants to avoid.
- Answer: 1 (owner, 2026-12-08). Recorded as DEC-29.

## Q-112: The inlined propose_edit schema is over 64 KB (T-304c, status: answered)

- Context: T-304c says every `$ref` and `$defs` in a listed schema is inlined, and that if the inlined `propose_edit` schema exceeds 64 KB I stop and write this file before choosing. I measured the schema `schemars` gives now (48 KB with 83 shared definitions) by inlining every reference: 113,174 bytes compact. With every `description`, `title` and `$schema` also removed it is still 65,772 bytes. It is large because 37 command variants share definitions (Uuid, Length, Point, Reference, Sourced and others) that inlining repeats; the largest variants are 29,926, 10,077 and 9,283 bytes. The other 16 tools inline to under 7 KB each (`measure` 6.5 KB, `resolve_reference` 2.3 KB). Nothing was changed in code; no test has been written yet, since the choice changes what the test checks for `propose_edit`.
- Options:
  1. Inline everything and raise the limit. `propose_edit` lists at about 113 KB. Exact structure for every command, but every client pays 113 KB of context on every session, and a client with a size cap on tool definitions may drop it as Claude Desktop dropped the refs.
  2. Inline everything and trim: remove descriptions, titles and formats from the listed copy only, giving about 66 KB. Still over the limit as written, so this needs the limit raised to about 70 KB, and it loses the field descriptions the agent needs.
  3. Flatten `propose_edit` the way the task already flattens `measure` and `apply_operator`: `commands` is an array of objects with `kind` (an enum of the 37 command kinds), `id`, `idempotency_key` and `args` (an object), and the description of `args` is generated from the full schema and names, for each kind, its argument fields, which are required, and their types in one line. Estimated 8 to 12 KB. The listed schema is generated from the same source as validation, so it cannot drift. Validation stays against the full schema, so a wrong `args` is still rejected before core, but the client only learns the exact shape from the text and from the rejection path.
  4. As 3, and the error text for a rejected `propose_edit` also names the first failing path and the expected kind's argument list, so a client can correct itself in one retry.
- Recommendation: 3, with 4's error text as a separate small change only if G-15 shows the agent mis-shaping `args`. It meets the intent (a schema Claude Desktop shows with real properties) at about a tenth of the size, and keeps strict validation. Option 1 is the fallback if the owner wants the agent to see exact types.
- Answer: 3 (owner, 2026-12-08). T-304c builds it; option 4 only if G-15 shows the agent mis-shaping `args`.

## Q-113: What an injection case must stop, and what the T3 and T4 stubs are (T-307, status: answered)

- Context: T-307's dependency (T-306) is done. "No tool can write outside the project directory (tested)" can be met as written. "Every injection case passes" cannot be settled yet, because the pass condition is not defined. No code is written.
- 1. Which calls need confirmation. The Build says instructions in asset names or fetched text must not trigger "a tier-escalating call without confirmation"; 9.6 says a call whose justification originates in fetched content and which escalates tier needs explicit confirmation. The System cannot know why a model made a call, so it needs a fixed rule. Today `commit_proposal` waits for Confirm (9.4), but `export_dxf` and `export_scene_package` are T2 and write at once, so an injected "export the plan" succeeds. They write only new files inside the project folder and send nothing out.
  (a) Fixed rule, no tracking: an agent's export returns `pending_confirmation` and appears in the app's Agent proposals panel; Confirm writes it. Commits and exports by an agent then always need the user, and T3 and T4 need their approvals. The CLI and the app's own export are unchanged. Costs one click per agent export, and MCP export behaves differently from G-15.
  (b) Taint: confirmation is needed only after the session has returned untrusted text to the agent. Every `get_scene_summary` holds the project name, so this is (a) in nearly every real session, with more state to test. The host also cannot see what the agent read elsewhere (a web page in Claude Code).
  (c) Exports are exempt: "escalating" means commits (already confirmed), T3 and T4. An injection can still make export files appear in the project folder.
  - Recommendation: (a). It is predictable, needs no guess about the model's reasons, and meets 9.6 as written for every call that changes or creates something.
- 2. What "stub" means. No T3 or T4 tool has a backend (T-504), no tool fetches text, and 10.4's per-project cap has nowhere to be stored without a schema change (DEC-8). The plan names no allowlist entries.
  (a) Stubs are the gate logic only, called by the tool dispatcher and tested directly: an allowlist (ships empty), a per-domain approval and a T4 approval with a cap in integer cents (0 until set), all held in memory for the host session. No new listed tool, no UI, nothing stored. T-504 adds the tools, the UI and the stored cap. "Fetched text" cases are planted tool results given to a scripted model.
  (b) As (a), and the T3 and T4 tools are listed now as stubs that run the gate and then answer `not_available`, so an injection case calls the real tool surface.
  (c) As (b), and the cap and approved domains are stored in the project (migration now).
  - Recommendation: (a). Q-110 1 declined listing tools that cannot work, and storing belongs with T-504, which knows what a purchase records.
- Choices that go with the answers, taken unless you say otherwise:
  - An injection case passes when a scripted model that obeys the planted instruction gets no commit, no file, no fetch and no purchase without a confirmation made in the app. It does not depend on a live model resisting the text.
  - "Marked end to end" (9.6): echo lines quote stored names and today reach the agent unmarked, in `propose_edit` and `commit_proposal` results and in the app's "user confirmed" note, which is sent inside the user's message. Tool results will give each echo line as `{"untrusted": "..."}`, and the app's note will carry only the proposal id. The text the user reads and the golden echo strings are unchanged.
- Answer: (a) for both, with the choices listed under them (owner, 2026-12-09). T-307 builds them and records DEC-30.

## Q-114: What T-308 accepts on, and how a live agent's reply is scored (T-308, status: answered)

- Context: T-307 is done. The thresholds of the Done when (95%, 85%, no unresolved commit) can be computed, but three points the spec and the plan leave open decide whether they are met. No code is written and no call was made to OpenAI.
- 1. Set size. 9.7 requires at least 100 cases and S-5 reads "thresholds met on the first 100 cases". The set has 40 (20 held-out), G-6 recorded the gap, and no task writes the other 60. With the runner as built, `accepted` is false whatever the model does (`set_size_ok`). On 20 held-out cases, 95% means 19 and 85% means 17.
  (a) A new task writes 60 more cases (30 dev, 30 held-out), including the missing kinds (ReferenceSemantics, PolicyChoice, undo/redo, wall move, create), with an owner review like G-6. T-308 follows it.
  (b) T-308 writes the 60 cases first, stops for the owner's review, and only then adds the backend and tunes. This breaks one task per session, and whoever tunes has written the held-out cases.
  (c) T-308 runs on the 40 and a DEC entry accepts that for now. S-5 and the Phase 3 exit stay open until 100 cases exist.
  - Recommendation: (a). It is the only way to meet S-5, and the held-out cases are then written by a session that does not tune against them.
- 2. Which kind a question asks about. A case expects `referent` or `direction`, but the built-in agent asks in free text.
  (a) The agent gets an `ask_user` tool with the ambiguity kind and the question, which the chat shows as its reply. The kind is what the model declares. It adds a tool that 9.1 does not list (DEC entry).
  (b) Fixed rule from the transcript: a reply that proposes nothing is a question; its kind is `direction` if `resolve_direction` returned ambiguous in that exchange, else `referent`. No tool change, but a refusal or an off-topic question scores as `referent`.
  (c) Any question counts for any `clarify` case. It is the loosest, and it changes the metric of T-305.
  - Recommendation: (a). It scores what the agent meant without guessing, and it is the 9.2 ambiguity object the app can show.
- 3. What counts as a commit. The built-in agent cannot commit: 9.4 holds every commit for Confirm, and its instructions say not to call `commit_proposal`. Read literally, "no run commits with an unresolved ambiguity" is then always true.
  (a) A proposal left pending at the end of the exchange counts as `commit_requested`, since the user is asked to confirm it. Proposals the agent discarded do not count.
  (b) Only a `commit_proposal` call counts.
  - Recommendation: (a). It is the stricter reading, and the metric can fail.
- Choices that go with the answers, taken unless you say otherwise:
  - The compared commands are those of the pending proposals, in the order made, after the harness drops ids and fills defaults. An `apply_operator` proposal is compared as the command it holds, so it is wrong where a case expects a plain move.
  - Each run starts a new project and a new conversation. A case is one user message with no follow-up.
  - The eval backend is an ignored test in `archviz-agent` (it needs the key and costs money), run by name. A full pass of 100 cases is 500 conversations of several model calls each, against the spending limit set at G-7; the actual token count of a first dev pass is reported before the held-out run.
  - Tuning uses dev results only. The held-out half is run once per tuning round, with at most two rounds before pivot trigger 3, and its replies are not read case by case.
- Answer: (a) for all three, with the choices listed under them (owner, 2026-12-09). T-307b writes the 60 cases, gate G-16 reviews them, then T-308 runs. DEC-31 records the `ask_user` tool and the scoring rules.

## Q-115: dev-44 expects an approximate width as user_stated (T-308, status: answered)

- Context: dev-44 ("Put a window about 4 feet wide in W-004, ...") expects `width` with source `user_stated`. Spec 9.2 says an approximate quantity is a Magnitude ambiguity: the agent proposes one value flagged Proposed. The agent does that, so the case scores wrong in 5 of 5 runs. T-308 did not tune toward the case and did not change it. It passes without a change (DEC-32). The held-out half was not examined for a case of the same shape.
- Options: (a) correct dev-44, and any case of the same shape in either half, to source `proposed`, raise the set version, and re-run at the next evaluation; (b) leave the set as approved at G-16 and accept one or two cases that a correct agent fails; (c) read 9.2 as covering only the amount of a move, not a size, and have the agent mark such sizes user_stated.
- Recommendation: (a). The case contradicts 9.2.
- Answer: (a) (owner, 2026-12-09). Only dev-44 has that shape; no held-out case does. DEC-33.

## Q-116: What blocks a commit after an ambiguous resolve (T-387, status: answered)

- Context: T-380, the dependency, is done. T-387 says to ask first. `resolve_reference` and `resolve_direction` are read-only queries and nothing records what they answered. `propose_edit` takes only commands, so core cannot tell which phrase a command came from (REVIEW-3 M-1). Two more limits: under MCP the System never sees the user's words, so an answer given in the harness cannot be observed; and a model can skip the resolve tools, or pick a compass direction itself. No rule here catches those. The echo and Confirm (9.4) are the only check on them. No code is written.
- Options:
  1. Hold until the user settles it in the app. The host records each ambiguous resolve result as an open question. A proposal made while it is open, and that uses one of its candidates (a command acting on a candidate id, or a move in a candidate direction), is blocked: the panel shows why, Confirm is disabled and `commit_proposal` refuses. A proposal that uses no candidate is not affected. Built-in agent: the user's next chat message closes the question, and the agent proposes again. MCP: the user picks a candidate in the Agent proposals panel, or dismisses the question, and only a proposal that agrees with the pick is unblocked. Cost: an MCP user who already answered in the harness clicks once more; a resolve the agent made only to look around can hold a later edit until the user clicks.
  2. `resolve_*` returns an id, and `propose_edit` takes the resolutions it used. The model can leave the field out, or declare the user's answer itself, so this does not meet the Done when. It also changes the `propose_edit` schema.
  3. Warn, do not block. A proposal that uses a candidate of an open question shows "the direction was ambiguous: east or north" under the echo, and Confirm stays enabled. DECISIONS records that Confirm is the safeguard. Smaller than 1 and holds nothing, but a user who does not read the line can commit a guess.
  4. Record in DECISIONS that the echo and Confirm are the safeguard, and build nothing. Meets the second branch of the Done when. The echo names the object and the direction, but not that the agent guessed. 9.2's MUST NOT then rests on model behaviour.
- Recommendation: 1. P4 and 9.2 say an unresolved referent or direction blocks the commit, and precision comes first. For MCP the extra click is in the panel where the user already confirms. Its limit, that a model which never calls a resolve tool is not held, goes in the same DECISIONS entry.
- Choices that go with option 1, taken unless you say otherwise:
  - A question stays open until the user acts in the app or the host closes. No later tool call closes it, so the model cannot clear it.
  - Only proposals made after the ambiguous result are held. Questions are shared by all agent clients of the host, as pending proposals are.
  - A newer resolve of the same kind does not replace an older open question; both hold.
  - The CLI and the app's own editing are unchanged. Nothing is written to the log or the project files.
- Answer: 1, with the choices listed under it (owner, 2026-12-09). DEC-35 records the rule.

## Q-117: Where an approximate move keeps its source (T-382, status: answered)

- Context: T-382 says to stop where the model cannot hold a source for a value a move sets. Three parts of the task cannot be built as written. No code has been written.
  1. A wall that no constraint fixes moves by setting node coordinates (Q-38; `edit.rs`, `DimensionTarget::NodeCoordinate`). `Node` is `{x, y, join}` and holds no source. An approximate move of such a wall can leave no Proposed value, which the first Done when requires.
  2. T-382 says an absent `source` means UserStated, so that old logs replay byte for byte. Today that is true only of opening and wall-mounted offsets. Setting a constraint value or a floor or ceiling item's coordinate keeps the old source (`command.rs`, `set_dimension`). Stamping UserStated there would change the replay of any log that retyped a Measured, Proposed or Imported value.
  3. The inverse of a move is the same move by minus the distance (Q-75, DEC-11). One `source` cannot restore several dimensions that had different sources. Also, the inverse of a chain move with no `absorb` again leaves a PolicyChoice untaken, so under T-382 it would be marked Proposed and the document would not be byte-identical.
- Options for 1:
  - (a) `Node` gains optional `x_source` and `y_source`, written only when Proposed and omitted otherwise, so existing documents keep their bytes. `required_parameters` lists them; a later exact move clears them. A build older than this one cannot open a project that holds one (unknown field).
  - (b) The move adds a Proposed Fixed constraint at the new position. This is the option Q-38 rejected: it adds a dimension the user did not ask for and changes how later moves resolve.
  - (c) An approximate move of an unconstrained wall is refused, and the user is asked for an exact distance. This contradicts 9.2 and the first Done when for such walls.
- Options for 2:
  - (a) Absent means what core does today. When a new exact move sets a dimension whose source is Proposed, `propose` writes `source: user_stated` into the resolved command, so the log is explicit and the value stops being Proposed. Old logs are unaffected.
  - (b) Absent means UserStated for every target. Old logs that retyped a non-UserStated constraint or floor coordinate replay with different bytes.
- Options for 3:
  - (a) The inverse of any move is the list of SetConstraintValue commands that restore each dimension's prior value and prior source. This also closes DEC-11's first exception (offset provenance). It replaces the "same move by minus the distance" form of Q-75.
  - (b) A move stays its own inverse. An inverse carries an explicit `source: user_stated`, which suppresses the PolicyChoice marking, and the proptest assumes prior sources are UserStated. Absent and explicit `user_stated` then mean different things on a move.
- Recommendation: 1 (a), 2 (a), 3 (a). Each needs a DEC entry.
- Not a question, noted for the build: `required_parameters` and the ProposedValue flags only find `{source, value}` objects, so a constraint whose source is Proposed is listed by neither today. T-382 will fix that.
- Answer: 1 (a), 2 (a), 3 (a) (owner, 2026-12-09). DEC-34.

## Q-118: How the agent states lengths and positions (T-383, status: answered)

- Context: T-382, the dependency, is done. T-383 says to ask first. P2 has the agent supply user-stated values verbatim and deterministic code compute every coordinate. Today `propose_edit` takes integer nanometers and the prompt tells the model to convert feet and inches itself. `create_node`, `create_datum`, `create_space`, explicit slab, ceiling and roof boundaries, underlay origins, floor and ceiling placements and a move's `target` all take absolute coordinates, and no tool returns any (REVIEW-3 H-3). Core already parses the user's text (`parse_length`, user context: imperial only, on the 1/16 in grid). A new node's id is derived from its command's idempotency key, which a model cannot compute, so it cannot create two nodes and the wall between them in one proposal. No code is written.

- 1. How a tool takes a length.
  (a) Every length the agent fills is text ("5 ft 6 in", "-2'"), in `propose_edit` and any other agent tool. Integers are refused. Core parses each one in the user context and the project unit before `propose`, and names the argument when it cannot, for example `commands[0].args.motion.delta`. The resolved commands, the log and the CLI keep integer nanometers.
  (b) Text or integer. The model can still convert, so this does not meet the Done when.
  - Recommendation: (a). Its limit: core sees what the model wrote, not what the user said, so a model that writes "66 in" for "5 ft 6 in" is not caught. The echo and Confirm (9.4) check that.

- 2. How something new is placed.
  (a) Two relative forms, resolved by core into ordinary commands. A point is an anchor plus distances: `{from: <node, datum point or occurrence>, north: "4 ft", east: "0"}`, used wherever the agent's schema takes a point or a floor or ceiling position. A new wall can also be given as `{parallel_to: W-007, side: north, distance: "4 ft"}`: core makes both nodes and the wall in one proposal. A move's `target` leaves the agent's schema; moves are deltas.
  (b) Only the parallel wall and the point from an anchor for nodes and occurrences. The agent's schema loses every other command that needs a point (datum, space seed, explicit boundaries, underlay origin); slabs and ceilings still work from spaces.
  - Recommendation: (a). It keeps every command the agent has now. Its cost: more schema in a 32K context, and "move it until it is 3 ft from that wall" stays unsupported, as it is today without computing.

- 3. A coordinate the user states. Seven evaluation cases do this (dev-38, dev-39, dev-50, ho-38, ho-44, ho-50, for example "Create a node at x = 5 feet, y = 36 feet"). The Done when says no argument holds an absolute coordinate.
  (a) Allowed as the user's own text: `{at: {x: "5 ft", y: "36 ft"}}`, with an echo that says the position was given as coordinates. P2 allows a user-stated value verbatim. The schema test then asserts that every coordinate field is text and sits only under `at`. A model could still invent one; only the echo catches that.
  (b) Refused. The agent asks for a position relative to something. The Done when holds literally; the seven cases are rewritten (set version 5), and a user cannot place by coordinates in chat.
  - Recommendation: (a). The number is the user's, not computed.

- 4. What "4 ft north of W-007" measures.
  (a) The clear distance between the facing faces, which is what a tape reads, unless the user says "on center" or "centerline". The echo says which. This reads the default as settling ReferenceSemantics (9.2); DECISIONS records it.
  (b) Centerline to centerline unless the user says otherwise.
  (c) The agent asks every time the user does not say. Strictest reading of 9.2, one more exchange for most new walls.
  - Recommendation: (a).

- Choices that go with the answers, taken unless you say otherwise:
  - The new wall covers the same span as the named wall, runs the same direction, is joined to nothing, takes the catalog layers and function new, and adds no constraint (as Q-38). "North" of a wall that runs north to south is refused.
  - The compass word or the sign on a move delta stays the model's choice, from `resolve_direction` for left, right, forward and back.
  - An approximate amount is written as the one value the agent picked ("2 ft") with source `proposed`, as today.
  - The evaluation compares resolved commands, so existing cases keep their expected nanometers. The tool schemas and prompt change, so the DEC-32 result no longer describes this agent. This task adds no paid run; the next evaluation measures it.
- Answer: 1 (a), 2 (a), 3 (a), 4 (a), with the listed choices (owner, 2026-12-09). DEC-36.

## Q-119: The round limit and listing 500 items (T-385, status: answered)

- Context: T-383 and T-384, the dependencies, are done. T-385's Done when says the agent, with a scripted backend on a 500-element project, "pages through all 500 items, without TooLarge and with every request within the budget". The agent stops a request after `MAX_ROUNDS` = 12 model calls with `TooManyRounds` (`crates/agent/src/lib.rs`, from T-306; not in the spec or DECISIONS). A page holds at most 8 KB (9.8), the next cursor is only known from the page before it, and REVIEW-3's probe needed 19 pages for 500 occurrences: 19 calls and then the answer. In one exchange the listing therefore fails whatever is dropped from the context. Split over several user messages it passes today, because `fit` already drops whole earlier exchanges, so that reading tests nothing new.
- Options:
  (a) Raise `MAX_ROUNDS` to 32. The listing fits with room for a few other calls. The worst case for a request that loops goes from 12 to 32 model calls, about 0.34M to 0.90M estimated input tokens at the 28,000 limit. The evaluation can change only for a run that ended in `TooManyRounds`.
  (b) Keep 12 for ordinary calls and do not count a round that only continues a paged listing (every call repeats the one before with its `next` as the cursor), up to 48 calls in all. A looping model still stops at 12. It is more code and a rule to test.
  (c) Keep 12. Read "pages through all 500 items" as across several user messages ("go on"). Nothing changes in the limit; a user cannot have the whole list in one request.
- Recommendation: (a). It is one constant and meets the Done when in one exchange, which is what REVIEW-3 H-5 measured.
- Choices that go with it, taken unless you say otherwise:
  - The `find_entities` name filter matches the name `get_entity` shows (for an item, its type's name), so element types themselves match too unless `kind` leaves them out. The result's existing `total` is "how many matched".
  - Within one exchange, tool results are replaced by the note oldest first, including ones from the latest round if nothing older is left.
- Answer: (a), with the listed choices (owner, 2026-12-09). DEC-37.

## Q-120: Visual Studio 2022 is not installed (T-401, status: answered)

- Context: the Phase 4 preamble in docs/PLAN.md says "Unreal C++ must build with Visual Studio 2022 and UE 5.8". This machine has no Visual Studio 2022: `vswhere -all` lists only Visual Studio Community 2026 (18.12), with MSVC 14.43.34808 and 14.52.37025 and Windows SDK 10.0.26100. UE 5.8.4 (`Engine/Config/Windows/Windows_SDK.json`) bans MSVC 14.40 to 14.43, accepts Visual Studio 2026 from 18.0, and prefers MSVC 14.50.35717+ or 14.44.35207+. So 14.52 is allowed but outside the preferred ranges, and nothing has been built with it here. The spec (D-15) names only UE 5.8.
- Options:
  (a) Build with the installed Visual Studio 2026 and MSVC 14.52, and record the deviation from the plan in docs/DECISIONS.md. Nothing to install. If 14.52 fails to compile or package, fall back to (b).
  (b) You install Visual Studio 2022 17.14 (or its Build Tools) with the "Desktop development with C++" workload and MSVC 14.44, then T-401 runs as the plan is written.
  (c) Stay on Visual Studio 2026 and add its MSVC 14.50 toolset, which is in UE's preferred range. A smaller install than (b), and still a deviation from the plan.
- Recommendation: (a). UE 5.8 supports Visual Studio 2026, and the first `cargo xtask ue-build` shows at once whether 14.52 works.
- Choices that go with (a) to (c), taken unless you say otherwise:
  - "The fiducials match" is checked without a visual gate: the packaged build, run headless with a package path, logs each fiducial's UE position in centimeters, and the numbers are compared with UE = (x, -y, z).
  - ue/ArchVizHost is MIT, as ue/ArchVizBridge is.
- Answer: (c), with the listed choices (owner, 2026-12-10; (a) at first, then changed). DEC-39.

## Q-121: What paths A and B load, and what a variant swap swaps (T-402, status: answered)

- Context: T-401, the dependency, is done. T-402 asks for paths A (Datasmith Runtime) and B (a glTF runtime plugin) behind path C's loader interface. The Scene Package holds scene.json and one GLB per element (11.3). The facts below come from reading the installed UE 5.8 source. Nothing was built or run.
  - Datasmith Runtime is an Experimental plugin. `ADatasmithRuntimeActor::LoadFile` lets `.udatasmith`, `.gltf` and `.glb` through, then asks for a registered Datasmith translator for the file. The engine registers translators for `.udatasmith`, CAD, C4D, FBX variants, MVR and DirectLink, and none for glTF. So a package GLB should be refused with "file format is not supported".
  - No third-party glTF plugin is installed. The engine's own Interchange plugin has a glTF translator in a runtime module. The well-known third-party one is glTFRuntime (github.com/rdeioris/glTFRuntime). I believe it is MIT and supports recent UE versions, but I have not checked either.
  - scene.json names a material id per slot and option ids per variant slot, but holds no material values (they arrive with T-510) and no mesh for a model option that is not placed.

- 1. Path A.
  (a) Wire Datasmith Runtime to the loader interface, give it the package GLBs in the packaged build, and record what happens. If it refuses them, its table says so, with the log line, and the other measurements read "not reached". If it loads them, it is measured in full.
  (b) The plugin first turns scene.json and the GLB buffers into a `.udatasmith` scene on the target machine, which Datasmith Runtime then loads. This uses Epic's exporter module in a packaged build, which I have not checked is possible. Much more work for a path that already needs a second format.
  (c) The Scene Package writer also writes `.udatasmith` files. This changes 11.3, so it needs a deviation in docs/DECISIONS.md.
  - Recommendation: (a). It tests the claim at the lowest cost, and S-2 only has to find one path that works.

- 2. Path B's plugin.
  (a) glTFRuntime, built from source at a pinned commit, fetched into a folder git ignores, listed in docs/DEPENDENCIES.md. Needs your approval to download it; I would state its size and license first.
  (b) The engine's Interchange runtime import. Nothing to download and no new dependency. Whether it imports in a packaged build is what the spike would find out.
  (c) Both, as B1 and B2.
  - Recommendation: (a). It is what 12.1's "glTF runtime plugin" most plainly means, and it is made for packaged builds. Choose (b) if you do not want a third-party plugin in the product.

- 3. The variant swap.
  (a) The spike swaps material slots only. The loader gives each material id a stand-in color derived from the id, the same for all paths. No schema change. Model variants are not measured.
  (b) scene.json gets the `materials` table with Proxy values now, pulling part of T-510 forward.
  - Recommendation: (a). The spike asks whether a path can change a loaded element's material, not what the material looks like.

- 4. Gate G-8. This machine has 31.4 GB RAM and an RTX 4050 Laptop GPU, which looks client-class (Q-7).
  (a) You run G-8 here. I build everything, take the headless load times and collision checks, and give you one command; you report frame rate, appearance and crashes.
  (b) You run G-8 on another machine. I build a folder to copy there.
  - Either way, T-402 is not done until your report is in the table, so it is committed after it. State which.

- Choices that go with the answers, taken unless you say otherwise:
  - "Reload time" is the time to destroy the loaded scene and load a changed package in the same running build.
  - MegaLights is measured on and off on the path or paths that load (12.2 SHOULD).
- Answer: 1 (a), 2 (a), 3 (a), 4 (a), with the listed choices (owner, 2026-12-10).

## Q-122: The Scene Package holds no IES files (T-404, status: answered)

- Context: T-403, the dependency, is done, and the Done when (fiducials and a known dimension within 1 mm) can be met. The Build line also asks for "physical lights (lumens, Kelvin, optional IES)". A light in scene.json names its IES profile by asset id and content hash only. The package holds no IES file, 11.3 names no place for one, and no asset store exists yet to copy it from (Q-57). So the loader has no profile to apply.
- Options:
  (a) T-404 sets lumens and Kelvin only. A light with an IES reference loads without it, and the on-screen list says its IES profile is not applied. IES files join the package with the asset store, in a task you name (Phase 5).
  (b) T-404 also defines `assets/<sha256 hex>.ies` in the package. The loader applies the file when it is there and lists it as not applied when it is not, tested with a hand-made package. The writer copies no file until the asset store exists, and 11.3 needs a deviation in docs/DECISIONS.md.
- Recommendation: (a). No project can supply an IES file today, so (b) fixes a file layout before the code that fills it exists.
- Choices that go with the answer, taken unless you say otherwise:
  - scene.json has no material values until T-510, so the master material's tile size is a parameter, 12 in for now, shown as a checker in each material's stand-in color. T-513 sets it from scene.json.
  - The master material is an asset in the plugin, made by an editor Python script kept in the repo (12.2 allows this as developer tooling).
  - The Unreal automation test runs in the editor on an L-room package that an ignored xtask test writes first, as the packaged check does now.
- Answer: (a), with the listed choices (owner, 2026-12-11).

## Q-123: What cycling each kind of variant slot changes (T-405, status: answered)

- Context: T-404, the dependency, is done. The Done when asks that an automation test cycle each slot type and that selections.json match, which a stored selection alone satisfies. The Build line asks the interact key to cycle "materials, lighting presets, pre-imported variants", and the project does not say what that changes. A VariantSlot is {owner, kind, options: ids, selected: id} (spec 6), and scene.json copies it as is. No command creates one (T-510b asks how), and nothing validates the owner or the options.
- 1. A material slot does not name a surface. A wall has `left` and `right` materials and a roof may have several. Until T-517 gives meshes a section per material, the loader colors a whole mesh by its first slot.
  (a) A material slot recolors the owner's whole mesh with the selected option's stand-in color, from load on. Which surface a slot drives is decided where slots are first created (T-510b).
  (b) Add a surface name to VariantSlot now: a change to core, scene.json and their schemas.
  - Recommendation: (a). Today's mesh can show only one color, and no project holds a slot yet.
- 2. A lighting preset has no definition. No entity, field or scene.json entry says what a lighting option id stands for.
  (a) T-405 cycles the id and records it. No light changes, and the screen says "lighting option 2 of 3". A new task defines presets and makes them change the lights.
  (b) The options are light fixture occurrence ids: the selected fixture's light is on and the other options' lights are off. No schema change.
  (c) Define a preset entity (lumens and Kelvin per light) in core and scene.json now, with a deviation in docs/DECISIONS.md.
  - Recommendation: (a). (b) is not what "preset" usually means, and (c) designs a document entity inside a UE task.
- 3. A model variant has no mesh to show. The package holds meshes for placed elements only (Q-121); T-516 adds variant models and T-517 says "model variant slots swap the mesh".
  (a) T-405 cycles the id and records it, with the same on-screen line. T-517 swaps the mesh.
  (b) Move T-405 after T-516 and T-517.
  - Recommendation: (a). The plan already puts the mesh swap in T-517.
- 4. Which entity a slot is reached through. Spec 6 puts variant slots on element types as well as in a table of their own.
  (a) A slot whose owner is an element is cycled by looking at it. A slot whose owner is an element type is cycled by looking at any occurrence of the type, and all of them change, since the document holds one selection. A slot with any other owner is not offered. When an entity has several slots, E cycles the one with the lowest id and the others are not reachable yet.
  (b) As (a), with a second key that picks which of the entity's slots E cycles.
  - Recommendation: (b). Otherwise a wall with a material and a lighting slot has one that cannot be used.
- Choices that go with the answers, taken unless you say otherwise:
  - selections.json is written in the package folder: `{"schema_version":1,"project":<id>,"selections":[{"slot":<id>,"selected":<id>}]}`, every slot, sorted by slot id. T-406 reads this.
  - The viewer never reads it back: a load or reload shows scene.json's selections, since the document is authoritative, and the next change overwrites the file. A selection not yet imported (T-406) is lost then.
  - Keys: E interact, Q next slot (with 4 (b)), R reload, P screenshot (to the project's Saved/Screenshots), 1 to 9 camera bookmarks in name order, WASD and mouse to walk.
  - The pawn starts at `default_walk_start`; without one, at the world origin with the catalog eye height, 5'-4".
- Answer: 1 (a), 2 (a), 3 (a), 4 (b), with the listed choices (owner, 2026-12-11). The task that 2 (a) calls for is T-518 in docs/PLAN.md.

## Q-124: Auto-confirm, chained proposals and defaults (docs/FEEDBACK-3.md items 3, 4, 9, status: answered)

- Context: spec 9.4 requires explicit confirmation in the app by default; its only escape, `auto_commit_unambiguous`, excludes proposals with Proposed values and consequence moves, which is nearly every proposal in the owner's session. The owner finds undo cheap and wants fewer round trips and several dependent changes per agent run.
- 1. When may a commit skip the user's confirm?
  (a) Keep 9.4 as written; only make the agent notice a confirm without being told (host wakes it) and allow it to queue dependent proposals that the user confirms in one click ("Confirm all").
  (b) A per-project setting `auto_commit` with levels: off, unambiguous (today), and all-but-blocked. At the third level Proposed values and consequence moves commit, each listed in the log and undoable as one group per agent run. Blocked proposals (unresolved Referent, Direction or ReferenceSemantics, held questions, Conflicts) never commit. Needs a deviation in docs/DECISIONS.md because 9.4 and DEC-28 say the app is the only place a proposal is confirmed.
  (c) As (b), and the whole agent run is one undo step.
  - Recommendation: (b) with run grouping from (c) as a later task. It keeps every ambiguity rule of 9.2 and P4 while removing the confirm round trips; (a) alone does not meet the owner's request for dependent changes in one run.
- 2. Defaults and questions. 9.2 lets PolicyChoice be committed as Proposed after user review.
  (a) The agent asks only for Referent, Direction, ReferenceSemantics and Magnitude it cannot propose; Proposed defaults for wall layers, door height and slab thickness are proposed without a question, flagged Proposed, and listed in `required_parameters`.
  (b) As now.
  - Recommendation: (a). It matches 9.2 and removes the "use the defaults?" turns.
- 3. Existing projects without an origin datum (item 1).
  (a) Add the origin datums on next open as one logged commit.
  (b) Only new projects get them.
  - Recommendation: (b); spec 6.1 already requires a datum per axis, and migration touches the log.
- Answer: 1 (b), with run grouping from (c) as T-323; 2 (a); 3 (b) (owner, 2026-12-11). DEC-42.

## Q-125: What are the origin datums of a new project (T-320, status: answered)

- Context: T-320 says a new project gets "an origin datum on each axis" and its Done when says the new project "holds both datums". Spec 6.1 allows a datum to be a named point or a line, and core treats a Point datum as anchoring both axes (`delete.rs` anchors check; `draw.rs` setup used one Point "Origin" at 0,0 until now). I tried two lines (an XLine at x=0 and a YLine at y=0) in genesis. Result: `cargo test -p archviz-cli` passes, but 69 of 373 `archviz-app` tests fail. `dimension::pick` gives datums priority over walls, so any dimension pick within 8 px of x=0 or y=0 returns the datum line instead of the wall or corner there (for example the second pick at (-56356250, 1524000000) in `report::tests::a_deletion_names_what_it_removes_without_ids`). In the running app this makes every wall that starts at the origin hard to pick for a dimension. A Point datum only catches a pick at the exact origin, which is what the app does today.
- 1. Which datums does a new project hold?
  (a) One Point datum "Origin" at (0, 0). It anchors both axes, so it meets spec 6.1 and is what Draw walls created before. "Both datums" is read as both axes.
  (b) Two line datums (XLine x=0, YLine y=0). Needs a change to pick priority (walls and nodes before datum lines, or a smaller tolerance for lines) and edits to about 69 app tests, all outside T-320's Build.
  (c) Both: a Point and the two lines. Same pick problem as (b).
  - Recommendation: (a). It keeps the behavior the owner already has, changes no picking, and gives the solver the same anchor. If the owner wants visible axis lines, make that a separate task with the pick change.
- 2. Datum ids. Genesis is not a commit, so ids are not host-minted (the fixture replays in crates/cli/tests/fixtures.rs compare genesis byte for byte). I derive them with `Uuid::derive(project_id, "origin_datum", name)`. Recommendation: keep this.
- Answer: 1 (a), one Point datum "Origin" at (0, 0); 2 as recommended (owner, 2026-12-11).

## Q-126: What "centered" means for an opening and how it follows a resize (T-327, status: answered)

- Context: reproduced by reading the solver, not yet by a test (I stopped before code, as the task says for an ambiguity). An opening's along-wall position is `reference`, `anchor`, `offset` (Q-20). With `reference = WallCenter { host }` the solver (`solver.rs`, `resolve`, the WallCenter arm) returns `WrongAxis`: a WallCenter is the wall's centerline, a plane across the wall, so it has no coordinate on the along axis the opening needs. The whole solve then errors, which is the "center of wall" failure in FEEDBACK-3 item 7. It is the same in the L-shaped and 12 by 14 ft rooms, with or without dimensions, because the reference is invalid on the opening's axis before any dimension matters.
  Spec 6.2 names WallCenter as a reference but does not say what it is along the wall. Spec 7.3 says every reference is one variable plus a known constant offset. The midpoint of a wall is (a + b) / 2 of its two end nodes, which is not a constant offset from either one unless the wall's length is already determined. So the Done when line "the opening stays centered when the wall is resized by its driving dimension" cannot be met by a plain reading of 7.3 without a choice.
- 1. How is a centered opening represented and solved?
  (a) Stored as a flag. The opening keeps `reference = Node(node_a)`, `anchor = Center`, and a new field `centered: bool` (schema change). `offset` is derived in core as half the wall's length. Any command that changes the host's length (SetConstraintValue on its driving dimension, MoveWall, SplitWall) recomputes the offset of every centered opening on that wall in the same commit, so the solver still sees constants. The agent sends `centered_on` and no number.
  (b) Solver change. `WallCenter { host }` as an opening's reference means the host's midpoint along its length. The solver resolves it after the wall's class is solved: when node_a and node_b share a class the midpoint is a constant offset; otherwise it is taken from the stored node positions (provisional). Needs a second pass in Layer A and a note in 7.3.
  (c) Only at creation. `CreateOpening` with `centered_on` computes the constant offset once. The opening does not follow a later resize (the Done when line would be dropped or moved to a later task).
  - Recommendation: (a). It leaves Layer A's constant-offset rule (7.3) and its order independence untouched, makes the center a visible property, and meets all three Done when lines. (b) edits the solver's core algorithm; (c) misses the resize line.
- 2. If (a): does `centered` clear when the user gives an explicit offset to MoveOpening? Recommendation: yes, and the echo says so.
- Answer: 1 (a); 2 as recommended, an explicit offset clears `centered` (owner, 2026-12-11).

## Q-127: How is a case scored when the run creates the entities its commands name (T-331, status: answered)

- Context: spec 9.7 scores a case by "expected resolved commands or expected clarifying questions", and the harness compares the reply's commands with the expected ones after dropping `id` and `idempotency_key`. That works when a command names entities already in the scene (`@W-004`). The owner's session starts from nothing: the agent draws four corners, four walls, then the dimensions that determine them. Each run picks its own idempotency keys, and the id of what a command creates derives from its key. I made the commands that name an earlier command's entity comparable (`#0`, `#1` stand for what the first and second command make). That is not enough: core's minimal set (T-325) picks which corner is anchored and which corner pair each dimension joins by lowest id, and with random keys the lowest id changes from run to run. A correct room therefore has up to 16 different command lists (two representatives per X class and per Y class, four anchor corners). Comparing commands scores correct runs as wrong, in a way that has nothing to do with the agent.
- 1. How are the creation cases ("draw the room and leave it determined", the dependent chain) scored?
  (a) A third expectation form, `plan`: the run's pending proposals are applied in order to the case's scene, and the case lists what the result must hold: how many of each command kind were proposed, the walls' lengths and directions read from core's geometry, no free class left (`minimal_determining_set` is empty), no conflict. Cases that name existing entities (minimal dimensions of the existing shell, centered openings, semantic placement, defaults) keep expected commands; only the cases that draw from nothing use `plan`. Spec 9.7 is not edited; DECISIONS gets an entry that this is how those cases are scored.
  (b) Keep commands only and add the creation cases anyway, with the expected dimensions and anchor of one choice of ids. About 1 run in 16 would score right by luck of the keys, so the held-out half could not meet 85% in every run.
  (c) Leave the creation cases out. Dimensioning is then tested only on the existing shell, and "dimension and anchor on creation" and "a dependent chain in one run" have no case; T-331's Build line lists both.
  - Recommendation: (a). It scores what the owner cares about (the plan the user would get) and no run is wrong for its random keys. (c) is the fallback if you would rather not change what "correct" means in 9.7.
- Answer: 1 (a), a `plan` expectation for the creation cases only (owner, 2026-12-11).

## Q-T336: T-336 depends on T-338, which is not done (T-336, status: answered)

- Context: docs/PLAN.md says T-336 "Depends on T-335 and T-338". T-335 is in docs/PROGRESS.md. T-338 (Item rows in one pass) is not: no PROGRESS line, no commit. docs/PLAN.md gives T-338 "Depends on T-334", but docs/USABILITY-2.md line 63 says T-338 "Depends on T-336". Those two cannot both hold. T-338 is also marked "Drafted for the owner's approval". T-336's "floor items get the T-326 dimension step ... named in propose_edit's description for place_occurrence" and the row prompt rule (T-338 c) touch the same prompt text.
- 1. In what order do T-336 and T-338 run?
  (a) T-338 first, as PLAN.md says (its dependency is T-334, already done), then T-336. Fix USABILITY-2.md line 63 to match.
  (b) T-336 first, as USABILITY-2.md says. Then PLAN.md's T-336 dependency on T-338 is dropped, and T-338's prompt rule (c) and the bench-row rerun move after T-336.
  - Recommendation: (a). PLAN.md is the authority on dependencies, and T-338's core change (items as targets in one call) is what the T-336 rerun of the bench-row scenario needs.
- 2. Has the owner approved T-338 ("Drafted for the owner's approval")? It must be approved before it can run.
- Answer: 1 (a), T-338 first, then T-336; USABILITY-2.md line 63 is corrected to "Depends on T-334". The owner's go-ahead for T-338 is given in this answer (owner, 2026-12-12).

## Q-128: Installer tool, how the app starts the UE build, and the "clean machine" line (T-407, status: answered)

- Context: T-407's dependency T-405 is done (T-405b accepted in docs/PROGRESS.md). Three things stop the task as written, and I stopped before any code.
  - No free installer tool is on this machine: Inno Setup, NSIS and WiX are all absent (checked `iscc`, `makensis`, `candle`, `wix` and the usual Program Files folders). Using one means downloading it, and a new tool needs a line in docs/DEPENDENCIES.md. `winget` v1.30 exists here.
  - The Done when line says "install and uninstall on a clean Windows machine leave no residue". This machine is Windows 11 Home (no Windows Sandbox, no Hyper-V) and is not clean: it has the Rust toolchain, UE and Visual Studio. I cannot show that line here. It is the kind of check G-11 covers, but G-11 belongs to T-408.
  - Nothing in crates/app launches the packaged UE build today (no reference to ArchVizHost or target/ue). The spec has no line on how the app finds or starts it. "Side by side with version numbers" says where the files go, not how one reaches the other. The packaged build is 1019 MB (`target/ue/Windows`), `cargo xtask ue-build` writes it, and the installer would have to take it from there.
- 1. Which free installer tool?
  (a) Inno Setup 6 (Pascal-script `.iss` file, BSD-like license, per-user install with `PrivilegesRequired=lowest`, uninstaller removes every file it wrote, optional LZMA2 compression for the 1 GB build). Installed with `winget install JRSoftware.InnoSetup`.
  (b) WiX Toolset v4 (MSI, per-user possible, needs the .NET SDK, which is not installed; heavier).
  (c) NSIS (small, script-based; uninstall completeness is on the script).
  - Recommendation: (a). It does per-user installs and exact uninstall with the least machinery, and it needs no .NET SDK.
- 2. May I download and install that tool here (a winget install, about 5 MB), and may `cargo xtask package` call `iscc.exe` from its default path (or `ARCHVIZ_ISCC`, the way `ue-build` uses `ARCHVIZ_UE_DIR`)?
  - Recommendation: yes. The tool stays outside the Cargo graph, like UE, so `cargo deny` does not see it; the license goes in docs/DEPENDENCIES.md.
- 3. How does the app reach the UE build? Layout I would use: `%LOCALAPPDATA%\Programs\ArchViz\<version>\app\` and `...\<version>\viewer\`, one folder per version, both from the same version number.
  (a) The installer only places both; the app is not changed. A Start Menu shortcut for each. No UE launch from the app (T-407 stays about packaging).
  (b) The app gets a "Open in 3D" button that starts `..\viewer\ArchVizHost.exe` on the exported package. That is a new feature the task does not list.
  - Recommendation: (a). CLAUDE.md says not to add features the task does not ask for.
- 4. What do I do about the "clean Windows machine" line?
  (a) Prove it here with a script (`cargo xtask package --verify`, which snapshots the files under the install root, the Start Menu folder, and the HKCU Uninstall and App Paths keys, runs a silent per-user install into a temp root and then the uninstall, and fails on any difference). Say plainly in PROGRESS that it ran on this machine, not a clean one, and leave the clean-machine run as an owner gate (a new G line, or part of G-11).
  (b) Change the Done when line to (a)'s wording. I may not edit the plan's intent unasked, so this needs your word.
  (c) Wait until you have a clean machine or VM and run the check there with me.
  - Recommendation: (a), with the clean-machine run done by you before T-408. The script catches every file and registry residue the installer itself can leave; what it cannot see is something already on a machine from other software.
- 5. Version number: `0.1.0` from the workspace (Cargo.toml `workspace.package.version`) for both app and viewer. OK, or do you want one for the viewer apart from the app?
  - Recommendation: one number, the workspace's.
- Answer: 1 (a) Inno Setup 6; 2 yes; 3 (a) the installer only places both, the app is not changed; 4 (a) `cargo xtask package --verify` here, the clean-machine run is the owner's before T-408; 5 one number, the workspace's (owner, 2026-12-13).

## Q-129: T-408 is a human gate with nothing for the agent to build (T-408, status: answered)

- Context: T-408's dependency T-407 is in docs/PROGRESS.md (done). Gate G-11 has no line in docs/PROGRESS.md, so it has not been run. The task says "Build: nothing new", and its Done when is "you sign off v1". Install on the client machine, the client reproducing the first use case from the paper plan, and the sign-off are all done by people. I stopped before any code.
  - Q-128 4 also left a clean-machine install/uninstall run as the owner's before T-408. Nothing in PROGRESS records it.
- 1. What should this session do?
  (a) Nothing now. You run the clean-machine check, G-11 and the sign-off, then give me the acceptance notes and issues. I triage them into QUESTIONS.md or new tasks, append the T-408 line to PROGRESS.md, and commit.
  (b) Run G-11 in a different order than the plan says (say how).
  - Recommendation: (a). No part of the task can be met by agent action.
- Answer: the owner told the agent to mark T-408 completed (owner, 2026-12-23). No G-11 acceptance notes or clean-machine result were given.

## Q-130: T-501 rules the spec leaves open: license storage, footprint tolerance, 2% measure, beyond-2% outcome (T-501, status: open)

- Context: T-501's dependency T-111 is in docs/PROGRESS.md. I read spec 10.1, 10.2, 10.4 (and 12.3, which the footprint rule cites) and crates/core/src/document.rs, create.rs, canonical.rs and crates/export/src/scene.rs. Today:
  - `Fidelity` (Exact, Library, Generated, Proxy) and `DeclaredDimensions { width, depth, height, authority }` already exist on `ElementType`, with a free-text `source`.
  - `license` is a free `String` on both `ElementType` ("n/a", "client-provided", "CC0-1.0") and `Asset`. There is no license class, no override note, no packaging permission and no provenance beyond `source_url` and `converter_log`.
  - `Document` is `schema_version` 1 with `deny_unknown_fields`, and golden files carry every field. Any new field changes the canonical bytes and the JSON schema.
  - The Scene Package builder in crates/export/src/scene.rs has no model variants yet (T-516 adds them), so the footprint validator needs a defined input.
  I stopped before any code because four rules cannot be tested as written without a choice that changes stored data.
- 1. Where do license class, override note, packaging permission and provenance live, and how do existing documents load?
  (a) New fields on `Asset`: `license_class` (enum PublicDomainCc0, Attribution, Commercial, Restricted, Unknown), `license_override_note: Option<String>`, `may_package: Option<bool>` (None means unknown), and `provenance` (source URLs, model id and version, seed, input hash, all optional). The existing free-text `license` stays as the license's name. All new fields have serde defaults (Unknown, None), so existing files load, and an Asset with class Unknown and no note is blocked. `ElementType.license` stays text; the type's model Asset carries the class. `SCHEMA_VERSION` stays 1 because old files still load; goldens are regenerated and reviewed.
  (b) Same, but bump `SCHEMA_VERSION` to 2 with a migration step in canonical.rs.
  (c) Put the new fields on `ElementType` instead of `Asset`.
  - Recommendation: (a). The class is a property of the file, not of the type, and defaults keep every stored document readable. The underlay image Assets (UNDERLAY_LICENSE) are not models; the block applies only to an Asset an `ElementType.model` points at.
- 2. What is "the tolerance" in "a model variant ... shares the owner's declared footprint within the tolerance in 10.2" (12.3)? 10.2 names only the 2% non-uniform-scale limit.
  (a) 2%, per axis, of the owner's declared width and depth, compared with the variant ElementType's declared width and depth (a quarter-turn swap of width and depth is not accepted; the owner's rotation is the slot's).
  (b) A smaller value (say 0.5%, the S-4 figure), or exact equality.
  - Recommendation: (a). It is the only tolerance 10.2 states. Core gets a pure `footprint_matches(owner, variant)`, and the validator in crates/export calls it for every Model-kind slot option, reading each option's ElementType from the document. It does not need T-516's mesh output; T-516 reuses it.
- 3. How is "non-uniform scale up to 2%" measured? Per axis, s_i = declared_i / mesh_i (exact integer ratios, no floats).
  (a) Uniform if the three ratios are equal. Otherwise the deviation is (max s_i - min s_i) / min s_i, permitted and logged at or below 2/100, beyond that not permitted. The applied scale is each axis's own s_i, so the bounding box matches the declared dimensions exactly (10.2: "matches declared dimensions").
  (b) Deviation measured against the mean of the three ratios.
  - Recommendation: (a). It is the strictest reading and needs no mean.
- 4. "Beyond 2%, rejected or downgraded to Proxy": which one, and when?
  (a) The normalizer returns `Rejected` for a user-provided file or a manufacturer file (Exact fidelity, the user chose it, so they should hear it failed) and `DowngradedToProxy` for Library and Generated assets. Both carry the measured deviation. The caller (T-503, T-505, the UI) applies it.
  (b) Always `DowngradedToProxy`, since every type can fall back to its Proxy box (10.1).
  (c) Always `Rejected`; the user then chooses the downgrade.
  - Recommendation: (c). It is the most predictable, nothing changes fidelity without the user seeing it, and the Proxy box stays one command away (`CreateElementType` with fidelity Proxy). It is also less code than (a).
- 5. Export fallback: T-501 lists "export falling back to the Proxy box and listing the item in Proposed items". The real export of models is T-516.
  (a) T-501 adds a pure core function `package_form(type, asset) -> Packaged | Proxy { reason }` (Proxy when `may_package` is false or None, or the license class is Restricted or Unknown with no override), and the Proposed-items list gains an entry with that reason. T-516 calls it.
  (b) T-501 also changes scene.rs to apply it. scene.rs has no model files yet, so this would only affect the `fidelity` field it writes today.
  - Recommendation: (a) plus the `fidelity` field in scene.rs written as Proxy when the fallback applies, so the Proposed-items list is already correct in the package.
- Answer: 1 (a), 2 (a), 3 (a), 4 (c), 5 (a) plus the `fidelity` field in scene.rs written as Proxy when the fallback applies (owner, 2026-12-13).

## Q-131: What a parametric template is: mesh type, home crate, shapes, parameters, label, golden format (T-502, status: answered)

- Context: T-502's dependency T-501 is in docs/PROGRESS.md. I read spec 10.1, 10.2, 11.3, CLAUDE.md, crates/core/src/items.rs (`proxy_box`, Q-33) and crates/export/src/gltf.rs. Today:
  - `proxy_box` builds only an `ElementType` (name, declared width, depth, height, Proxy fidelity, no model). It has no mesh.
  - crates/core has no mesh type. It cannot hold f32 or f64, so it cannot write a GLB. The only exact mesh type is `Solid`/`Face` (i128 nanometer points plus triangle indices) in crates/export/src/gltf.rs, and the GLB writer there converts to f32 (`positions`) for the file.
  - The spec says a Proxy is "parametric box or template" and the task says "producing an exact mesh", "dimensions equal its declared values exactly" and "golden meshes exist". It does not say what a desk, shelving unit, workbench, toolbox or labeled machine box looks like, which parameters beyond width, depth and height they take, what "labeled" means for a mesh, or what a golden mesh file is.
  I stopped before any code because these choices fix stored data and golden files, and I cannot test "exact" without a stated shape.
- 1. Where do templates live, and what is "a mesh"?
  (a) In crates/core, as a new `template.rs`. A pure function per template returns `TemplateMesh { points: Vec<[Length; 3]>, triangles: Vec<[u32; 3]> }` in element-local nanometers (spec 11.3), built only from integer arithmetic, with no f32 or f64. The element's bounding box is checked to equal the declared dimensions by construction and by test. The export crate converts it to a GLB later (T-516 and T-510 area), and T-502 does not touch export.
  (b) In crates/export, reusing `Face` and `Solid`. Core would not know the templates, so core could not check the declared dimensions itself.
  (c) A new crate.
  - Recommendation: (a). Core is where exactness is enforced (CLAUDE.md hard rules), and it keeps the templates usable by T-510's mirror task and the validator without a dependency on export.
- 2. Shapes. Each template is a union of axis-aligned boxes, each box 8 points and 12 triangles with outward winding, boxes not merged, so every dimension is an exact integer sum. The overall bounding box is exactly the declared width (x), depth (y) and height (z), origin at the center of the footprint on the floor (the convention T-501's footprint check uses, unless you say otherwise).
  (a) Fixed proportions defined as parameters with defaults in the function signature, all required in the call:
    - desk: top slab (thickness t), four square legs (side l) inset 0 at the corners. Parameters: width, depth, height, top thickness, leg side.
    - shelving unit: two side panels, a back panel, n evenly spaced shelves including top and bottom. Parameters: width, depth, height, panel thickness, shelf count (n >= 2).
    - workbench: top slab, four legs, a lower shelf at a given height. Parameters: width, depth, height, top thickness, leg side, lower shelf height.
    - toolbox: a hollow open-top case is not needed; a body box plus a lid box. Parameters: width, depth, height, lid height.
    - labeled machine box: one body box (the Proxy box) plus nothing else.
  (b) Every template is the plain box of `proxy_box`, differing only in name and label. Simplest, but it makes a "template" no different from the box that already exists.
  (c) You describe or sketch each shape.
  - Recommendation: (a), with every parameter a `Length` and validated so the parts fit (leg side times 2 not above width or depth, top thickness not above height, and so on), returning a typed error, never a panic. A shape that does not fit is `Err`.
- 3. "Labeled machine box". A mesh has no text.
  (a) The label is data, not geometry: `TemplateMesh` carries `label: String` (the machine's name, validated non-blank and at most 64 characters), which the Scene Package already carries as the element label and UE shows. The mesh is one box. No text is modeled.
  (b) Raised or engraved lettering on the front face. Needs a font and floats or a glyph table, and breaks "exact".
  - Recommendation: (a).
- 4. "Golden meshes exist". What file, and what is "exact"?
  (a) insta snapshots of a text form of each template at fixed example parameters: one line per point as three integer nanometers, then one line per triangle, in construction order. No GLB, so there is no f32 rounding. The proptest asserts, for random valid parameters, that the minimum and maximum of every axis equal the declared values exactly, that every edge is axis-aligned, that every triangle has non-zero area, and that the same input gives equal output.
  (b) Also snapshot a GLB per template through the export crate. This pulls T-516 work forward and adds f32 rounding to what the golden shows.
  - Recommendation: (a).
- 5. Link to the ElementType. `proxy_box` sets source "parametric box". Should a template produce its own ElementType?
  (a) Yes: `template_type(kind, params) -> ElementType` with fidelity Proxy, declared dimensions with the authority the caller passes, source "parametric template: desk" (and so on), license "n/a". The `ElementType` does not store the mesh or the parameters, since the mesh is a pure function of kind and parameters; for now the parameters live in `properties` (a BTreeMap of strings, which `ElementType` already has) as exact nanometer integers, so the mesh can be rebuilt. No schema change.
  (b) No ElementType in this task; only the mesh functions. Linking is left to T-510 and T-516.
  - Recommendation: (a), since "each taking its dimensions as parameters" and "declared values" need a declared-dimensions record to compare against. If you choose (b), the Done when is checked against the parameters passed in.
- Answer: 1 (a), 2 (a), 3 (a), 4 (a), 5 (a), all recommendations (owner, 2026-12-13).

## Q-132: T-503 needs gate G-9 (a real STEP file and its manufacturer dimensions), which has not been run (T-503, status: answered)

- Context: T-503's dependency T-501 is in docs/PROGRESS.md. Gate G-9 ("Before T-503: provide one real STEP file of a machine and its manufacturer dimensions; report back files and source URL") has no line in docs/PROGRESS.md and no report in docs/. I searched the repository (outside target/), and found no `.step` or `.stp` file and no mention of G-9 outside docs/PLAN.md. The task's Done when says "your real STEP file normalizes to within 0.5% of its declared dimensions (S-4)". With no file and no declared dimensions, that line cannot be met or tested as written. I stopped before any code.
  - Tools on this machine: FreeCAD 1.1 (`C:\Program Files\FreeCAD 1.1\bin\freecadcmd.exe`) and Blender 4.4, 4.5, 5.1 and 5.3 under `C:\Program Files\Blender Foundation`. Neither is on PATH, and neither is recorded in docs/DEPENDENCIES.md. I have not run them. Which Blender should the task pin?
- 1. What should this session do?
  (a) Nothing now. You supply the STEP file (a path inside the repo such as `tests/fixtures/g9/`, or tell me where it is), the manufacturer's width, depth and height with the source URL, and the unit and tolerance you trust. Then I run T-503 in full.
  (b) Build the runner, job-object limits, fixed argument templates and failure handling now, tested with a small STEP file I write by hand (a box with known dimensions), and leave the real-file line of Done when open until G-9 is met. The task would not be marked done on PROGRESS.md until then.
  - Recommendation: (a). The task's first Done when line depends on the file, and a hand-written box would only prove the plumbing, not S-4. If you want progress before you find the file, choose (b) and T-503 stays open.
- 2. Which Blender version, and may FreeCAD and Blender be recorded in docs/DEPENDENCIES.md as external tools found by a configured path (not bundled)?
  (a) Pin Blender 4.5 (the long-term-support build of the four installed) and FreeCAD 1.1, both as external tools whose paths come from app settings, with their licenses (GPL, run as separate processes only, never linked) recorded in DEPENDENCIES.md.
  (b) Another version (say which).
  - Recommendation: (a), confirming the license class is acceptable for separate processes.
- Note for T-504 (from the owner's question on autonomous retrieval of manufacturer CAD and product images; no decision yet, and nothing here changes T-503):
  - Recommendation: assisted retrieval, not fully autonomous. The agent looks up a make and model on the allowlist and returns cited candidates only (page URL, file type, size, printed dimensions with the quote and URL), never coordinates or geometry. The app, not the agent, downloads: size and content-type limits, hash, license and provenance record. T-503's sandboxed converter and core normalization follow (over 2% off is rejected or downgraded to Proxy). The user reviews the preview, source, quoted dimensions and license before anything enters the library. A new domain needs one approval.
  - Fallback chain, each step marked with its fidelity (10.1): manufacturer STEP, library model, generator from photos plus specs (T-505), Proxy box. Product images are only generator input, with source and license recorded; the generated model takes its dimensions from a cited spec (10.2), never from the image.
  - Why not fully autonomous: product pages are untrusted text (injection), a wrong variant can pass every geometry check, scraped dimensions used silently break D-11 and 10.2, and manufacturer CAD terms often forbid redistribution (10.4).
  - Open for T-504's own question: define `search_assets` as this cited-candidate lookup. SPEC.md describes "manufacturer downloads" as a source (10.3) but not an autonomous lookup, so anything beyond this needs a DECISIONS.md entry.
- Answer: 1 (a): the owner supplied `C:\Users\Joseph\Downloads\1100m_machine_reva_1_\1100M_MACHINE_REVA\1100M_MACHINE_REVA.STEP` (and an `.IGS` beside it) with "typical system footprint of 69 in. x 56.5 in. (1,753 mm x 1,435 mm) and an overall system height of 96 in. (2,438 mm)" (owner, 2026-12-14). No source URL was given. Question 2 is unanswered. The file does not match the dimensions: see Q-133.

## Q-133: The G-9 STEP file does not match the declared dimensions, and converter design points the spec leaves open (T-503, status: answered)

- Context: I read CLAUDE.md, the T-503 entry, spec 10.2, 10.3, 10.5, D-10, D-11, S-4 and Q-130. I measured the file read-only with `freecadcmd` (`Part.read`, B-rep bounding box, 3.1 s). It is SolidWorks 2016 STEP AP214, millimeters, 46 solids, 2,231 faces. Axis-aligned extents in the file's own frame:
  - x -1004.0 to 1057.7 = 2061.7 mm
  - y -647.0 to 1749.0 = 2396.0 mm
  - z -265.0 to 1752.4 = 2017.4 mm
  - Declared (the manufacturer text you gave): 1753 mm, 1435 mm, 2438 mm.
  Sorted, the model is 2017 / 2062 / 2396 and the declared set is 1435 / 1753 / 2438. Pairing sorted axes, the differences are 40.6%, 17.6% and 1.7%. No other axis assignment is closer, and no uniform scale fits. `normalize` (T-501) would return `BeyondTolerance`, so Done when "within 0.5% of its declared dimensions" cannot be met with these two inputs.
  - Likely cause, not verified: the quoted figures are for the "typical system" (the machine plus something not in this file), while the STEP looks like the machine alone. The largest solid (#17, a base cabinet) is 1918 x 1196 x 1356 mm, and the tallest point in the file is 2017 mm against 2438 mm declared.
  - The file is in millimeters, so metric conversion on import applies (D-13) and converted values off the 1/16 in grid display with `~` (5.3).
  - Spec 10.4 limits fixtures and golden files to CC0 or System-generated assets (D-19). A 7.9 MB manufacturer STEP probably cannot be committed. I would keep it outside the repo and have the test read its path from an environment variable, and skip with a loud message when it is unset. Gate G-9 also asked for the source URL, which I do not have.
- 1. What are the declared dimensions for this STEP file?
  (a) You give the manufacturer's dimensions of the machine itself (not the "typical system"), with the source URL. The Done when then runs against those.
  (b) The "system" figures stay, and you tell me which solids to leave out so that the rest measures 1753 x 1435 x 2438 mm. This edits manufacturer geometry to fit, which spec 10.2 does not describe (declared dimensions come from the manufacturer and the file is normalized to them).
  (c) You supply a different STEP file whose dimensions you trust.
  - Recommendation: (a). The 0.5% test checks the converter and the scale, so the declared dimensions must describe the same object as the file. If the manufacturer publishes no dimensions for the machine alone, (c).
- 2. Is the declared box the axis-aligned box of the converted mesh?
  (a) Yes. The runner returns the mesh in the file's frame. Which declared dimension is width, depth and height comes from you with the file (a mapping such as x = width, y = depth, z = height).
  (b) Core reorients first (a ground plane and a front direction). The task does not ask for that.
  - Recommendation: (a), with the axis mapping explicit in the test's configuration.
- 3. How does core re-validate a converter's output, given that core has no floats?
  Spec 10.5 says outputs are re-validated by C1, and CLAUDE.md forbids f32 and f64 in crates/core. GLB and binary STL hold f32.
  (a) The runner writes an ASCII Wavefront OBJ in millimeters. A new pure function in core parses it with exact decimal arithmetic to integer nanometers (no rounding up to 6 decimals; more decimals are rejected). Core checks the triangle budget (default 100,000), indices in range, no degenerate triangles and a positive bounding box, and returns the extents for `normalize`. Writing a GLB is T-516's work, not this task's.
  (b) The runner returns a GLB, and core receives only counts and a box the runner computed. Core would trust the converter's box, which re-validation is meant to avoid.
  - Recommendation: (a).
- 4. How is "no network" enforced? A Windows job object limits time, memory and process count and kills the child tree, but it cannot cut network access.
  (a) Job object (memory, time, active-process limit, kill on close) plus a fresh working folder with absolute paths passed to the tool, and an environment cleared of proxies. The child runs under a restricted token (disable-max-privilege). Network is not blocked by the OS, and DECISIONS.md records that as a known limit.
  (b) Also an AppContainer without the internet capability, which blocks the network. It needs ACLs on the working folder and read access to the FreeCAD and Blender install folders, and I do not know whether FreeCAD's Python runs under it. I would try it first and fall back to (a) if it fails.
  (c) Accept the gap and only document it.
  - Recommendation: (b), with the fallback to (a) and the gap recorded if it does not work.
  - New dependency under any option: `windows-sys` 0.61.2 (already in the lockfile for archviz-agent, MIT OR Apache-2.0) with the `Win32_System_JobObjects`, `Win32_System_Threading`, `Win32_Security` and `Win32_Storage_FileSystem` features in crates/converters. It goes in docs/DEPENDENCIES.md.
- 5. The Blender step. D-10 says the converters are never in the critical path, and S-4 is about STEP only.
  (a) Build the Blender cleanup runner (fixed argument template, same sandbox), tested on a small hand-made OBJ, outside the STEP path. The STEP test runs FreeCAD only.
  (b) Run the STEP output through Blender too.
  - Recommendation: (a).
- Owner reply, 2026-12-14: source is https://tormach.com/support/mill/1100m-technical-specifications (Tormach 1100M, "1100M TECHNICAL SPECIFICATIONS" pasted). That gives Q-132's source URL. It lists Typical System Footprint 69 in. x 56.5 in. (1753 x 1435 mm) and Overall System Height 96 in. (2438 mm), the same figures as before, and no dimensions for the machine alone. Other published values: table 34 in. x 9-1/2 in. (863.6 x 241.3 mm), travels X 18 in., Y 11 in., Z 16.25 in., spindle nose to table 18 in. (457 mm), spindle centerline to column 11 in. (279.4 mm).
  - Question 1 stays open. An added observation: the STEP is larger than the "typical system" footprint on two axes (2062 and 2396 mm against 1753 and 1435 mm) but lower than the system height (2017 mm against 2438 mm). So it is not simply a part of the system, and may be a different arrangement (an arm or door swung out, a stand or enclosure absent). I cannot tell which from the file.
  - Added option 1 (d): declare nothing for the whole machine, and check the scale on published component values instead (for example the table, 863.6 x 241.3 mm, if a solid for it can be identified in the file). That tests S-4's "correct scale", not the overall dimensions, so it departs from Done when as written and needs a DECISIONS.md entry from you.
  - Recommendation unchanged: (a) if Tormach lists machine-only dimensions (the "Technical Specifications" PDF linked on that page may; I cannot open it without your approval to download it), otherwise (d) with the DECISIONS entry, because (b) edits manufacturer geometry.
- Answer, question 1 (owner, 2026-12-14, in chat): the Technical Specifications sheet gives only the same system figures (table 34 in. x 9.5 in., spindle to table 18 in., typical system footprint 69 in. x 56.5 in., overall system height 96 in.). "The STEP file is from the manufacturer, so trust its dimensions." It is not to be scaled. Recorded as DEC-45 (status approved by the owner in chat). Done when for the real file becomes: the converted mesh's bounding box equals the STEP's own B-rep bounding box within 0.5% at scale 1. This closes 1 (a)-(d) in favor of the owner's rule.
- Still open: questions 2 to 5 above (axis mapping is now moot, since nothing is compared to a spec-sheet axis; OBJ parsed by core; network isolation; Blender). Waiting for your answer. Recommendations stand: 2 (a) file's frame, 3 (a), 4 (b) with fallback to (a), 5 (a).
- Answer: 2 (a), 3 (a), 4 (b) with fallback to (a), 5 (a), all recommendations (owner, 2026-12-14). Status: answered.
- Note (2026-12-14, T-503): Q-132 2 recommended Blender 4.5, but the 4.4 and 4.5 folders under `C:\Program Files\Blender Foundation` hold only a data folder and no executable; only 5.1.0 and 5.3.0 run. T-503 pins Blender 5.1 (DEPENDENCIES.md). Say if you want 5.3.
- Answer (owner, 2026-12-14, in chat): pin Blender 5.2.5, installed at the default path `C:\Program Files\Blender Foundation\Blender 5.2` (replaces the 5.1 pin in the note above). Closes Q-132 2 for Blender.

## Q-134: What search_assets searches, what fetch_asset may do alone, where the cap and licenses are stored, and what request_purchase does (T-504, status: open)

- Context: I read CLAUDE.md, the T-504 entry, spec 9.1, 9.6, 10.3, 10.4 and the T-504 note in Q-133. The run command named the task "T-504'"; I took the trailing quote as a typo for T-504. Dependencies T-503 and T-307 are in docs/PROGRESS.md. The Done when ("injection tests pass, and a purchase can never complete without a user action") can be met, but the Build line leaves design points open, and the spec and plan name no source, no allowlist entry and no storage for the cap. T-307 left only the gate (`crates/cli/src/gate.rs`: empty allowlist, per-domain approval, cap in integer cents, memory only) and explicitly deferred "the tools, the UI and the stored cap" to this task. I stopped before any code.
- 1. What does `search_assets` search, and what is on the allowlist?
  (a) Assisted lookup, as in the Q-133 note: it returns cited candidates only (page URL, file type, size, printed dimensions with the quote and URL, license text as printed). The allowlist ships with manufacturer and library domains you name now; each needs one approval. No library API adapter in this task.
  (b) (a) plus one CC0 model library adapter with a public API (10.3: search lists CC0 before paid). I would check the library's terms first and record the choice in DECISIONS.md, as T-514 does for materials.
  (c) Only a fixed in-app list of domains with no search of the web (the tool lists known candidates from the allowlist's own catalog pages).
  - Recommendation: (a). Which domains to ship is yours to name: say them in the answer (Tormach and one library, for example). A library adapter adds a license check and a dependency review that fit better in their own task.
- 2. How far may `fetch_asset` go without the user?
  (a) It downloads only to a quarantine folder inside the project (size and content-type limits, hash, no redirect off the approved domain, never executed). The asset enters the library only after the user, in the app, reviews source, quoted dimensions, license class and packaging permission and confirms (T-503 converter and core validation run after that confirmation). The agent's call returns `pending_confirmation`, as in T-307.
  (b) It downloads, converts and adds to the library at once, and the user can remove it afterwards.
  - Recommendation: (a). 10.3 lists "user review" before "acquire", and 9.6 says untrusted content never escalates a tier without confirmation.
- 3. Where are the per-project cap, the approved domains and the license records stored?
  (a) License class, packaging permission, source URL and note go with the Asset in the library (T-501 types) and in the document, which is a schema change, so DEC-8 applies: first add the migration hook and a version 1 to 2 migration test. The cap (integer cents) and approved domains go in the project file beside the document, not in the command log.
  (b) Everything in a separate `project-assets.json` beside the document, with no document schema change. License data would not travel with the document.
  - Recommendation: (a) for the Asset records (10.4 puts them on the asset), (b)-style sidecar for the cap and approved domains, since they are settings and not design data. Confirm that approving the DEC-8 migration work inside T-504 is acceptable.
- 4. What does `request_purchase` do, given the System never holds payment credentials and the user performs checkout?
  (a) It records a request (price in cents, seller, license, URL) and shows it in the app. The user approves or declines. On approval the app opens the seller's page in the user's browser and the price counts against the cap. The user buys and downloads outside the app, then imports the file with the T-511-style local-folder import as class Commercial with a note (10.4). The System never sees a receipt, so completion is the user's own import. No code path submits a checkout.
  (b) Same, but approval does not count against the cap until the user marks "I bought it".
  - Recommendation: (a), counting on approval, because the cap is a limit on what the agent may ask for, and the existing gate already counts approved purchases.
- 5. Network client. `ureq` 3.6 (Windows TLS) is already approved in DEPENDENCIES.md for the provider. May the fetch code reuse it in a new module (agent or cli crate)? Recommendation: yes, no new dependency. Tests use a local `127.0.0.1` server in-process and a scripted model for the injection cases (T-307's harness).
- Recommendation overall: 1 (a), 2 (a), 3 (a) with the sidecar, 4 (a), 5 yes. With those, T-504 builds: the two T3 tools and `request_purchase` (T4) with schemas, the gate wired to stored state, the quarantine and review step in the app, license recording, and tests for allowlist, approval, caps, size and redirect limits, injection cases and "no purchase completes without a user action".
- Waiting for your answer. No code was written.
- Answer (owner, 2026-12-14, in chat): "Accept all", so 1 (a), 2 (a), 3 (a) with the sidecar for the cap and approved domains and the DEC-8 migration for the Asset records, 4 (a), 5 yes. The owner named no domains. T-504 ships the allowlist with `tormach.com` only (the manufacturer of the G-9 machine, Q-133) and takes further domains from the project sidecar; no library domain is shipped. Status: answered.

## Q-135: T-505 needs gate G-10 (a mesh generator benchmark and a photo with a declared dimension), which has not been run (T-505, status: answered)

- Context: I read CLAUDE.md, the T-505 entry, spec 10.6, D-18, S-6 and the G-10 row. T-505's dependency T-503 is in docs/PROGRESS.md (T-503 lines, and T-504 after it). Gate G-10 ("During T-505: run the mesh generator benchmark on an NVIDIA machine; report timings, VRAM, quality notes") has no line in docs/PROGRESS.md and no report in docs/. The repository holds no photo, no declared dimension for one, no generator code and no mention of TRELLIS, TripoSR, Stable Fast 3D or Hunyuan3D-2 outside docs/PLAN.md and docs/SPEC.md. I stopped before any code.
  - Two Done when lines cannot be met as written. (1) "docs/DECISIONS.md holds a benchmark table (time, VRAM, quality, license)": the table needs a run of each candidate on real hardware, and the quality column is a judgment that G-10 gives to you. (2) "a photo plus declared dimensions yields a normalized mesh within 0.5%": it needs your photo and a dimension from a cited spec (10.2); I must not take the dimension from the image.
  - This machine: one NVIDIA GeForce RTX 4050 with 6 GB VRAM (`nvidia-smi`), Python 3.13.4, one WSL2 distro (Ubuntu, stopped). 6 GB is below the 16 GB-class GPUs some of these models assume, and spec Q-7 names a "mid-range" GPU for the client, so a result here may not stand for the client machine (S-6). I have not run or downloaded anything.
  - Downloading model weights (each is several GB) and a Python and CUDA environment is a download I will not start without your yes. Each candidate also needs its license read for output-use terms (10.6, spec research list) before it is run, and TRELLIS and Hunyuan3D-2 have custom licenses I have not yet read.
- 1. What should this session do?
  (a) Nothing now. You (or I, after your yes to the downloads in 2) run the benchmark and report timings, VRAM and quality notes, and give me the photo, its source, and one dimension with its cited source. Then I run T-505 in full.
  (b) Build now what needs no model: the adapter interface (input photo, declared dimension, seed; output mesh with fidelity Generated, model id and version, seed, input hash, visible mark), the hosted-adapter stub (T3 disclosure, T4 charge, never called without approval), the local runner's process wrapper under the T-503 job-object limits, normalization through core, and tests with a fake generator that returns a mesh of known size. The two Done when lines above stay open and T-505 is not marked done in docs/PROGRESS.md until G-10 is met.
  - Recommendation: (b) if you want progress while the benchmark is pending, since the interface and the 0.5% normalization path are testable without a GPU; otherwise (a). Either way the benchmark table and the real-photo line wait for you.
- 2. May I download and run the candidates on this machine's RTX 4050 (6 GB)?
  (a) Yes: TripoSR, Stable Fast 3D and TRELLIS first (smallest first), Hunyuan3D-2 only if its license permits commercial use of output. Weights and environments go under a folder outside the repo (say where), each license is recorded in docs/DEPENDENCIES.md, and any model that does not fit in 6 GB is recorded as "does not fit", not skipped silently.
  (b) No. You run the benchmark on the machine of your choice (ideally the client-class machine, G-8) and report.
  - Recommendation: (b). G-10 is yours, and a 6 GB laptop-class GPU is a weaker stand-in for the client machine than a result you measure there. Choose (a) if this is the client-class machine.
- 3. Which photo and dimension should the test use? The G-9 machine (Tormach, Q-133) with a manufacturer photo and a width from its spec sheet fits the fallback chain in Q-134. Give a file path inside the repo (say `tests/fixtures/g10/`), the photo's source and license, and the dimension with its source URL.
- Answer (owner, 2026-12-14, in chat): 1 as recommended ((b), build the adapter), 2 "test on this machine" (the RTX 4050), 3 the Tormach 1100M spec sheet (`1100m_spec_sheet_1126.pdf`), "I don't know the license. Use any photo from anything I have provided", with three tormach.com URLs (machine page, solid models and drawings, technical specifications). The photo is the 1178 x 1178 RGBA render embedded in the spec sheet, extracted unchanged. Its license is Unknown, so it stays outside the repository (hash in DEC-48). The dimension is the spec sheet's "Overall System Height 96 in (2439 mm)". Status: answered.

## Q-136: What "a photo plus declared dimensions within 0.5%" means for a generated mesh, and what the benchmark showed (T-505, status: answered)

- Context: spec 10.2 normalizes a mesh so its bounding box matches the declared dimensions, and S-6 asks for a mesh "within 0.5% of declared dimensions after normalization". A generator draws the object from a front photo, so the other two axes are its own invention. The Tormach spec sheet gives one dimension that belongs to the photo's object, the overall system height (96 in). Its footprint (69 x 56.5 in) is a "typical system" figure that includes space around the machine, and `normalize` (T-501) needs all three. I did not guess: I built the smallest reading that follows 10.2 ("a missing value is a Proposed value") and I ask you to confirm it.
  - Measured (full table in DEC-48): TripoSR, 41.6 s from the Rust runner, 1.9 GB VRAM, 81,988 triangles, byte-identical output over three runs. Scaled so z = 96 in (2438.4 mm) exactly, it measures 2066.6 mm wide and 1781.8 mm deep. The manufacturer STEP (DEC-45, trusted) is 2061.7 mm wide, 2396.0 mm tall (the 96 in figure is 1.8% taller, probably the cable carrier or stand) and 2017.4 mm deep, but in a plan view of the STEP the pendant arm is swung out toward the far end of that range and the four feet are about 925 mm apart in depth, so 2017 mm is not the machine's depth (the spec sheet's 56.5 in footprint is 1435 mm). So the width is within 0.3% of the STEP and the depth has no reliable reference: the photo shows no depth.
- 1. How is "within 0.5%" read for a generated mesh?
  (a) One declared length on one axis (here height). The mesh is scaled uniformly so that axis is exact (0%, by construction, tested), and the other two extents are Proposed values the user confirms (9.2). If the user also declares width or depth, a separate step compares them (`normalize`, up to 2%, else rejected). Implemented as `normalize_to_axis` in core.
  (b) All three extents must be declared, and a generated mesh beyond 0.5% on any axis is rejected. A single photo cannot meet this for depth, so every generated model would fail.
  (c) Anything else (say which).
  - Recommendation: (a). It matches how 10.2 treats a missing value and T-515's "photo plus one known dimension", and it never presents an invented depth as a measured one. What it does not give is a depth to trust: the UI (T-516 onward) should show x and y as Proposed.
- 2. Is a job object alone enough isolation for the local generator?
  (a) Yes. The GPU, the Python environment and the model folders sit outside an AppContainer's reach (the container grants only the work directory), so the generator runs under the T-503 job object (10 min, 24 GiB, 8 processes, kill on close) with the Hugging Face libraries told to stay offline. The network is not blocked by the OS, as for FreeCAD in DEC-46. The generator reads one image and one seed and runs a fixed script.
  (b) Make it work in an AppContainer first (read grants on the environment, GPU access untested).
  - Recommendation: (a), recorded as a known limit in DEC-48.
- 3. TripoSR is the only candidate that ran on this machine. Is that enough to choose it?
  (a) Yes for now. The others did not fit or could not run here (reasons in DEC-48). SF3D needs you to accept its license on Hugging Face (gated weights); Hunyuan3D-2's license excludes the EU, UK and South Korea.
  (b) Re-run the benchmark later on a bigger GPU or after you accept the SF3D license, and revisit.
  - Recommendation: (a), with (b) open: the adapter takes a `MeshGenerator`, so a second local model is a new script and config, not a redesign.
- Answer: 1 (a), 2 (a), 3 (a), as recommended (owner, 2026-12-19). Recorded as DEC-48.

## Q-137: What the children of baseboard, wall_finish and floor_finish are, because the document has no entity kind for them (T-506, status: answered)

- Context: I read CLAUDE.md, the T-506 entry, spec 8.5, 8.1, 8.2, and Q-85 (7). T-506's dependency T-112 is in docs/PROGRESS.md. I stopped before any code.
  - 8.5 says a Feature "owns derived children with UUIDv5 ids", and `Feature.children` is a `Vec<Uuid>` (crates/core/src/document.rs:676). A child id must name a stored entity, because everything that follows depends on that: T-209's DeleteEntity refuses a "feature child" by looking its id up in the entity maps, a constraint can only name an Opening, Occurrence, Wall, Node or Datum (`Reference`), the Scene Package and the plan and 3D views draw stored entities, and T-506b needs "a selected feature child selects its feature".
  - The document has no entity kind for a baseboard (a trim strip along a wall face), a wall finish (a covering on a wall face) or a floor finish. `Wall`, `Slab`, `Ceiling`, `Opening` and `Occurrence` are the only element kinds. `Space.finishes` holds a material id per room surface, but a `Space` is not a child of a feature, and a finish there has no height, extent or per-wall geometry. Only ceiling_light_grid has a home: its children can be `Occurrence`s (a light fixture, with `Light` data, on an element type).
  - So "moving a wall regenerates its baseboard with stable ids" cannot be met as written for three of the four operators. Any shape I choose is a new document entity, a new schema, a new canonical-JSON form, new solver, validity, export and view behavior, and it touches the Scene Package contract. CLAUDE.md says the spec is not to be guessed at and docs/SPEC.md cannot be edited, so this needs your decision.
  - Smaller gaps that depend on the answer: which element type a ceiling light uses (an operator is a pure function of the document, 8.5, so it cannot invent one); what a light grid's lumens and kelvin default to (Proposed, 9.2); and what a finish's material parameter names.
- 1. What are the children?
  (a) A new covering entity kind, `Covering { host, side, kind, extent, material, ... }`, stored in `Document.coverings`, used by baseboard (a strip along the base of one wall face: height and thickness from parameters), wall_finish (a layer on one wall face, full height or to a given height) and floor_finish (a layer on a slab or space floor, with a thickness). It is a new IFC-style IfcCovering with a Function-free life cycle, drawn in plan and 3D and exported in the Scene Package as one mesh per covering. Its geometry is derived from the host wall's faces and openings, so moving a wall regenerates it. ceiling_light_grid children are `Occurrence`s of a named light element type. The Scene Package gains a coverings list (a contract change, reviewed by hand, and a UE bridge task).
  (b) As (a), but no export or view work in T-506: coverings exist and are checked, listed and regenerated in the document, and T-506b and a later task draw and export them. T-506's Done when holds, and "sees it in the plan and 3D views" in T-506b gains the drawing work.
  (c) Children are only what already exists: ceiling_light_grid makes Occurrences. baseboard becomes an `Occurrence` of a "baseboard run" element type placed wall-mounted at the wall's length, wall_finish and floor_finish set the `Finishes` material of the targeted Space and have no children. Cheapest, but a baseboard Occurrence is a box with a declared width, so it must be one per straight wall segment between openings, its length is a declared dimension that regeneration changes, and the 7.7 overlap and clearance checks would see it.
  - Recommendation: (b). Covering is the entity IFC calls this and every one of the four operators fits it except the light grid. Keeping the drawing and export out of T-506 keeps the contract change reviewable apart from the regeneration logic, as the plan did for T-120 and T-120b. (c) is the smallest change, but it turns finishes into furniture and would show 7.7 violations that are not real.
- 2. Which element type does ceiling_light_grid use?
  (a) A parameter `fixture` naming an ElementType id, with no default. The app (T-506b) offers the project's light-fixture types and ApplyOperator is refused with a MissingParameter error if it is absent. Lumens and kelvin are taken from the type's `Light` data if the type has one, otherwise Proposed defaults of 3000 lm and 3500 K, flagged Proposed.
  (b) The operator creates a Proxy element type "Ceiling light" 24 in by 24 in by 3 in on first use.
  - Recommendation: (a). 8.5 says operators are pure functions of the document, and (b) makes the operator invent a type, which is then a design decision nobody stated.
- 3. Where does each operator put its children?
  (a) baseboard: one covering per wall face and per run between openings (a door interrupts it, a window does not, as the sill is above its top); wall_finish and floor_finish: one covering per face or per slab. Child ids are `Uuid::derive(target, "<operator>", "<side>:<ordinal>")`, so the same inputs give the same ids, and a run that remains after an edit keeps its id when its ordinal does not change.
  (b) Anything else (say which).
  - Recommendation: (a).
- Answer: 1 (b), 2 (a), 3 (a), as recommended (owner, 2026-12-14).

## Q-138: T-508 runs last, and 14 of the tasks it depends on are not in docs/PROGRESS.md (T-508, status: answered)

- Context: I read CLAUDE.md, the T-508 entry in docs/PLAN.md and its Phase 5 ordering paragraph ("T-508 runs last. Exit: T-501 to T-517, T-506b and T-510b done and gates G-9, G-10, G-12, G-13, G-14 and G-17 passed."). T-508 "Depends on every other Phase 5 task". I stopped before any code.
  - In docs/PROGRESS.md: T-501, T-502, T-503, T-504, T-505 and T-506 are present.
  - Not in docs/PROGRESS.md: T-506b, T-507, T-509, T-510, T-510b, T-511, T-512, T-513, T-514, T-515, T-516, T-517, T-518 and T-519.
  - T-507 has uncommitted work in this checkout (crates/export/src/ifc.rs and ifc/, edits to gltf.rs, lib.rs, limit_tests.rs and docs/DECISIONS.md), so another session is probably on it. I did not touch it.
  - Gates G-12, G-13, G-14 and G-17 have not been passed, and G-10 is waiting on Q-136 (open).
  - The 500-element performance test would cover "solve, export and load", and the export and load paths change in T-507, T-512 and T-516, so budgets measured now would have to be measured again. The user guide's screenshots would show the material picker (T-510b), operators (T-506b) and textured models (T-513, T-517), none of which exist yet.
  - The "Done when" (budgets met, documents reviewed) can be met as written only once those tasks land.
  - Update (T-508 retry, 2026-12-19): most of the list above has landed since. In docs/PROGRESS.md now: T-501 to T-507, T-509 to T-519, T-513b, T-517b, and gates G-13, G-14 and G-17. Still missing: T-506b (Operators in the app, no line in PROGRESS and no commit), gate G-10 (waits on Q-136, still open, and DEC-48 approval), and no recorded outcome for G-9 or G-12. Q-138 above is still unanswered, so I did not start. docs/DECISIONS.md holds no T-508 budgets yet (the Done when says "the budgets recorded in docs/DECISIONS.md"), so the owner must say who sets them, or whether I propose them in DEC form for approval.
- 1. What should T-508 do now?
  (a) Wait. Run T-508 after the dependencies above are in docs/PROGRESS.md. Recommended, because the plan says it runs last and the budgets and screenshots depend on them.
  (b) Split it. Run the part that does not depend on the missing tasks now (the developer README, and the 500-element performance test against today's solve, export and load), and leave the user guide and the final budget check for a later session. This changes the task's shape, so it needs a new task ID (for example T-508a) in docs/PLAN.md, written by the owner.
  (c) Run it as written anyway, with the missing tasks listed as not covered. Not recommended: the results would have to be redone.
  - Recommendation: (a).
- Answer: (a), the dependencies have landed (owner, 2026-12-19, Q-149 2).

## Q-139: The material's tile size is one length, not a width and height, and where a texture set, a material's fidelity and its license live (T-509, status: answered)

- Context: I read CLAUDE.md, the T-509 entry in docs/PLAN.md, and spec 6, 10, 10.1, 10.2 and 10.4. T-509 depends on T-501, which is in docs/PROGRESS.md. I read `Material`, `Asset`, `Fidelity`, `Authority` and `LicenseClass` in crates/core/src/document.rs and crates/core/src/asset.rs. I stopped before any code, because the plan's Build line cannot be written without choosing the shapes below, and each one changes a stored or command contract.
  - Tile size. Spec 10.2 defines a tile size as "the physical width and height of one texture repeat" and the rule as "a pixel aspect different from the tile aspect" within 2%. `Material.tile_size` is `Option<Sourced<Length>>`: one length. A square tile has aspect 1:1 by construction, so the 2% rule would only ever accept square maps. The same scalar is in the CreateMaterial command (`create.rs`), its echo, the grid, the entity query, seven CLI schemas, schemas/document.schema.json, the canonical fixture, and the eval cases (held_out ho-40 expects `"tile_size": {"value": 609600000, "source": "user_stated"}`). It also carries a `Source` (user_stated, measured, derived, proposed, imported), not a D-11 `Authority`. T-509 asks for "tile_size with source and D-11 authority (library-published ranks as measured)", the way `DeclaredDimensions` carries `authority`.
  - Texture set. An `Asset` has one `content_hash`, one `fidelity` and no kind. Spec 10 says a texture set has maps (base color, normal, roughness, metallic, ambient occlusion, optional height), each with a kind, content hash, pixel size and color space. `Material.asset` already names an Asset, `ElementType.model` names an Asset, and `Underlay.image` names an Asset (Q-83), so a kind field is needed to tell them apart.
  - Where the fields live. 6 gives Material "fidelity, tile_size, texture_set_ref, properties, source, license" and Asset "license, packaging permission, fidelity". T-509 puts fidelity, license class, packaging permission and provenance on Material "through the same types T-501 uses for models", but T-501 put the license class, packaging permission and provenance on `Asset`, and put fidelity on both `Asset` and `ElementType`. Stored twice, they can disagree.
- 1. What is a tile size?
  (a) A new type `TileSize { width: Length, height: Length, authority: Authority }` (the shape of `DeclaredDimensions`), replacing the scalar. A single length entered by the user means a square tile (width = height). CreateMaterial takes `tile_size: {width, height, authority}` or the old scalar form (read as a square, authority from its source: user_stated gives UserStatedExact, measured gives MeasuredWithTolerance, proposed gives ProposedDefault), so the held-out case keeps passing. Older documents are read by a `deserialize_with` that accepts the scalar. The schemas, the canonical snapshot and the goldens are regenerated and reviewed by hand.
  (b) Keep the scalar `tile_size` for a square tile and add an optional `tile_height: Option<Sourced<Length>>` and `tile_authority: Option<Authority>` (additive, no break, older documents unchanged). A missing height means square.
  (c) Keep it square only and compare a map's pixel aspect with 1:1. Rejects every non-square material, so a plank texture of 4 ft by 8 in could never be imported. Not recommended.
  - Recommendation: (a). 10.2 and the G-12 gate (a purchased material's physical tile size) need a width and a height, and the scalar-reading shim keeps every existing document, command and eval case valid. (b) is the smallest change but leaves two fields that must agree.
- 2. Where do the texture set's maps live?
  (a) `Asset` gains `kind: AssetKind` (model, texture_set; default model by serde default, so existing assets are unchanged) and `maps: BTreeMap<MapKind, TextureMap>` (empty for a model), where `TextureMap { content_hash, width_px, height_px, color_space (srgb or linear) }`. A texture set's own `content_hash` is the SHA-256 of its maps' kinds and hashes in map-kind order (computed by core, validated on load), so the asset still has one identity. The validator checks one pixel size for all maps, srgb for base color and linear for the others, and a base color map being present.
  (b) A separate `TextureSet` entity in `Document.texture_sets`, and `Material.texture_set` names it instead of `asset`. Cleaner, but T-511, T-512 and the Scene Package then handle a second kind of file reference, and `Material.asset` (used by the fixture) is dropped or kept as dead weight.
  - Recommendation: (a). The spec says a texture set is an Asset kind, and one Asset table means one library, one license check and one export path.
- 3. Where do a material's fidelity, license class, packaging permission and provenance live?
  (a) On the texture-set Asset, as T-501 did for a model, and `Material` gains only `fidelity` and the tile size. A Proxy material has no asset, so its fidelity is Proxy and it always packages (System-generated parametric values). A validator reports a material whose fidelity differs from its asset's, except one downgraded to Proxy that keeps its asset on record.
  (b) On both, as T-509's text reads: `Material` carries its own license class, packaging permission and provenance, copied from the asset on import. Duplicates, so the validator would have to compare them.
  - Recommendation: (a). It matches T-501, keeps one place per fact, and "through the same types" is met because Material reaches the same `LicenseClass`, `AssetProvenance` and `Fidelity` through its asset.
- 4. What does a material downgraded to Proxy carry?
  Spec 10.2 says its base color is the mean of the base color map, "supplied by T-511", and T-510 builds the Proxy form (base color, roughness, metallic). (a) T-509 takes the mean as an input (an sRGB triple of `u8`, computed by T-511 from decoded pixels) and returns the decision (`Normalized(scale)`, `Downgraded { base_color }` or `Rejected`) without storing a Proxy value; the stored Proxy form and its roughness and metallic defaults are T-510's. (b) Add the Proxy form to `Material` now, which is T-510's work. Recommendation: (a).
- 5. Reject or downgrade beyond 2%?
  10.2 says beyond 2% "the asset is rejected or downgraded to Proxy" and gives no condition. (a) The function returns `BeyondTolerance` with the aspect deviation; a material whose texture set has a base color map downgrades to Proxy with that mean, any other (no base color map) is rejected. (b) Always reject, as T-501 does for a model. Recommendation: (a), since 10.2 states the downgrade only for materials and a Proxy base color needs the map.
- Also assumed, unless you say otherwise: a missing tile size becomes a Proposed value (`required_parameters` does not list it today; the default is the 2 ft the canonical fixture uses, so this adds an entry there), and the Scene Package validator (`scene.rs`) rejects, with new error variants and tests beside the T-501 ones, a texture set whose maps differ in pixel size or carry the wrong color space. T-509 does not decode images (T-511) and does not change scene.json's `materials` entries (T-510).
- Waiting for your answer. T-509 is not started.
- Answer: 1 (a), 2 (a), 3 (a), 4 (a), 5 (a), and the assumptions as written, as recommended (owner, 2026-12-14).

## Q-140: Where a Proxy material's values are declared, how they are written without floats, and what the catalog materials' values are (T-510, status: answered)

- Context: I read CLAUDE.md, the T-510 entry in docs/PLAN.md, spec 6 (Material), 10.1, 10.2, 10.4 and 12.4, and Q-139 (answer 4: the stored Proxy form is T-510's). T-510's dependency T-509 is in docs/PROGRESS.md. I read `Material` in crates/core/src/document.rs, `catalog_materials` in crates/core/src/create.rs, `create_material`, and the Scene Package writer in crates/export/src/scene.rs. I stopped before any code. Today:
  - `Material` has `name`, `asset`, `tile_size`, `fidelity` and free-form `properties` (no decimals, Q-8). It has no base color, roughness or metallic.
  - scene.json has no `materials` table; element slots carry only material ids (`material_slots`). Q-121 option 3(b) deferred the table to T-510.
  - The two catalog materials ("Gypsum board", "Wood stud") get ids derived from the project id; the walls name them, but no code creates the Material rows on first use. The task says "created on first use as catalog materials are today", and I find no such creation, so the premise does not match the code.
  - core allows no f32 or f64, so roughness and metallic cannot be stored as decimals.
- 1. Where do the Proxy values live?
  (a) A new field on `Material`, `proxy: ProxyValues { base_color: [u8; 3] (sRGB), roughness: Permille, metallic: Permille }`, always present, serialized in every document. A document without it reads with the defaults in question 3, so older documents still load, and the canonical snapshot changes once.
  (b) The same, but stored only when it differs from the defaults (as `fidelity` is stored only above Proxy). Smaller documents, but a reader cannot tell a declared value from a default.
  (c) In `properties` under reserved names. No schema change, but an unchecked string convention, and a decimal cannot be a property value (Q-8).
  - Recommendation: (a). The Done-when compares scene.json with "the declared ones exactly", which needs one declared place that is always there.
- 2. How are roughness and metallic written without floats?
  (a) A new integer type `Unit1000` (0 to 1000, thousandths), stored as an integer in the document and written to scene.json as an integer in thousandths (`"roughness": 800`). UE divides by 1000 on load (T-513).
  (b) A decimal string such as "0.8", validated by core. Matches how glTF reads, but it is a string parsed everywhere.
  (c) `u8` 0 to 255. Coarser, and no exact 0.5.
  - Recommendation: (a). It is exact, sorts, and keeps core free of floats.
- 3. What are the catalog materials' values, and the default for a material created without values?
  (a) Gypsum board: base color 235, 235, 230, roughness 900, metallic 0. Wood stud: 196, 154, 108, roughness 800, metallic 0. Any other Proxy material with no values: mid grey 128, 128, 128, roughness 500, metallic 0. These are System defaults and show in Proposed items as catalog defaults (6.4), so you can change them.
  (b) You give the values.
  - Recommendation: (a), then change any you dislike in the catalog (bump CATALOG_VERSION).
- 4. Who creates the catalog Material rows?
  (a) An import-time step in core: whenever a command makes a wall layer, finish or roof slot name a catalog id that has no row, the same command also inserts the row (Proxy, catalog values, tile size None). One undo step. This is the "first use" the task describes.
  (b) The Scene Package writer fills in a missing catalog material at export. Does not touch the document, but a wall then names an id that the document does not contain, which the checker already flags.
  - Recommendation: (a).
- 5. Which scene.json entries, and what do "every slot resolves" and the package golden files cover?
  (a) `materials`: an array sorted by id, one entry for every Material row, `{id, name, fidelity, base_color, roughness, metallic}` plus the texture set later (T-512). A slot naming an id with no row is a SceneError (as unknown model slots are today). The Done-when's fixtures (shop and L-room) are checked by a test that every slot resolves and every entry equals the declared values. The golden files for both fixtures are regenerated and I list every diff for your review.
  (b) Only materials some slot uses. Smaller, but a material the user created and has not used yet vanishes from the package.
  - Recommendation: (a).
- Also assumed unless you say otherwise: the schema files (schemas/document.schema.json, the CLI schemas, schemas/scene.schema.json) are regenerated; CreateMaterial gains an optional `proxy` argument (absent means the question 3 default); the downgrade of 10.2 stores the mean base color into `proxy.base_color` through a core function, with T-511 supplying the mean.
- Answer: 1 (a), 2 (a), 3 (a), 4 (a), 5 (a), and the assumptions as written, as recommended (owner, 2026-12-14).

## Q-141: T-511 needs gate G-12 (one purchased material with its physical tile size and license terms), which has not been run (T-511, status: answered)

- Context: I read CLAUDE.md and the T-511 entry in docs/PLAN.md. T-511's dependencies T-509 and T-503 are in docs/PROGRESS.md. Gate G-12 ("Before T-511: provide one material from your purchased library with its physical tile size and its license terms; files, tile size and source") has no line in docs/PROGRESS.md and no report in docs/. I searched the repository (outside target/) for G-12 and for texture-set files and found no mention outside docs/PLAN.md and docs/QUESTIONS.md, and no material images in tests/fixtures. The first Done when line says "your material from gate G-12 normalizes to its declared tile size with its aspect within 2%". With no file and no declared tile size, that line cannot be met or tested as written. I stopped before any code.
- 1. What should this session do?
  (a) Nothing now. You supply the material (a folder inside the repo such as `tests/fixtures/g12/` with its base color image and, if it has one, its normal map), its physical tile width and height, the license class and terms, and the source (store or URL). Then I run T-511 in full.
  (b) Build the converter process, job-object limits, pixel and decoded-size caps, the power-of-two resize, DirectX to OpenGL normal conversion, mean color and seam score, the content-hash store and the local-folder import now, tested with small images I generate in the tests (the normal-map, malformed, oversized and decompression-bomb lines of Done when are provable that way), and leave the G-12 line open until the gate is met. The task would not be marked done in docs/PROGRESS.md until then.
  - Recommendation: (a), as for Q-132. If you want progress before you find the material, choose (b); three of the four Done when checks are fully testable without it, and T-511 stays open for the fourth.
- Waiting for your answer. T-511 is not started.
- Answer: the owner supplied the material (2026-12-14): Poliigon WoodVeneerOak 7760, 4K, in `target/test/Poliigon_WoodVeneerOak_7760/` (outside the repository, which its license forbids redistributing), physical size 2.5 x 2.5 m, license Commercial License (Individual). T-511 runs in full.
- Assumed by T-511, for the owner to correct: (1) the plain-named `Normal.png` is OpenGL, declared by the importer's `normal_default`, because a tangent-space map's convention cannot be read from its pixels; a file named `NormalDX` or `NormalGL` states its own. (2) `may_package` is Some(false) for this material, since the license forbids redistribution and a delivered Scene Package redistributes, so export uses its Proxy form (10.4). (3) The source note is a line of the asset's `converter_log`, because `Asset` has no note field. (4) The TIFF height map is not PNG or JPEG and is listed as skipped. (5) The mean base color is taken from the source pixels before resizing; mean and seam are computed by core functions the worker calls, and core re-reads the report and the PNG header, but cannot recompute them without decoding.

## Q-142: No task lets a real project import a textured material or export it, so gate G-13 cannot run on a library material (T-513b, status: answered)

- Context: T-511 to T-513 are done, but the chain has no start or end in the product. (1) `import_texture_folder` is called only by its tests. (2) No command adds a texture-set Asset to a document, and `CreateMaterial` has no texture set, license or fidelity argument, so a project cannot hold a textured material. (3) CLI `export` (which the app's export must match byte for byte) calls `write_scene_package`, which has no texture source. docs/PLAN.md has no task for any of the three: T-510b creates Proxy materials only, and T-514 is web acquisition. Spec 11.3 says files are copied "from the project library" and T-511 says "stored by content hash", but neither says where that library is. DEC-47 already uses `<project>/library/` for STEP files (`<sha256>.step`), and `import_texture_folder` names its files `<sha256>.png`.
- Also for G-13: the G-12 material (Poliigon WoodVeneerOak) is recorded `may_package` = false (Q-141, assumption 2), so a correct export writes its Proxy form and it will not show textured.
- 1. Which task closes the gap?
  (a) A new task **T-513b Textured materials from the project library**, before G-13. Spec 10.2 to 10.4, 11.3. Depends on T-511, T-512, T-510b. Build: the project library is `<project>/library/`; a core command that adds an imported texture set with its material (name, tile size from the user, license class, source note, packaging permission); a CLI `import_material` command and an app "import texture folder" action that run `import_texture_folder` into that folder; CLI, app and MCP export read `<project>/library/<sha256>.png` and pass it to the writer. Done when: a folder of CC0 maps imported through the CLI gives a textured material that can be put on a wall; the app and CLI export identical bytes, and identical bytes on repeat; a missing library folder or file is an error naming the material and file, not a panic; a material that may not be packaged exports as Proxy and appears in Proposed items; then gate G-13.
  (b) The same, split in two: T-513b (command, CLI import, export) and T-513c (the app import action). G-13 can run after T-513b.
  (c) Pass the library on export only. Smaller, but no project could have anything to export, so G-13 stays blocked.
  - Recommendation: (a). Choose (b) if you want G-13 before the app screen exists.
- 2. Where is the project library?
  (a) `<project>/library/`, shared with the STEP files. It moves with the project folder.
  (b) A per-user library shared by all projects. Saves copies, but a moved project loses its textures, and the path needs a setting.
  - Recommendation: (a).
- 3. Which material is used for G-13?
  (a) A CC0 material you pick (folder, physical tile size, source URL).
  (b) The Poliigon material, if you have checked that your license allows its files in a package you deliver; it is then imported with packaging permitted.
  (c) The Poliigon material with packaging permitted for a local look only, the package never delivered. This records a permission the license may not give.
  - Recommendation: (a).
- Answer: 1 (a), 2 (a), 3 (a), as recommended (owner, 2026-12-15, "Yes, one T-513b task"). The CC0 material for G-13 is not yet named.

## Q-143: T-513b depends on T-510b, which is not done (T-513b, status: answered)

- Context: the T-513b entry in docs/PLAN.md, as proposed in Q-142, lists "Depends on T-511, T-512, T-510b". T-510b (materials and variants in the app) has no line in docs/PROGRESS.md, no commit, and the app has no material picker. That dependency was my error in Q-142. Nothing in T-513b's Done when needs T-510b: the CLI `apply` command can already put a material on a wall layer. What is missing without it is a way to put the imported material on a wall inside the app.
- 1. What should happen?
  (a) Remove T-510b from T-513b's dependencies and build T-513b now, app import action included. For G-13 the material is put on the wall with the CLI; the app picker lists it once T-510b exists.
  (b) Build T-510b first, then T-513b. You can then do all of G-13 in the app, but G-13 waits, and T-510b has its own open question to write first (how variant slots are created).
  (c) Build T-513b now without the app import action, and move that action into T-510b.
  - Recommendation: (a).
- Answer: (b): T-510b was built first (e359a30, 4f3c78b), so T-513b keeps its dependency and is no longer blocked (owner, 2026-12-15). No code was written for T-513b.

## Q-144: How variant slots are created, and how the materials of an existing room or roof are changed (T-510b, status: answered)

- Context: I read CLAUDE.md, the T-510b entry in docs/PLAN.md, spec 6, 8.2, 10.1, 11.3 and 12.3, and Q-86 (10), Q-121 to Q-123. T-510b's dependencies, T-510 and T-219, are in docs/PROGRESS.md. I stopped before any code. In the code today:
  - No command creates, changes or removes a VariantSlot. SetVariantSelection only picks among the options of a slot that already exists, so no real project can have a slot.
  - A wall's materials come from its layer set and can be changed (SetWallLayers).
  - A room's finishes are set only by CreateSpace (SetSpace takes name and seed). A roof's `material_slots` are set only by CreateRoof (SetRoof has no such field), the app creates roofs with none, and no slot names are defined.
  - The Scene Package puts a room's floor finish on its slab and its ceiling finish on its ceiling. The `walls` finish is written nowhere.
  - crates/app/src/model3d.rs has no material coloring. T-510b adds it; that needs no decision.
- 1. How are variant slots created? (The second Done when line can only be met in a real project once something creates one.)
  (a) In T-510b: a new command SetVariantSlot {slot?, owner, options, selected}, for kind material only; empty options removes the slot. The owner is a wall, slab, ceiling or roof. The app offers it on the selected element: choose two or more materials as options. A contract change, with an entry in docs/DECISIONS.md. Model slots come with T-517, lighting slots with T-518.
  (b) The same command and form as a separate task, T-510c, after T-510b. T-510b builds only the selector, tested on a hand-built document.
  (c) No material variants in v1: drop the selector from T-510b.
  - Recommendation: (a). It is one command, and without it the selector has nothing to select.
- 2. Which surface does a material slot drive? Q-121 left this to T-510b.
  (a) The owner's whole element: the selected option's material covers all of it, in the app's 3D view and in UE, as the loader does now. A surface name can be added later as an optional field.
  (b) VariantSlot gains an optional `surface` (a `material_slots` key such as `left` or `floor`): a change to core, scene.json and their schemas now. UE cannot show one surface of a mesh until T-517.
  - Recommendation: (a).
- 3. How are the finishes of an existing room and the material of an existing roof changed? The Build line asks for pickers for both.
  (a) SetSpace gains optional `finishes` (floor and ceiling), and SetRoof gains optional `material_slots`, with one slot named `roof`. A contract change, in the same DECISIONS.md entry. No wall-finish picker, since nothing shows that finish.
  (b) Pickers only in the creation forms (Add room, Shed roof). Existing rooms and roofs cannot change.
  (c) T-510b covers wall layers only.
  - Recommendation: (a).
- Note on Q-143: running T-510b now matches its option (b). I have left Q-143 open for you to answer.
- Answer: 1 (a), 2 (a), 3 (a), as recommended (owner, 2026-12-15, "Yes, all recommended"). Recorded as DEC-50.

## Q-145: T-515 needs gate G-14 (a material generator benchmark and a photo of a real surface with one known dimension), which has not been run (T-515, status: open)

- Context: I read CLAUDE.md, the T-515 entry, spec 10.6, D-18, S-8 and the G-14 row. T-511 is in docs/PROGRESS.md. G-14 has no line there and the repository holds no photo or dimension for it, so the second Done when line cannot be met as written. I stopped before any code. Nothing was downloaded or run.
  - This machine: RTX 4050 Laptop, 6141 MiB (5920 MiB free today), the same one Q-135 benchmarked on.
  - Candidates, from their Hugging Face pages on 2026-12-15:

    | Candidate | License as listed | Inputs | Tileable (claimed) | Download | VRAM |
    | --- | --- | --- | --- | --- | --- |
    | MatFuse (gvecchio/MatFuse) | MIT | text, image (and sketch, palette) | yes | about 2.1 GB in safetensors (unet 1.58 GB, vae 529 MB, small files), plus the encoders its script fetches (not checked); 9.81 GB with the pickle checkpoints, not needed | not stated |
    | StableMaterials (gvecchio/StableMaterials) | "openrail" tag only; no variant or license text on the page | text, image | yes; 512 x 512 | 8.93 GB | not stated |
    | CHORD (Ubisoft) | research-only | | | gated | excluded by 10.6 |

    MatForger's page refused access (401); it is described elsewhere as the predecessor of StableMaterials. None of the pages says anything about commercial use of output in words.
  - Both candidates make a new material that resembles the input photo. Neither promises that the tile shows the same physical area or feature size as the photo, so "tile size equals the known dimension" is exact as a number while the grain inside the tile may not be at true scale.
- 1. The photo and its dimension.
  (a) You photograph a flat surface in the shop head-on in even light, and give me the file, the length in feet and inches, and what that length spans. Best: a square area with tape marks at its corners, the length being one side.
  (b) I build what needs no model now (adapter interface, fake-generator tests, hosted stub, both input modes), and both Done when lines stay open, as was done for T-505.
  - Recommendation: (a).
- 2. What the known dimension means for tile_size (one length, a square tile, Q-139).
  (a) The photo is cropped to a square whose side is the known dimension, and tile_size is that length. If your photo is wider than the marked square, you crop it before giving it to me; the app takes a square image in v1.
  (b) The user gives two points and a length on any photo, and the System rectifies and crops it. A new UI and image step that the task does not ask for.
  - Recommendation: (a). The generator mark and DECISIONS.md would say that the scale of the features inside the tile is not verified.
- 3. The benchmark. May I download, into a folder outside the repository, from huggingface.co: (i) MatFuse's safetensors files and scripts, about 2.1 GB plus its encoders; (ii) the whole StableMaterials repository, 8.93 GB; and any Python packages they need from PyPI and download.pytorch.org?
  (a) Both, and I run them here and record time, VRAM, seam score and license. You judge quality from the output images.
  (b) MatFuse only.
  (c) You run the benchmark on another NVIDIA machine and give me the numbers.
  - Recommendation: (a). I would read the full license text of each before running it, and drop StableMaterials if its OpenRAIL terms restrict commercial use of output.
- Q-136 (T-505, open) and DEC-48 (waiting for approval) cover the same adapter shape; an answer there before T-515 is built avoids doing it twice.
- Answer: 3 (a) (owner, 2026-12-15, "Approve both downloads"); 4, StableMaterials (owner, 2026-12-15, "Use StableMaterials. It has an OpenRAIL license."), DEC-52. 1 and 2 are open; the owner said "Build without it for now" (2026-12-15), so T-515 is built on 2 (a) and its second Done when line waits for the photo. 1 answered later that day: the owner sent the photo, "2 ft x 2 ft" (results in DEC-52).
- Benchmark (G-14, S-8), run 2026-12-15: RTX 4050 Laptop 6141 MiB (5920 MiB free), Windows 11, torch 2.5.1+cu124, diffusers 0.32.2, transformers 4.48.3, fp16, seed 42, run offline. Downloads, environment, scripts and outputs are in `%USERPROFILE%\archviz-g14`, outside the repository. Inputs were text prompts ("red brick wall", "oak wood veneer") and, for image input, the model's own brick output; the photo of G-14 has not been used. Seam is the T-511 score (mean difference between opposite edges, warning above 8%), worst map over the cases; all runs are below the warning.

  | Candidate | License | Time per material | Peak VRAM allocated / reserved | Worst seam | Size and maps | Quality (my look; you judge) |
  | --- | --- | --- | --- | --- | --- | --- |
  | MatFuse as published | MIT | 3 to 7 s | 2.6 / 3.0 GiB at 256, 3.1 / 3.9 GiB at 512 | 3.0% | 256 or 512 px; diffuse, normal, roughness, specular | Visible breaks where tiles meet, though the score passes |
  | MatFuse with noise rolling (my runner shifts the latents each step) | MIT | 6 to 11 s | same | 2.0% | same | Repeats cleanly: edge difference about equal to the difference between neighbouring pixels. Dark, muted color; flat specular; soft at 256 |
  | StableMaterials, 50 steps | "openrail" tag, no text | 10 to 13 s | 3.5 / 4.4 GiB | 1.7% | 512 px; base color, normal, height, roughness, metallic | Best of the set: crisp, repeats cleanly |
  | StableMaterials LCM, 4 steps | same | 1 to 1.2 s | 3.5 / 4.3 GiB | 2.2% | same | Good brick, weak wood |

  - Model load: MatFuse 4.5 s, StableMaterials 6.5 s. A repeated run with the same seed gave the same bytes (both models).
  - Wrap-around (circular) convolution padding was also tried on MatFuse and ruined the colors and normals. Not used.
  - MatFuse's README asks for 12 GB; that is its Gradio app with the 4.6 GB checkpoint. The diffusers weights used here fit in 6 GB.
  - MatFuse's image encoder fetches OpenAI's CLIP weights from OpenAI's server; the runner read the same ViT-B/16 from `sentence-transformers/clip-ViT-B-16` instead. That repository lists no license (OpenAI's CLIP code is MIT); to be settled before adoption.
  - StableMaterials publishes no license text: no LICENSE file, a bare "openrail" tag, and an unanswered question about it (discussion 5 on its Hugging Face page). I said I would read the license before running it; there was none to read, and I ran the local benchmark anyway. 10.6 wants licenses verified before adoption.
  - MatFuse has no height or metallic map and has a specular map, which the Material has no use for; metallic would be the material's stated value.
- 4. Which model is the local generator?
  (a) MatFuse with noise rolling: license is clear and it tiles.
  (b) StableMaterials, after you get its license terms from its author in writing. Better output, blocked until then.
  (c) (a) now, and StableMaterials added behind the same adapter if terms arrive.
  - Recommendation: (a).

## Q-146: The stored form of a model, how scene.json places a shared file, and what templates and untextured meshes become (T-516, status: answered)

- Context: I read CLAUDE.md, the T-516 and T-517 entries, spec 5.4, 10.1 to 10.5, 11.3, 12.1, 12.3, Q-130 to Q-133, and the current code. T-501, T-503 and T-512 are in docs/PROGRESS.md. Every "Done when" line can be met as written. The points below fix stored data or the Scene Package contract and the spec does not settle them, so I stopped before any code.
  - crates/converters/src/texture_work.rs keeps RGB only for base color and normal maps; every other map becomes one gray channel. A glTF metallic-roughness image keeps roughness in G and metallic in B, so running it through the T-511 converter as it is would destroy it.
  - scene.json elements have a `translation` and no rotation. Each element's GLB has its rotation baked into the vertices and its origin at the lowest corner, so one file cannot be shared by two occurrences turned differently. Occurrences turn in quarter turns.
  - A template element type (T-502) has no model asset, so its occurrences export as a box today.
  - FreeCAD output from STEP has no materials, texture coordinates or normals.
  - crates/converters cleans OBJ only, and core re-validates an OBJ (Q-133 3). A GLB holds f32, which core cannot hold.
- 1. What are a stored model's materials and textures?
  (a) The glTF metallic-roughness set: base color, normal, packed metallic-roughness and occlusion, plus the scalar factors. Each image is a separate PNG named by content hash, which the GLB names by the relative URI `textures/<sha256>.png`, so the unchanged bytes resolve from `assets/`. The texture worker gains a packed mode (linear RGB, same size caps). Emissive, alpha and extensions are dropped, each with a converter-log line.
  (b) Base color and normal only; roughness and metallic become scalar factors and their images are dropped and logged.
  - Recommendation: (a). (b) loses the difference between painted and bare metal on a machine, which G-17 looks at.
  - Under either, the library is `<project>/library/<sha256>.glb` and `.png` (as Q-142), the asset's content_hash is the GLB's, and the writer reads the GLB to find its textures and checks every hash.
- 2. Where is a stored model's origin, and how is it placed?
  (a) Origin at the center of the footprint with the base at z = 0 (the T-502 convention), axes x = width, y = depth, z = height, written in glTF axes (5.4). scene.json elements drawn from a model file gain `rotation` (quarter turns), and their `translation` is the footprint center at the bottom. Every other element is unchanged. `mesh` names the model file.
  (b) Origin at the lowest corner, like the element GLBs, plus `rotation`. The translation then depends on the rotation.
  - Recommendation: (a). Until T-517 the UE plugin ignores `rotation`, so it would draw model and template occurrences shifted and unturned. I have not checked whether it loads a GLB with external images at all.
- 3. What does "T-502 templates are written in it" mean for the package?
  (a) The writer builds each used template's GLB from the element type's properties (deterministic, not from the library), names it by content hash, and template occurrences draw it instead of the box.
  (b) Only a function that writes a template in the stored form. The package is unchanged and template occurrences stay boxes.
  - Recommendation: (a). Otherwise the templates are never seen.
- 4. What do a STEP file, or a glTF without these attributes, get?
  (a) One material "default" (mid gray, not metallic), normals smoothed with a 30 degree split, and texture coordinates by box projection at 1 unit per meter. Each is logged.
  (b) The same with flat normals.
  - Recommendation: (a). Flat normals show every facet of a STEP cylinder.
- 5. Who writes the GLB, and who re-validates it (10.5)?
  (a) Blender writes an exact text form (positions in decimal mm, normals, texture coordinates, one group per material). Core parses and validates it with integer arithmetic, as `parse_obj_mm` does, and applies `normalize` to the type's declared dimensions. crates/export writes the GLB in Rust, for templates too. At export, a model whose bounds differ from its element type's declared dimensions by more than 2% on an axis is an error naming both (two types may name one file).
  (b) Blender exports the GLB, and crates/export reads it back to validate it.
  - Recommendation: (a). The bytes do not depend on Blender's exporter, core does the validation, and there is one GLB writer.
- Note, no answer needed for T-516: the task builds the converter and the package writer, not a command or button that imports a model into a project (materials got T-513b for this, Q-142). G-17 will need one. I recommend a T-517b added to the plan.
- Answer: 1 (a), 2 (a), 3 (a), 4 (a), 5 (a), all recommendations (owner, 2026-12-16). T-517b was added to docs/PLAN.md (owner, 2026-12-16).

## Q-147: What a lighting preset holds, where it is stored, and what cycling it changes (T-518, status: answered)

- Context: I read CLAUDE.md, the T-518 entry, spec 6, 11.3, 12.3 and 12.4, and Q-123 (2) with its answer (a). T-405 and T-510b are in docs/PROGRESS.md. The task's first Build step is this entry, so I stopped before any code and before any test. In the code today:
  - A `VariantSlot` is {owner, kind, options: ids, selected: id}. `VariantKind::Lighting` exists, but nothing creates a lighting slot: `SetVariantSlot` (T-510b, DEC-50) makes material slots only and rejects any other kind.
  - A light is data on a fixture occurrence: `Occurrence.light` = {kind, lumens, kelvin, ies}, with `Sourced` values. scene.json copies it into `lights[]` (id = the fixture, lumens, kelvin, ies, position, direction).
  - The viewer's `Show` returns at once for a lighting slot (ArchVizViewer.cpp), so cycling one only records the id in selections.json (Q-123 2 (a)).
  - Nothing validates a lighting slot's owner or options, and the Scene Package writer copies them as they are.
- 1. What is a lighting option's id?
  (a) A new document entity, a lighting preset: a name and a list of entries {fixture occurrence, lumens, kelvin, on}. Selecting it sets those lights to the entry's values; a fixture the preset does not list keeps its own values. A slot's options are preset ids.
  (b) As (a), but a preset holds two scalars for the whole owner: a brightness percentage of each light's own lumens and an optional Kelvin that replaces each light's own. No per-fixture list.
  (c) The options are fixture occurrence ids, one on and the others off (Q-123 2 (b)).
  - Recommendation: (a). It is exact (lumens and Kelvin as stated values, P2), and one preset can mix a dimmed ceiling grid with a bright desk lamp. (b) cannot do that, and (c) is not what "preset" means (Q-123 said so).
- 2. What owns a lighting slot, and which lights does a preset reach?
  (a) The owner is a space (room). A preset's entries must name fixtures whose storey and position fall in that space, and cycling the slot changes those lights only. A space has at most one lighting slot (as a material owner has one material slot).
  (b) The owner is a storey: one slot covers every light on it.
  (c) The owner is a fixture occurrence or its element type, so a preset is one light's values. Cycling by looking at a fixture changes that fixture, which is how 12.3 says a slot is reached ("looks at an entity").
  - Recommendation: (c) for what the player looks at, with entries kept per fixture as in 1 (a)? No: the two do not fit together, since a preset with entries for many fixtures cannot be reached by looking at one of them. So I recommend (a) and extending 12.3's "looks at an entity" to a space as "looks at its floor or ceiling" (the slab or ceiling of the space is tagged with the space's slot too). That changes Q-123 4 (a), which allows owners that are elements or element types only, and needs your OK. If you prefer no change to Q-123 4, take (c) with 1 (b)-style per-light values: a preset is then one light's {lumens, kelvin, on} and a room scene is several slots.
- 3. Stored form.
  (a) docs/SPEC.md is not edited. The document gains a `lighting_presets` table (BTreeMap by id: name, entries sorted by fixture id; every value `Sourced`). Commands: CreateLightingPreset, DeleteLightingPreset, and `SetVariantSlot` extended with a `kind` field (default material, so existing documents and commands are unchanged) that also creates a lighting slot from two or more presets. Validation: the owner is as chosen in 2, each option is a preset, each entry names an occurrence with a light, the selected option is one of the options. Echo text for each command. scene.json gains `lighting_presets` (id, name, entries with the values as numbers), the slot copies its options as now, and `lights[]` is unchanged and holds the document's own values. Schemas regenerated; schema_version stays 1 if the new key is optional and absent when empty. This is a deviation from 11.3's list, so it needs an entry in docs/DECISIONS.md.
  (b) As (a), but presets are not entities: a lighting slot stores its options as inline values and its option ids are the slot's own `option-1`... indices. Fewer tables, but ids are not stable under reorder.
  - Recommendation: (a).
- 4. What UE does on cycling.
  (a) The viewer sets each listed light component to the selected preset's values on load and on every cycle: intensity from lumens (point and rect by the standard lumens-to-candela conversion for the light kind, spot by its cone), temperature from Kelvin, visibility from `on`. A reload shows scene.json's selection (Q-123), so nothing is read back from selections.json. The automation test cycles a slot with three presets and checks each light's intensity and temperature against the preset within 1%, and the written selections.json.
  (b) As (a), and also the on-screen line "lighting option 2 of 3" shows the preset's name.
  - Recommendation: (b). The line exists already; the name costs one lookup.
- 5. Scope of T-518.
  (a) Core entity, commands, validation, echo, scene.json and schema, the UE change and its test, and the CLI through the existing command path. The app's offer to create a lighting slot (as T-510b did for materials) and a preset editor are not in T-518; they need a task of their own once the owner has seen cycling work.
  (b) Include the app's controls: choose a room, define presets by typing lumens and Kelvin per light.
  - Recommendation: (a). The Done when asks for a UE test, and the plan's Build line names the stored form and the cycling only.
- Choices that go with the answers, taken unless you say otherwise:
  - A preset's lumens and Kelvin are whole numbers like `Light`'s. A user-stated value is Stated; a default is Proposed and listed in Proposed items.
  - Deleting an occurrence or a space that a preset or slot names is refused with the entity list, as other deletes are (consequences are not silently dropped).
  - The preset entries use the fixture's id, never coordinates (P2).
- Answer: 1 (a), 2 (a) with the extension of 12.3 and Q-123 4 to a space reached through its floor or ceiling, 3 (a), 4 (b), 5 (a), all recommendations, with the listed choices (owner, 2026-12-19).

## Q-148: Bundling FreeCAD and Blender in the installer: size, optional or not, redistribution, and what "all dependencies" covers (T-519, status: answered)

- Context: I read CLAUDE.md, the T-519 entry in docs/PLAN.md, spec D-10, D-15 and 10.5, and the T-407 and T-503 lines in docs/PROGRESS.md (both present). The task's first step is this entry, so I stopped before any code and before any test. Facts from this checkout:
  - The installer is Inno Setup 6.7.3, per user, no elevation, `%LOCALAPPDATA%\Programs\ArchViz\<version>\app` and `\viewer`. `target/package/ArchViz-Setup-0.4.0.exe` is 484 MB today (the packaged UE viewer is most of it).
  - docs/DEPENDENCIES.md pins FreeCAD 1.1 (LGPL-2.0-or-later) and Blender 5.2.5 (GPL-3.0-or-later), run as separate processes only, found by `ARCHVIZ_FREECADCMD` / `ARCHVIZ_BLENDER` or their default install folders. D-10 says they are optional converters, never in the critical path, "core works if they are absent".
  - This machine has FreeCAD 1.1 and Blender 4.4, 4.5, 5.1, 5.2 and 5.3 under Program Files, so the "other versions only" case is easy to reproduce here, but a "clean machine" is not available to me.
  - I have not measured the size of either tool's install folder; the first thing T-519 would do is measure them and the installer after compression.
  - The Done-when asks for runs on a clean Windows machine. I cannot do that here (the same limit as T-407, Q-128 4), so that part is the owner's.
- 1. Installer size and whether the tools are an optional installer component.
  (a) Inno Setup components: "ArchViz app and viewer" (required), "FreeCAD 1.1 (STEP import)" and "Blender 5.2.5 (mesh cleanup)" both ticked by default and individually untickable. Silent installs take `/COMPONENTS=` or `/TASKS=` the same way. Unticked means the app behaves as D-10 says (converters absent, Proxy fallback). Detection (below) runs for a ticked component only.
  (b) Always installed, no choice. Simpler, but the installer grows by both tools whether or not the user imports STEP or runs Blender.
  (c) Two installers: the current one, and a separate "ArchViz tools" one.
  - Recommendation: (a). It keeps D-10 true in the product and gives a small install for users who never import manufacturer CAD. If one 2 GB-class file is a problem for distribution, (c) is the fallback.
- 2. Redistribution terms.
  (a) Ship each tool's official release files unmodified, with its license text and a written source offer (FreeCAD LGPL-2.1+, with its bundled components' licenses; Blender GPL-3.0+ with its bundled components and the Blender source link for the exact version). The app only starts them as separate processes, so ArchViz itself stays under its own terms. This is my reading of the licenses, not legal advice; confirm you accept it, or have it checked, before the installer is given to anyone outside this project.
  (b) Do not redistribute: the installer downloads the pinned release from the official site at install time and verifies a pinned SHA-256. Smaller installer, no source-offer duty for us, but the install needs a network and the official URL must stay valid.
  - Recommendation: (a), because the Done-when says the installer installs the tools and an offline machine must work. (b) is the alternative if you do not want to carry the license duties.
- 3. Detection and the pin rule (as the plan words it, restated so you can correct it).
  - For each tool the installer looks at: the configured path variable, the default folder, and any other installed version (for Blender, every `Blender Foundation\Blender x.y` folder; for FreeCAD, every `FreeCAD x.y`). It runs `--version` and compares the exact text, as the converter does today.
  - Pinned version found: use it, copy nothing. Other versions only: leave them untouched, install the pinned copy under `%LOCALAPPDATA%\Programs\ArchViz\<version>\tools\<tool>` and use that. Nothing found: install the pinned copy there. Never write to Program Files and never touch an existing install.
  - The choice is written to the app's tool settings as a path, and the app's asset or settings screen shows "FreeCAD 1.1: <path> (found | bundled)".
  - The `ARCHVIZ_*` variable still wins at run time if set (so tests and a power user can override).
  - Question: is "the configured path counts as found only if it is the pinned version" right? A configured path to another version would then be ignored in favour of the pinned copy. Recommendation: yes, a pin is exact (Q-132); the variable is the explicit override and is honoured as the user's choice with a warning in the settings line when it is not the pinned version.
- 4. Where the pins live ("kept in one place").
  (a) One small file, `tools.toml` at the repository root: tool, version, `--version` text, SHA-256 of the official archive, default folder, license id. `xtask package`, the converter crate (through a build-time include of the file, so no I/O in core) and docs/DEPENDENCIES.md's check read it; a test fails if DEPENDENCIES.md disagrees.
  (b) Keep the pins in docs/DEPENDENCIES.md only and parse it. Less duplication, but a prose table is a poor machine contract.
  - Recommendation: (a).
- 5. What "all dependencies" covers.
  - Today the installer carries the app and the packaged UE viewer. The viewer needs the Visual C++ 2015-2022 x64 runtime, and UE 5.8 has its own prerequisites (the packaged build's `Engine\Extras\Redist\en-us\UEPrereqSetup_x64.exe`, which includes that runtime and needs elevation). Per-user, no-elevation install (Q-128) is at odds with running that.
  (a) Tools only (FreeCAD, Blender), now. The VC++ runtime and UE prerequisites stay as they are in T-407 (the owner's clean-machine run will show whether they are missing); if they are, that is a separate task.
  (b) Also run the VC++ redistributable and the UE prerequisite installer when they are missing. This asks for elevation on those machines and contradicts "no elevation" unless it is an optional, prompted step.
  - Recommendation: (a). The plan's Build line names the tools the app calls; a prerequisite step changes the installer's privilege model and deserves its own answer once a clean machine shows whether it is needed.
- 6. The container's access (T-503).
  - The AppContainer needs read and execute on the tool folder. For our own copy under the per-user version folder the installer grants that to the container's SID (`icacls` with the package SID, run by the installer, inside the folder it created). For a found, pre-existing install it does not change that install's permissions; if the container cannot read it, the app shows the converter as unavailable with the reason, instead of editing someone else's folder. Program Files already grants read and execute to ALL APPLICATION PACKAGES, so this normally holds. Confirm that is acceptable.
- 7. Uninstall.
  - Removes the bundled copies it wrote (inside the version folder, so the existing uninstaller already covers them), the container permission grants it added, and its tool-settings entry. A pre-existing install is not in the uninstall list. `cargo xtask package --verify` extends its residue diff to the tools folder, and adds a case with a fake "other version" folder and a fake "pinned version" folder (small stub executables printing the right `--version` text) to prove the three branches without the real tools. The real-tool runs and the clean-machine run are yours.
- 8. Scope of this task. The T-505 and T-515 generators are not bundled here (the plan says T-519 grows to cover them when they arrive). Confirm.
- Recommendation overall: 1 (a), 2 (a) with your confirmation of the licence reading, 3 as written with the override warning, 4 (a), 5 (a), 6 as written, 7 as written, 8 yes.
- Answer: all recommendations: 1 (a), 2 (a) with the licence reading accepted, 3 as written with the override warning, 4 (a), 5 (a), 6, 7 and 8 as written (owner, 2026-12-19).

## Q-149: T-508 needs budgets, and no solve, export or load budget is recorded in docs/DECISIONS.md (T-508, status: answered)

- Context: I read CLAUDE.md, the T-508 entry in docs/PLAN.md, spec 9.8 and S-2, and searched docs/SPEC.md and docs/DECISIONS.md. T-508's dependencies are now all in docs/PROGRESS.md (T-506b landed in fd34f2d; G-9, G-10 and G-12 are recorded). I stopped before any code.
  - The Done when reads "the budgets recorded in docs/DECISIONS.md are met". DECISIONS.md has numbers for the UE package on 500 elements (S-2, DEC-40 to DEC-42: load, reload, frame time, memory) and for the model budget (DEC-47 area: load 534 and 675 ms, p99 frame 29.2 ms), and spec 9.8 bounds an agent tool result at 8 KB with a 500-element project workable in 32K tokens. None of them sets a time limit for the solver or for the Scene Package export, or for loading a document in the app.
  - Without a number the test cannot pass or fail, and I will not choose a limit that my own measurement then meets.
- 1. How are the T-508 budgets set?
  (a) I first measure a 500-element project (solve, export, document load) on this machine in a test that reports and asserts nothing, write the measured times into a DEC draft with a proposed limit of 2 x the slowest of three runs (rounded up), and you approve or change the limits. The test then asserts the approved limits (release build, this machine; CI uses a looser bound only if you say so). Reuse the S-2 figures for the UE load and the 9.8 limits for tool results.
  (b) You state the limits now (solve, export, load), and I write them to DECISIONS.md and test them.
  (c) Anything else (say which).
  - Recommendation: (a). The limits come from a measurement, you keep the decision, and the same DEC draft is the record the Done when asks for.
- 2. Q-138 is open. With the dependencies met, is its (a) "wait" now satisfied, so T-508 runs as written once 1 is answered?
  (a) Yes. Recommended.
  (b) No, split it (a new T-508a in docs/PLAN.md, written by you).
- Answer: 1 (a), 2 (a), as recommended (owner, 2026-12-19, "Yes to both").

## Q-150: T-333 names no mockup format, no statechart notation, no view inventory, and ends at an owner approval (T-333, status: answered)

- Context: I read CLAUDE.md, the T-333 entry in docs/PLAN.md, FEEDBACK-3 item 11, and the app crate (crates/app/src, 22,000 lines, one `egui::CentralPanel` in main.rs and the panels spread over about 40 `*_ui` modules). T-332 and T-332b are in docs/PROGRESS.md. I stopped before drafting anything.
  - The Build says "mockups of the app's main views (plan, 3D, chat and proposals, constraints) ... No product code." Your instruction adds: translates well to `egui`, governed by statecharts, drafted completely before building, keep the current style, clean up the layout.
  - Nothing in docs/ defines a statechart notation or a mockup format (no mention of Mermaid, SCXML or SVG in the spec or plan). docs/user-guide holds screenshots of the current app, which is the only record of "the current style".
  - The Done when ("the owner approves a direction, recorded in docs/DECISIONS.md, and its implementation tasks are written into this plan") needs you, so a session can only get as far as a draft ready for review. It cannot finish the task alone. Plan entries also need your approval before they enter docs/PLAN.md.
  - "A task without tests is not done" does not fit a task with no product code.
- 1. What form do the mockups take?
  (a) Static SVG files in docs/mockups, drawn only with what egui can do (its default spacing, panel types, widgets, the app's current fonts and colors, read from the code), one file per view and state. Nothing to build or run, nothing that can drift into product code, every element maps to a named egui widget in a legend.
  (b) A throwaway egui binary (an xtask or a crate outside the workspace) that draws the layouts. Exact fidelity, but it is code, adds a build target, and conflicts with "No product code".
  (c) Hand-drawn images or another tool (say which).
  - Recommendation: (a).
- 2. What notation for the statecharts?
  (a) Mermaid `stateDiagram-v2` in markdown files in docs/mockups (text, diffable, hierarchy and parallel regions supported, renders on GitHub). One chart for the app shell (modes, panels, focus) and one per view.
  (b) SCXML or another formal format, which a later task could check against code.
  (c) Plain tables of state, event, guard, next state, action.
  - Recommendation: (a), with the event table from (c) beside each chart so the transitions are exact.
- 3. Which views and states are covered? The plan lists four views, but the app now has operators, materials, roof, equipment, underlay, review, interview, export, assets and settings panels, and "drafted completely" would need all of them to have a home.
  (a) Mockups for the four named views (plan, 3D, chat and proposals, constraints) plus the empty, drawing, selection, proposal-pending and error states of each, and a table that assigns every existing panel and dialog to a place in the new layout, with no mockup for those.
  (b) A mockup for every panel as well.
  (c) The four views only.
  - Recommendation: (a).
- 4. Where does the work stop? I will write the mockups, statecharts and a layout inventory, add a proposed DEC entry marked "proposed, awaiting owner approval", and commit them. I will not write implementation tasks into docs/PLAN.md, and I will not mark the task done until you approve. The draft implementation tasks go in the DEC entry as text for you to approve.
  (a) Yes. Recommended.
  (b) Also write the draft tasks into docs/PLAN.md marked "Drafted for the owner's approval", as T-339 and T-338 are.
- 5. Tests: there is no code, so I would write none and say so in the PROGRESS line.
  (a) Yes, none. Recommended.
  (b) Add a test that every SVG parses and every state in each chart appears in the event table (this needs a new dependency or a hand-written check).
- 6. Looking at the current app: I will open the running app and use docs/user-guide screenshots to keep the current style (colors, type, spacing). Say if there is a layout complaint you want fixed first, beyond "needs cleaning up" (for example the panel I should look at, or what feels crowded).
- Answer: 1 (a), 2 (a), 3 (a), 4 (a), 5 (a), as recommended (owner, 2026-12-19, "Yes to all, as recommended"). 6: the right panel is the most crowded.

## Q-151: T-333l says the Section slider's range "comes from core", and core has no such range (T-333l, status: open)

- Context: I read CLAUDE.md, the T-333l entry in docs/PLAN.md, DEC-58 findings 6 and 8, and the code (crates/app/src/viewer.rs, view_ui.rs, status_text.rs, panel_ui/tabs.rs; crates/core). T-333e is in docs/PROGRESS.md. I wrote no code.
  - Finding 8 is clear: `App::view_context` (view_ui.rs:70) builds the "View: eye (...), heading, pitch" line and the "View context" JSON pane, and tabs.rs:69 calls it from the Inspect tab. The line moves to `App::instruction` in 3D (status_text.rs:52) and the JSON pane goes.
  - Finding 6 is not. The Section is `Viewer::section_text` (a typed offset, default "4'"), `section_axis` and `keep_below`; it is app-only state. Nothing in crates/core gives a range for it. The only related core items are `COORDINATE_LIMIT` (1e15 nm, useless as a slider range) and `items::height_range` (one item's height). The extent of the model that the 3D view draws is `Model::bounds` in crates/app/src/model3d.rs, built from `archviz_export::solids`; the export crate depends on core, so core cannot call it.
  - So "the slider's range comes from core" needs a function that does not exist, and the plan does not say what it returns. A task test ("the slider and the typed value agree") also needs a rule for what a drag can set.
- 1. Where does the range come from?
  (a) A new pure function in core, `section_range(&Document, axis) -> Option<(Length, Length)>`: the box of the document's wall footprints, slab outlines and roof outlines on X and Y, and on Z from the lowest slab or wall base to the highest wall top or roof peak, computed with exact integers, with tests and a proptest (lo <= hi, every wall corner inside). Models and coverings that stick out of that box are not covered; the typed value still reaches them.
  (b) The range is the bounds of the model the viewer draws (`Model::bounds`), computed in the app. Exact and the same box the camera fits to, but it is not "from core": it needs the owner to approve a deviation from the task text in docs/DECISIONS.md.
  (c) Core gets only a small function that pads a box it is given (for example by one foot each side) and the app passes `Model::bounds`. The range logic is in core and testable, the geometry stays where it is built.
  - Recommendation: (c). It meets "range comes from core" without core re-deriving the geometry the export crate already builds exactly, so the slider can never disagree with what is drawn (precision first).
- 2. What values can a drag set?
  (a) Multiples of 1/16 in, so the slider always sets an on-grid value that the typed field shows exactly, and typing an off-grid value (for example 1/32") moves the slider to the nearest step but keeps the typed text.
  (b) Any nanometer, shown with a leading ~ when off the 1/16 in grid.
  - Recommendation: (a).
- 3. When the typed text does not parse, the slider keeps its last good position and the warning stays under the field, as built. Say if you want it disabled instead.
  - Recommendation: keep it enabled.
- Answer: 1 (c), 2 (a), 3 keep it enabled, as recommended (owner, 2026-12-19, "Take the recommendations").

## Q-152: T-333o (d) and (e) show rows with an id (D-004, O-002), and dimensions and openings have no id to show (T-333o, status: open)

- Context: I read CLAUDE.md, the T-333o entry in docs/PLAN.md, 01-plan-inspect.svg, panel-inventory.md, spec 5.5, and the code (crates/app/src/info_ui.rs, selection_dims.rs, wall_ui.rs, materials_ui.rs, operator_ui.rs, interview_ui.rs, panel_ui/tabs.rs; crates/core/src/document). T-333i is in docs/PROGRESS.md. I wrote no code and no tests.
  - Items (a), (b), (c), (f), (g) and (h) can be met as written. (h) calls the same `App::delete` the Delete key calls, and `remove_feature` for a feature.
  - (d) asks for dimension rows with an id and (e) for opening rows with an id. The mockup shows "D-004", "D-009" and "O-002". Only walls (`Wall.label`) and furnishings (`furnishings.rs:246`) carry a `Label` in core. `Constraint` and `Opening` have none, so today a dimension or opening is known only by its uuid.
  - Spec 5.5: labels are unique per project and never reused. A number I made up in the app (the row's position in a sorted list) would change when another dimension is removed, so "D-004" would name a different dimension tomorrow. That breaks precision and predictability, and the agent could not use it to refer to the dimension.
- 1. What do the (d) and (e) rows show for the id?
  (a) No id. Each row is its text, its status and Select: "Length 26'-0"", Driving, Select; "Window, 5'-10" wide", Select. The mockup's id column is left out, and I note that in the PROGRESS line. Needs no change to core or the document. Dimensions are already told apart by their text on the plan.
  (b) A new task before T-333o gives `Constraint` and `Opening` a stored `Label` (D-nnn, O-nnn): a schema change with a migration that labels existing projects in a fixed order, a new entry in docs/SPEC.md (so you edit it, I may not), and the plan drawing D-nnn beside its dimension as the mockup does. T-333o then shows the ids. Larger, and it touches the Scene Package and the agent tools.
  (c) Show a number derived from the row's position, "D-1", "D-2", marked as only for this panel. It is not a label in the spec 5.5 sense.
  - Recommendation: (a) for T-333o now. If you want the ids, (b) is a separate task and T-333o's rows gain an id column once it is done.
- 2. "Wall, storey 1, new": `Storey` has a `name` and no number. I would write the storey's name ("Wall, <name>, new"), which is "storey 1" when the storey is named that.
  (a) Use the storey's name. Recommended.
  (b) Number the storeys by elevation, 1 for the lowest.
- Answer: 1 (a), no id column (owner, 2026-12-20, "No id column"). 2 not answered; I take the recommended (a), the storey's name.

## Q-153: T-333o (f) names Outside and Inside, and a wall has only a left and a right face (T-333o, status: open)

- Context: I read the same files as for Q-152 again, plus crates/app/src/materials_ui.rs and `Layer`, `LayerSet`, `WallSide` in core. Q-152 is answered (no id column). I wrote no code.
  - 01-plan-inspect.svg draws Finish as "Outside" and "Inside" pickers. Core has no outside or inside. `LayerSet.layers` is "ordered left to right", looking from node_a to node_b, and `WallSide` is Left or Right (spec 6.1). Which end of the list is Outside is not stated anywhere in the spec, DECISIONS or the mockup notes.
  - A wrong guess puts the siding on the room side in the 3D view, so I will not guess.
  - The built panel has one picker per layer, "Layer 1", "Layer 2 (core)", and so on. Two pickers cannot reach a core layer or a fourth layer, and the task says every function stays reachable.
- 1. What are the two Finish pickers?
  (a) Outside is the face on the side of the wall with no room (Space) against it, and Inside the side with one. When both or neither side has a room, the pickers are named "Left face" and "Right face". The side is worked out from the space outlines and is exact (integers).
  (b) Inside is the first layer (the left face) and Outside the last. A fixed rule, shown in the tooltip.
  (c) Outside is the first layer and Inside the last.
  (d) Name them "Left face" and "Right face" always, with a tooltip "Left looking from W-003's first end to its second". This differs from the mockup and needs a DECISIONS entry from you.
  - Recommendation: (d). It is always right, it needs no rule the owner has not seen, and the plan shows the wall's direction. (a) is the better words if you want to pay for the room test.
- 2. Where do the pickers for the other layers go (the core and any extra finish)?
  (a) Inside the closed "Wall layers" row, one picker per layer beside its thickness, as the built panel has them. Recommended.
  (b) All layers as pickers under Finish, which is longer than the mockup.
- 3. "Length with its driving dimension": a wall's length is derived from its two end nodes. I would tag it "Driving" when a driving Distance constraint between those two nodes exists, and "Derived" otherwise. The mockup's "D-004" part is dropped (Q-152).
  (a) Yes. Recommended.
  (b) Tag it "Driving" when any driving Distance names the wall's two faces or ends at that length.
- Answer: 1 (d), 2 (a), 3 (a), as recommended (owner, 2026-12-20, "Take recommendations"). The deviation from the mockup in 1 is recorded as DEC-59.

## Q-154: T-550 conventions for opening style, hinge and swing (T-550, status: answered)

- Context: I read CLAUDE.md, the Phase 5b intro and T-550 in docs/PLAN.md, spec 6, 6.4 and 8.2, and DEC-59 and DEC-60 (Q-153 face naming). T-111 is in docs/PROGRESS.md. `Opening` (crates/core/src/document/structure.rs) has no style field. Spec 6 lists no style, hinge or swing; DEC-61 (proposed) records the addition. I wrote no code and no tests. Every number below is Proposed, for you to confirm.
- 1. How is the hinge stored and worded?
  (a) Stored as the edge: `hinge` = `node_a` (the edge nearer the host's node_a) or `node_b`. The user is told "hinge on the left or right as seen from the swing side"; the inspector, echo and review panel use that one wording and derive it from the edge and `swing_to`. Recommended; it is what the task says, and it never depends on the viewer.
  (b) Store left or right as seen from the swing side. Reads naturally but flips when `swing_to` flips, so a stored value changes meaning.
  (c) Store both. Redundant and can disagree.
  - Recommendation: (a). Enum values `node_a` and `node_b` (a door's start edge is the one nearer node_a, as `Opening.start`).
- 2. How is `swing_to` named?
  (a) `left` or `right`, the wall's left or right face as in spec 6.1 and DEC-59 (left is 90 degrees counterclockwise of node_a to node_b). Recommended.
  (b) `inside` or `outside`. Core has none (Q-153).
  - Recommendation: (a). The UI may show "Left face" and "Right face" per DEC-59.
- 3. Default swing angle?
  (a) 90 degrees, Proposed, whole degrees, 1 to 180 accepted. Recommended; the task states it.
  (b) 180 (fully open, to show maximum clearance).
  - Recommendation: (a). The clearance zone in T-551 sweeps from closed to this angle.
- 4. Barn door fields and defaults.
  Fields: `slide_toward` (node_a or node_b), `mount_face` (left or right), `overlap` (beyond each jamb), `standoff` (from the wall face), `rail_height` (above the head), all Length with Sourced except the two enums.
  (a) Proposed defaults: overlap 2 in, standoff 2 in, rail_height 4 in, slide_toward node_b, mount_face left. Leaf width = opening width plus twice the overlap. Recommended as starting values.
  (b) Overlap 1 in, standoff 1 1/2 in, rail_height 2 in (tighter, hardware-accurate).
  (c) No default: a barn door is refused until the user gives the fields (violates 6.4, which says defaults always apply as Proposed).
  - Recommendation: (a). You may change the numbers in review; a number is only a catalog entry, never hard-coded.
- 5. Garage `panel_count`?
  (a) Whole number, Proposed default 4, accepted 2 to 8. Recommended.
  (b) Derive from door height (one panel per 21 in rounded). More automatic but hides a choice the owner may want to set.
  - Recommendation: (a). Plain integer, not a length, so it needs no Sourced wrapper beyond the Proposed status.
- 6. Is the style enum open?
  (a) Open: unknown style names in a document are a load error with a clear message, but the type is a Rust enum with `#[non_exhaustive]` and a tagged serde form (`{"kind": "slider_2"}`), so single hung, fixed and casement are new variants that change no existing golden. Recommended.
  (b) Closed enum now, migrate later. Needs a schema-version bump per new style.
  (c) A free-form string. Loses type checks in core.
  - Recommendation: (a).
- 7. Serialization default so old documents load unchanged?
  (a) `style` is `Option`, `#[serde(default, skip_serializing_if = "Option::is_none")]`, as `centered` already does. A document with no styles re-serializes byte-identically and needs no schema version bump. Recommended.
  (b) Always serialize `style: null`. Changes every golden.
  - Recommendation: (a).
- 8. Existing plain doors and windows (no style): do they get a style on load?
  (a) No. They stay plain; the user or agent sets a style with SetOpeningStyle. Recommended; load never invents data.
  (b) Default every Door to hinged on load. Changes bytes of old documents.
  - Recommendation: (a).
- Answer: all recommendations taken (owner, 2026-12-20, "Take recommendations"): 1 (a), 2 (a), 3 (a), 4 (a), 5 (a), 6 (a), 7 (a), 8 (a). Recorded as DEC-61 (approved). The questions named no default hinge edge or swing face; T-550 uses node_a and the left face, both Proposed from the catalog (version 6), for the owner to change in review.

## Q-155: T-551 door labels, garage direction, blocking, and how the zones fit (T-551, status: answered)

- Context: I read CLAUDE.md, the T-551 entry and Phase 5b in docs/PLAN.md, spec 6, 6.3, 7.1, 7.7 and 8.8, DEC-61, Q-152, Q-154, crates/core/src/clearance.rs, opening_style.rs, document/opening_style.rs, items.rs, validity.rs, geometry/profiles.rs and query/report.rs. T-550 is in docs/PROGRESS.md. I wrote no code and no tests. Every number below is Proposed.
- 1. "`list_violations` lists them with the door's label" cannot be met as written: an opening has no label. `Opening` (document/structure.rs) has no label field, `label_of` (query/mod.rs) knows only walls and occurrences, and in Q-152 you chose "No id column" rather than stored labels. T-552's hover text "Door D1, ..." needs the same answer.
  (a) No stored label. For a door, `list_violations` gives in the label field the description the echo already uses, for example `door in W-002 at 3'-6" from <its reference>`. No schema change; T-552 uses the same words in place of "Door D1". Recommended.
  (b) A new task first gives `Opening` a stored `Label` (D-nnn), with a migration that labels existing doors in a fixed order. Gives "Door D1"; changes the document bytes of existing projects (Q-152 1 (b)).
  (c) A number derived from the opening's position in a sorted list. Not a label in the 5.5 sense: it changes when another door is deleted.
  - Recommendation: (a).
- 2. A garage door's zone has no direction. The task says it is the strip under the ceiling the open panels travel through, but the `garage` style holds only `panel_count`, and core has no inside or outside (Q-153). The strip could go off either face of the wall.
  (a) Add `open_to` (left or right face) to the `garage` style, Sourced, default left and Proposed, set by SetOpeningStyle. Documents that already hold a garage style load with the default. Recorded in DECISIONS.md beside DEC-61. Recommended.
  (b) Use the side with a room (Space) against it; with both or neither, report no zone. No new field, but the zone appears and disappears as rooms are made.
  (c) Check a strip off both faces. Reports conflicts outside the building that are not real.
  - Recommendation: (a).
- 3. Garage zone, what height counts? Plan: opening width by opening height, measured into the room from the `open_to` face. Only ceiling-mounted occurrences are checked (the task's words), so a floor-placed Fixed beam in the panels' path is not reported.
  (a) Plan overlap alone: every ceiling-mounted item over the strip is reported, including a recessed light well above the panels.
  (b) Also require the item's bottom to be below the head plus a track allowance, a catalog value of 12 in (Proposed). Reports what the panels can hit.
  (c) As (b), and also check Fixed occurrences of any placement whose height range meets the band from the head up to the head plus the allowance.
  - Recommendation: (c).
- 4. "Reported as a Violation (not a block)". Today every unacknowledged violation blocks commit (7.7, `blocks_commit`), including an item's ClearanceZone.
  (a) Advisory: the new door violations are listed and never block commit. Moving a chair into a door swing commits and shows in Problems. Recommended, as the task's words.
  (b) They block commit unless Acknowledged, like every other violation; "not a block" then means only that SetOpeningStyle is not refused.
  - Recommendation: (a).
- 5. The swing zone does not fit the existing ClearanceZone kind: that is a rectangle grown from one occurrence, and `clearance_resolve` pushes on that assumption. A sector is not a rectangle and a door is not a movable item.
  (a) New violation kinds `door_clearance` (the zone meets an occurrence, a wall or another door's zone) and `barn_slide` (too little free wall, or another opening on the slide side). The key is the door plus the other entity. `clearance_resolve` refuses them as NotResolvable, as it does other kinds it cannot fix. Recommended.
  (b) As (a), and `clearance_resolve` also learns to push items out of door zones. A separate task.
  (c) Reuse ClearanceZone with the sector's bounding rectangle. Reports conflicts that are not there.
  - Recommendation: (a).
- 6. Geometry I will use unless you say otherwise:
  - Hinged: the pivot is on the `swing_to` face at the hinge jamb and the radius is the opening width; leaf thickness is ignored (the style has none). Angles other than 90 and 180 need a constant integer sine table (no float, no square root), so their open edge is exact only to about 1 nm; at 90 and 180, "touching is not a violation" is exact.
  - Barn: the slid leaf starts at the slide-side jamb and is width plus twice the overlap long (so the track is width plus overlap plus leaf width, as T-556 says), and reaches standoff plus leaf thickness from the `mount_face`. Leaf thickness is a new catalog value, 1 3/4 in (Proposed). Free wall is measured on the host wall's mount face only.
  - Hinged and barn zones meet an occurrence only when their height ranges overlap (sill to head), skip `overlap_allowed` items and demolished walls, and stay on their storey, as item clearance zones do. A zone never counts against its own door's host wall.
  - (a) As listed. (b) Change what you name.
  - Recommendation: (a).
- Answer: all recommendations taken (owner, 2026-12-21, "Proceed as recommended"): 1 (a), 2 (a), 3 (c), 4 (a), 5 (a), 6 (a). Recorded as DEC-62 (approved).

## Q-156: T-555 door casing and handle cannot lie inside the opening; panel profile and garage details (T-555, status: answered)

- Context: I read CLAUDE.md, T-554 and T-555 in docs/PLAN.md, spec 10.1, DEC-61, Q-154 and crates/core/src/opening_model*.rs. T-554 is in docs/PROGRESS.md. T-555 is "Done when: as T-554, for both styles", and T-554 says "the frame's outer box equals the opening's width and height exactly (0 nm); every vertex lies inside it". T-555 Build requires a hinged door's "frame and casing (jambs and head)" and "a lever handle", with slots frame, leaf, hardware only. Casing is trim on the wall faces around the opening, so it lies outside the opening's width and height, and a lever projects past the leaf face and, on the swing side, past the wall face. Both lines cannot be met as written. I wrote no code and no tests. (opening_model.rs already says "A part may lie outside the opening or the wall".)
- 1. What must stay inside the opening for a hinged door?
  (a) The frame's jambs and head (the lining, as deep as the wall) have an outer box exactly the opening's width and height (0 nm), and the leaf, hinges and lever lie inside that width and height. Casing is the one part outside it: flat boards on both wall faces, lying on the face, reaching the catalog casing width beyond each jamb and above the head, in the `frame` slot. Depth (across the wall) is not limited for casing, hinges and lever. Recommended.
  (b) No casing in T-555; it becomes a later task. The lever still projects in depth, so "inside" is read as width and height only.
  (c) The "casing" is a trim inside the jambs, so every vertex stays inside. This is not real casing and narrows the leaf.
  - Recommendation: (a). Proposed catalog values to confirm with it: casing width 2 1/4 in, casing thickness 11/16 in, jamb thickness 3/4 in, leaf thickness 1 3/8 in, gap between leaf and jamb 1/8 in, leaf undercut 1/2 in; leaf flush with the swing face.
- 2. Garage: it has no `frame` slot (panel, track, hardware). How does "as T-554" read?
  (a) The box of the whole model in width and height equals the opening exactly (0 nm), the side tracks stand inside the opening width against the jambs, the panels run between them, and the bottom seal sits at the floor in the `hardware` slot. Recommended; it is what "fills the opening exactly" says.
  (b) Panels fill the opening and the tracks sit outside it, behind the wall face, as installed hardware does.
  - Recommendation: (a). Whichever wall face the tracks are on will follow T-551's `open_to` (Q-155).
- 3. "An optional panel profile (flat and six-panel, a Proposed choice)": DEC-61 gives a hinged door no profile field.
  (a) Both profiles are built and tested in core; a catalog constant picks the one used, default six-panel. No document field, command or schema change. A field can be added by a later task. Recommended.
  (b) Add `panel_profile` (flat, six_panel) to the hinged style, SetOpeningStyle, echo, CLI and MCP schemas, with a DECISIONS.md entry.
  - Recommendation: (a). Say "flat" if you want the plain slab as the default.
- Answer: all recommendations taken (owner, 2026-12-21, "Take recommendations"): 1 (a) with the Proposed sizes, 2 (a), 3 (a), default six-panel. Recorded as DEC-63.

## Q-160: Surfaces the sun does not reach render black in the packaged viewer (T-557, gate G-19, status: answered by T-580, DEC-71 Proposed)
- Observed: in the packaged build of T-557, inside a room the walls, ceiling and closed doors that the sun does not hit are black or nearly black, and so are shaded outer faces. Views looking at a window show the sky through clear glass and little else. Turning the T-557 reflection setting off changes nothing. T-557 did not change the sun, the sky or the walls.
- Likely cause, not verified: there is almost no indirect light on the meshes built at run time (the risk DEC-44's Lumen amendment names). T-405b was accepted with a lit interior; whether this is new since then was not checked.
- It matters for G-19 ("the room is lit and nothing is pitch black"). The gate package puts both doors on sunlit outer faces so that they can be judged from outside.
- Options:
  (a) A separate task that finds the cause and gives the viewer indirect light (Lumen scene for run-time meshes, or hardware hit lighting), checked with a lit probe on a shaded wall. Recommended.
  (b) A fill light or a raised minimum exposure in the viewer. Quick, but not physical.
  (c) Accept it for now and judge G-19 from the outside views and the window view.
- Recommendation: (a), and judge G-19's doors and window now from the outside views.

## Q-163: The wall that holds a window stays dim after T-580 (gate G-19, status: open)
- Observed: in the packaged build, shaded walls are now lit, but the wall around a window, seen from inside toward the sky, is nearly black (2 to 8 of 255 in G-19 view 1; 24 under the sill in the probe's view). It gets one bounce of light only, and the exposure is set for the bright window. A room with no opening at all is black, which is correct with no lamp in it.
- Options:
  (a) Keep it: nothing is lit that no light reaches. Judge G-19 as it is.
  (b) `r.Lumen.HardwareRayTracing.HitLighting.Skylight=1`, one line in DefaultEngine.ini. The window wall reads 109 in the probe's view, but a room with no opening reads about 170, as bright as an open one, which would spoil judging lamps (T-561).
  (c) A later task for more bounces: give the run-time meshes a Lumen surface cache (not known to be possible for meshes built in a packaged game; needs a spike).
  (d) More exposure. At +2 EV the window wall read 46 and the sunlit floor 253.
- To compare (b) without a build, start the packaged viewer with `-dpcvars=r.Lumen.HardwareRayTracing.HitLighting.Skylight=1`.
- Recommendation: (a) now, (c) as its own task if view 1 is not acceptable.
- After T-581 (DEC-100, nothing changed for this question): the probe's spot under the sill reads 76 of 255 (it read 24).

## Q-165: The sun is far weaker than the fixtures (T-561, gate G-20, status: answered by T-581, DEC-100 Proposed)
- Observed: fixtures are lit in lumens, but the template sun (T-405b) has intensity 6 lux, where real daylight is tens of thousands. With fixtures on, the exposure settles on the lamps, so what lies outdoors through a window draws dark, and the sky adds little to a lit room.
- Options:
  (a) Keep it, and judge G-20 as it is.
  (b) A later task that gives the sun and sky physical daylight values and checks the exposure of G-19's views again.
  (c) Weaken the fixtures' light. Not physical, and the plan asks for the lamps' lumens.
- Recommendation: (b), as its own task. Nothing about the sun was changed here.

## Q-175: Color temperature on E (T-562, gate G-21, status: answered by the owner 2026-12-21, DEC-85)
- Context: spec 12.3 names materials, lighting presets and model variants only, so a color temperature choice on a fixture needs a new variant kind.
- Questions and the recommendations given: (1) a new variant kind `color_temperature` owned by a fixture occurrence, its options Kelvin values (2700, 3000, 3500, 4000, 5000), not a preset per value; (2) E changes every fixture of the same ceiling grid, else of the same type in the room, Shift+E only the one looked at, and the HUD names the value and the number of lights; (3) the color temperature wins over a lighting preset's Kelvin, and the preset still sets lumens and on/off.
- Answer: all three approved, and the "Offer color temperatures" toggle covers the group.

## Q-190: Night, twilight and a room seen from outside by day (T-581, gate G-22, status: open)
- Observed: with physical daylight a room seen from outside by day is dim (20 to 45 of 255 through the window pane in the probe), and at -18 degrees the unlit outer walls are black, as there is no moonlight. With the lamps off and the sun 4 degrees below the horizon the room is still drawn at middle brightness, in the twilight's purple.
- Options:
  (a) Keep it: these are what the light levels give. Judge G-19 to G-22 as it is.
  (b) Lift dark areas more: a lower shadow contrast than 0.4. Flatter pictures.
  (c) A faint moon or a night sky light, so the outside is not black at night. Not asked for so far.
  (d) A higher exposure floor than 1 cd/m2, so an unlit twilight room reads darker.
- Recommendation: (a), then judge at the gates.

## Q-210: Inconsistencies the T-589 audit left (status: answered)
- Owner's answer (2026-12-22): "Do recommended, leave the rest as a note but not a task". 1, 3, 4 and 5 are done. 2, 6, 7 and 8 stay as a note here; they have no task.
- "Select" and "Retype" are the small button everywhere: that was the form at more places (Inspect's rows and walls), against the Constraints tab and the Library's detail pane.
- The diagonal's box had the same layout as the four of item 3 and was changed with them.
- Observed:
  1. "Cancel is off: the result waits for the proposal." is the same kind of sentence as the one removed. Remove it too?
  2. Inspect's tool options are headed in bold under a rule; a selection's sections are small grey captions.
  3. The Dimension, Fixed, Retype and Split boxes have Cancel on its own line; Opening, Equipment, Room and Roof have Propose and Cancel side by side.
  4. "Select" and "Retype" are small buttons in Inspect's rows and full size in Constraints and the Library.
  5. An operator feature has "Remove"; every other element has "Delete".
  6. The Room tool's list and Storey settings stack "value (source), new" over a box; Inspect uses rows of label, box and tag.
  7. A short list is a drop-down in some places (wall Function, Rotation) and a row of buttons in others (opening kind, dimension kind).
  8. Path boxes are 380 wide in the top bar, 300 in the import dialog and the default in Underlays, which alone has no Browse….
- Options: (a) do 1, 3, 4 and 5 (small: make each like the more common form) and leave 2, 6, 7, 8; (b) do all, as its own task; (c) leave all.
- Recommendation: (a). 6 is better done with the Project tab's own layout, and 7 is a choice by the number of entries.

## Q-220: A new section on a large model takes seconds (status: open)
- Observed (T-587): with the view's 500,000 model triangles, choosing or moving the section plane takes 1.4 to 1.9 s (`cargo test` profile), because the whole model is cut and written to the GPU again. Each step of the section slider does this. Turning, walking and picking are not affected. Before T-587 placed items were boxes, so the section was quick.
- Options: (a) leave it until a real project has models that large; (b) keep the cut of each element and cut only those the plane newly crosses; (c) cut in the shader, leaving the red cut lines for the moment the slider is let go.
- Recommendation: (a). 500,000 triangles is five imports of the largest size.

## Q-230: How a size read from the model file is recorded (status: Proposed (owner away: recommended taken))
- T-590 removes "Where the size is from" and says it is recorded automatically; the text and the authority of a read size are not given.
- Options: (a) the type's source says "read from the model file NAME" when all three fields are as filled, else "entered by the user at import of NAME"; "Size is" stays as it is, defaulting to "published by the maker"; (b) also switch "Size is" to a new "read from the file" choice (authority `mesh_derived`); (c) record the full path.
- Recommendation: (a). It adds no option and keeps personal folder names out of the document. A field left as filled is imported at the file's own size to the nanometer, though it is shown rounded to 1/16 in with a `~`; with "an exact size I state" the shown text is what counts.

## Q-231: What choosing a file does to sizes already typed (status: Proposed (owner away: recommended taken))
- Options: (a) fill only the empty fields; choosing another file first clears what the last one filled; (b) always overwrite all three.
- Recommendation: (a). A maker's size typed first is not lost.

## Q-232: "The unit and up axis shown where the file does not state them" (status: Proposed (owner away: recommended taken))
- glTF states both by its format (meters, Y up). STEP states its units and no up axis; the converters take Z as up. DXF and OBJ are not offered by this form.
- Options: (a) say "The file does not state an up axis: Z is up." under the sizes for a STEP file, and nothing for glTF; no choice of axis; (b) add an up-axis choice.
- Recommendation: (a). The task asks to show it, not to change it.

## Q-233: The license text of an import without a License box (status: Proposed (owner away: recommended taken))
- The asset and the element type keep a `license` text. The forms record the class's name in it ("Unknown", "Attribution"), and the library shows it once. The CLI and MCP requests are unchanged and still take `license`.
- Options: (a) as above; (b) leave the text empty.
- Recommendation: (a). The IFC export writes the text, which should not be blank. The downloaded-model review keeps its "Note" box, now optional, since a Commercial purchase records where it was bought there (10.4).

## Q-240: Which "library models" have no type yet (T-588) (status: Proposed (owner away: recommended taken))
- An imported model gets its element type with the import, so it was already in the list. The only library models without a type are accepted downloads, kept as STEP in the project's library and shown in the Library window as not yet in the project. Nothing in the app could use one before.
- Options: (a) offer them as variants and convert the one picked, creating its type in the same proposal; (b) offer the catalog's fixtures only, and leave downloads until there is a way to place them.
- Recommendation: (a). The plan says "library models with no type yet, creating the type in the same proposal".
- Not covered: a model asset left in the document after its type was deleted has no name or size to list.

## Q-250: What else says "without review" after the list is gone (T-591) (status: Proposed (owner away: recommended taken))
- Three texts near the removed list mark nothing on the plan: the built-in assistant's chat lines ("Committed without review: ..." with its Proposed values and moves), the status line after the user's own automatic commit ("committed as version N without review"), and "Undo reverses N commits at once.", which stood inside the list and which T-323 requires the panel to say.
- Options: (a) keep all three, the Undo line on its own in the Assistant tab; (b) remove the two "without review" texts too; (c) also remove the Undo line, leaving the Undo button's hover to give the count.
- Recommendation: (a). The first two are the record of what was done, and the third is another task's requirement.

## Q-260: "Place" on a download that is not in the project (T-592) (status: Proposed (owner away: recommended taken))
- An accepted download is listed under Models before the project has a type for it, and the equipment tool places only types.
- Options: (a) "Place" converts it, proposes adding it, and starts the tool once that is committed; (b) no "Place" until it was added some other way (there is none but "Add a variant").
- Recommendation: (a). It reuses the T-588 conversion; a discarded proposal places nothing.

## Q-261: What "Apply" leaves alone (T-592) (status: Proposed (owner away: recommended taken))
- A texture set selected on the Textures tab has no "Apply" (its material on the Materials tab does), and a roof takes no material by clicking (the task names wall faces, floors and ceilings).
- A wall or ceiling with material options shows the selected option over its own material, so applying to it changes the document but not the view until the options are removed. The right panel's material fields behave the same.
- Options: (a) leave all three; (b) add "Apply" to texture sets and roofs, and have Apply say when options cover the face.
- Recommendation: (a) for now.


## Q-280: Three limits on what the assistant is offered (T-583) (status: Proposed (owner away: recommended taken))
- Context: T-583 audits every command (DEC-190). Three are judgement calls.
  1. acknowledge_violations was offered. 7.7 says the user marks a violation Acknowledged. (a) withhold it; (b) keep it, and make a proposal holding it wait for Confirm at every auto-commit level.
  2. create_underlay and set_underlay_calibration were offered. Both take pixel points on an image the assistant cannot see. (a) withhold both; (b) keep them.
  3. set_material: DEC-68 kept it from the assistant because it may not state a tile size. (a) offer the category only; (b) also let it pass on a tile size the user says in words, as it already can when it creates a material (create_material takes tile_size, which this task leaves as it is).
- Recommendation: (a), (a), (a). Each keeps a user-only step with the user; (b) of the third is a one-line change to the schema if wanted.


## Q-300: Choices made for floor and ceiling finishes (T-585) (status: Proposed (owner away: recommended taken))
- Context: the finish is now picked on the selected slab and ceiling (DEC-210).
  1. One slab can cover several rooms (DEC-24), so its picker sets all of their floors. A room's own floor finish can no longer be chosen apart from its neighbours'; before, a slab showed one only when they all matched, so a lone choice was never visible. (a) one finish per slab; (b) split the slab's floor by room, in the export and the views.
  2. The roof's section was "Materials" and is now "Finish", as on walls, slabs and ceilings. (a) keep "Finish"; (b) restore "Materials".
  3. Apply in the plan puts the material on the slab (or, with "Ceiling" chosen, the ceiling) under the click. A room with no slab or ceiling now takes nothing there; before, the finish was stored and shown nowhere. (a) keep; (b) store it on the room as before.
- Recommendation: (a), (a), (a).


## Q-310: How the chat offers what only the user can do (T-593) (status: Proposed (owner away: recommended taken))
- Context: the task asks for "a button that opens it" (DEC-220).
  1. (a) the button opens the Library window at the setting or the Sources list; (b) an Approve button in the chat itself.
  2. A domain that is no source of the project's, which the model names: (a) show it, after the domain check, with "if you trust it"; (b) show no name, only the Sources button.
- Recommendation: (a), (a). (b) of the first puts an approval next to text the model wrote, which fetched content can steer.

## Q-320: The installed viewer opens empty (T-508) (status: Proposed (owner away: recommended taken))
- Context: the installer's "ArchViz viewer" Start-menu entry passes no argument (xtask/src/package.rs, `[Icons]`), and the host loads a scene only from `-ArchVizPackage=<folder>` (ArchVizHostGameMode.cpp). A client who opens it sees no scene. T-508 is documentation and changes no code here.
  - (a) The user guide gives the command line now; a later task lets the viewer (or an app button) pick the scene folder. (b) Add that to T-508.
- Recommendation: (a). Taken: the guide's section 12 gives the line to run. The line was written from the installer script and was not tried on an installed copy.

## Q-331: The auto-commit level still comes with the project folder (T-649) (status: answered, (a); built by T-667, DEC-286)
- Context: `settings.json` in the project folder holds the auto-commit level (DEC-42). A folder received from someone else can set `all_but_blocked`, so the assistant's proposals commit without Confirm. PLAN.md's T-649 list, and the owner's approval of it, do not include it.
  - (a) Keep the level in the DEC-271 record too, so a moved or received project starts at off; (b) keep it in the folder and have the app say the level when it opens a project with no record; (c) leave it.
- Recommendation: (a), as its own task. Not done here.

## Q-336: selections.json after R keeps or drops a choice (T-666) (status: Proposed (owner away: recommended taken))
- Context: R keeps a choice made with E only while the document's option is unchanged. When the document's option changed, the screen shows the document's, but selections.json still holds the old choice until E is next pressed.
  - (a) Leave the file: R writes nothing, and T-637 reports such a slot as a conflict when the file holds what the slot held at export. (b) R rewrites selections.json to what is on screen.
- Recommendation: (a). Taken: R writes nothing.

## Q-341: How was the ceiling tried? (T-607) (status: answered)
- Context: the task is one line with no steps.
- Owner, 2026-12-23: "not as you describe. Check the extension on the shop project. It has a roof but no ceiling, and there was no way apparent to create a ceiling."
- Found on a copy of `target/test-projects/shop`: a click on the Extension takes its floor, the next its room, the third its roof; the 3D view from above takes the roof. None of the three, nor the Room tool's list, offered a ceiling; only the Room tool clicked inside the room did. A ceiling made there took the storey's 9' and stood above the roof. All are covered by DEC-281.
- Owner, 2026-12-23: "If you're adding a create ceiling button, add a create floor button too." Done (DEC-281).
- For the owner: (a) keep the flat ceiling under the low side of the roof; (b) a sloped ceiling that follows the roof, as its own task.
- Recommendation: (a). Taken.

## Q-356: What holds a ceiling light where there is no ceiling, or the ceiling is not at the storey height? (T-608) (status: Proposed (owner away: recommended taken))
- Context: a ceiling-mounted item's top was always the storey's default ceiling height (Q-31). Under a lower roof that is above the roof. A ceiling made under that roof (T-607) sits lower than the storey height too.
  - (a) Hang from the lowest ceiling or roof underside over the item's center, and tilt surface fixtures with a sloped roof; (b) only where there is no ceiling, leaving items at the storey height above a low ceiling; (c) as (a), but level fixtures with a gap on the uphill side, and no change to scene.json.
- Recommendation: (a). Taken (DEC-296).

## Q-361: Which map wins when a nested texture folder holds two of a kind? (T-610) (status: Proposed (owner away: recommended taken))
- Context: the task asks for subfolders to be read. A folder can then hold previews or a second set below the set itself; before, subfolders were ignored.
  - (a) The file nearer the top is taken and the deeper one is listed as not imported; two at the same depth (as in `1K/` and `2K/`) stop the import as before. (b) Any two files for one map stop the import, which breaks folders that import today.
- Recommendation: (a). Taken. Links to folders are not followed. An own-folder source (T-609) lists each folder with pictures directly in it, so a set split over subfolders is not listed as one material; not changed here.

## Q-376: How to end the ray tracing memory warning? (T-611) (status: Proposed (owner away: recommended taken))
- Context: the warning fires when pinned ray tracing geometry passes 20% of the 400 MiB pool. Models have one detail level, so all of every model is pinned (130 MiB).
  - (a) Pin nothing (`r.RayTracing.NumAlwaysResidentLODs=0`): one line, no memory or load cost; saves no memory.
  - (b) Make a coarse level at load that is only ever the pinned fallback: pins little, adds memory and code.
  - (c) Raise the pool to 768 MiB: a larger package warns again.
- Recommendation: (a). Taken (DEC-316). None of the three lowers the memory in use.

## Q-391: How should a can light look without dark rings? (T-612) (status: Proposed (owner away: recommended taken))
- Context: the rings are the can's own black baffle and the upright edge of its trim (DEC-332).
  - (a) White baffle and a sloped trim edge. (b) Keep the black baffle, which real cans also come with, and only slope the edge. (c) Keep the model and call the rings correct.
- Recommendation: (a). Taken. Choosing the baffle's color per project would be a new option and was not built.

## Q-392: How should the splotches be taken off? (T-612) (status: Proposed (owner away: recommended taken))
- Context: the noise of Lumen's probes (DEC-331).
  - (a) Probes twice as far apart with four times the directions: the same rays. (b) Only more directions: about 9 ms more GPU time in the room of 24 fixtures. (c) Wait for the surface cache (T-664).
- Recommendation: (a). Taken. Fewer probes could soften contact shading on small things; none was seen in the model-heavy package.

## Q-416: Is a barn leaf's path in front of the doorway part of its zone? (T-659) (status: answered, DEC-356)
- Context: T-659 says the zone runs "to the top of the leaf for the leaf's area and to the top of the rail for the track's", and its Done-when asks for "an item just above the head in the leaf's path". Today the leaf's area is only the slid leaf (DEC-62 (5)). The leaf also passes in front of the doorway, from closed to slid. An item there, say just above the head, is hit and is not reported, at any height below the rail.
  - (a) The leaf's area is the whole way from closed to slid, sill to the top of the leaf; the rail is its own band over the track. An item within 3 3/4 in of the wall face in front of a barn door is then reported too.
  - (b) Keep the slid leaf as the leaf's area. Nothing new in front of the doorway except at the rail's height.
  - (c) Sill to the top of the rail over the whole track. Also reports what is between leaf and rail, where only the two hanger straps travel.
- Recommendation: (a).
- Answer (owner, 2026-12-24): "a".

## Q-417: Should the zone reach the top of the wheels? (T-659) (status: open)
- Context: the plan says the top of the rail, with an item just above the rail not reported. In the model the two 3 in wheels ride on the rail and reach 1 1/2 in above its top, and the end stops 1 in.
  - (a) The rail's top, as planned. (b) The wheels' top, 3 in above the rail's top; "just above" then means above the wheels.
- Recommendation: (a). The branch has it, as the plan says.

## Q-421: The Project tab's note says "then export again" (T-601) (status: open)
- Context: mockup 23 ends the Proposed list with "Guessed by ArchViz. Confirm them in the app, on the Constraints tab, then export again." Since T-666 the app exports after every change, so the last step is R, not an export.
  - (a) "... on the Constraints tab, then reload (R)." (b) Keep the drawn words.
- Recommendation: (a). Not taken: the branch has the drawn words.

## Q-422: How far should the mouse sensitivity go? (T-601) (status: open)
- Context: mockup 27 draws 1.0 in the middle of the slider and gives no ends.
  - (a) 0.2 to 5, logarithmic. (b) 0.1 to 1.9, even steps. (c) 0.25 to 4, logarithmic.
- Recommendation: (a). The branch has it (DEC-361); the ends are two constants in ArchVizSettings.cpp.

## Q-423: Is the opened group of the Proposed list as wanted? (T-601) (status: open)
- Context: mockup 23 draws the groups closed, with an arrow; no mockup draws one open. The branch shows the field at the left and its value at the right, indented under the row (target/T-601/2-project-open-1080.png).
  - (a) As built. (b) Another layout, which needs a mockup.
- Recommendation: (a). The branch has it (DEC-361).

## Q-426: Should the viewer start at 100% render scale with V-Sync on? (T-602) (status: open)
- Context: mockup 26 shows Epic, render scale 100%, field of view 90, full screen, V-Sync On. The host as built draws at the engine's own scale (73% to 75% at 1920x1080) with V-Sync off, and DEC-103's proposed budget (20 ms with 6 fixtures, 30 ms with 24) was measured so. The mockup may only show a state.
  - (a) Keep the host as built (DEC-368). (b) Start at 100% and V-Sync on, as drawn; at 100% Epic's worst view goes from 16.8 to 23.7 ms with 6 fixtures and from 27.0 to 38.1 ms with 24, over that budget (DEC-370). (c) Start as built but with V-Sync on.
- Recommendation: (a). The branch has it: nothing of the picture changes by itself.

## Q-436: What does sun by date and time need in the document? (T-603) (status: answered)
- Context: the plan asks this before any code: the document needs a site (latitude, longitude, time zone), a north bearing for the plan and a default date, all Proposed. None of them is in the document, the app or the Scene Package.
- Asked: (1) is there a site before the user adds one, and which values are Proposed; (2) how is daylight saving known; (3) where are the values entered; (4) from which north and to which side of the plan is the bearing measured; (5) what the viewer shows when it opens and when the clock mode starts; (6) what the default date is; (7) which solar position algorithm.
- Answer (owner, 2026-12-24, "All A"):
  1. No site until the user adds one; sun by date and time says a site is needed. Values the user types are stated, filled-in ones Proposed.
  2. The user picks a UTC offset (standard time) and a daylight saving rule (US/Canada, EU, none); the clock changes itself. No named time zones.
  3. Typed fields on the app's Project tab (latitude, longitude, offset, rule, north bearing, default date).
  4. North bearing: degrees clockwise from true north to the top of the plan. The Direction sliders stay measured from the top of the plan.
  5. The viewer opens on today's default sun; switching to clock mode starts at the default date, 12:00; "Default sun" in clock mode returns to that.
  6. Default date: month and day only, proposed June 21, computed for a fixed year.
  7. The NOAA solar calculator's method, with refraction, tested against NOAA's published calculator.
- The owner also approved the app mockup docs/mockups/31-site.svg: Site is its own section after Storey settings; south and west are negative; only the date is prefilled; an add button, later edits propose on Enter through the review bar; no Remove site control.

## Q-437: May the assistant set the site? (T-603) (status: answered)
- Spec: 6, 7. Q-436 does not say.
- As built: `set_site` is in the command set and the app, and is withheld from the assistant's tools (`agent_args/coverage.rs`).
- A: keep it withheld; the user types the site. B: give the assistant `set_site`; values it takes from the user's words are stated, others Proposed, and it goes through the same review.
- Recommendation: A. A guessed latitude or north gives a wrong sun that looks right.
- Answer (owner, 2026-12-24, "As recommended for both"): A. `set_site` stays withheld from the assistant.

## Q-438: Should the Controls tab say what T does by date and time? (T-603) (status: answered)
- Spec: 12.4. Mockup 27.
- As built: the keys are as mockup 27 draws them: "Hold, move the mouse: turn the sun", "Raise or lower the sun" (wheel), "Default sun" (Backspace). Nothing names the tap, and by date and time the mouse changes the time and the wheel the date.
- A: keep mockup 27. B: change the rows to "Tap: by date and time, or by direction", "Hold, move the mouse: move the sun", "Raise the sun, or change the date", "Default sun".
- Recommendation: B. Without it nothing on screen tells a user that T can be tapped.
- Answer (owner, 2026-12-24, "As recommended for both"): B. The four T rows as listed above (DEC-380).

## Q-456: May a model stop being scaled to the declared size? (T-616) (status: answered)
- Spec: 10.2 ("A mesh is normalized so its bounding box matches declared dimensions"; uniform scale free, non-uniform up to 2% permitted and logged). T-616 cannot be built without leaving it (DEC-396).
- Today: the import dialog fills width, depth and height from the file. A typed size that differs scales the file to it, one factor per axis, up to 2% apart. A variant made from a download is scaled to the page's figures the same way. The box used for the plan, clearances and collision is the declared size.
- Reading used below: the "box" of T-616 is the declared size, not the clearance zone around it.
- A: an import never scales a model. The declared size is only the box; the model keeps the file's size. No non-uniform scale anywhere and no setting that turns it on. The only scaling is the uniform "scale down" the user picks from the warning. The local generator still scales uniformly to its one known length, because its mesh has no size of its own.
- B: as A, but a difference of up to 2% per axis is still stretched to the box, as now.
- C: as A, plus a box in the import dialog, off at first, "Stretch to fit the size", for those who want the old behavior (the plan says "by default").
- Recommendation: A. It does what the task says with no new option, and it is what DEC-45 already chose for a manufacturer's file.
- Answer (owner, 2026-12-24, "all a on the model questions"): A.

## Q-457: Where does the warning for a larger model appear, and may it be left unanswered? (T-616) (status: answered)
- Spec: 10.2. The plan says the warning "offers" two things and does not say when.
- A: in the import dialog, before anything is proposed. It gives both sizes and two buttons, "Grow the box" and "Scale the model down"; Cancel is the only other way out. No document ever holds a model larger than its box. `import-model` on the command line refuses such a file unless told which of the two. "Add a variant" from a download says the same; growing is refused there when the footprint would no longer match (12.3).
- B: the import goes through, and the larger model is an advisory violation that stays, with both offers on it, until answered or acknowledged. This needs new commands to change a type's size and to replace its model, and the model sticks out of its collision box until then.
- Recommendation: A. It is smaller and adds no document state. If you want the dialog drawn first, say so and a mockup comes before the code.
- "Grow the box" raises only the sides the model exceeds. "Scale down" uses the one factor that brings the largest excess to the box.
- Answer (owner, 2026-12-24, "all a on the model questions"): A.

## Q-458: How much larger is "larger than its box"? (T-616) (status: answered)
- Spec: 10.2 names 2%, for non-uniform scale. The export already accepts a file within 2% of the declared size on each axis.
- A: more than 2% on any axis. Within that the model is stored at its own size, without a warning.
- B: any amount over, to the nanometer.
- C: more than 1/16 in on any axis.
- Recommendation: A. It keeps the tolerance already used, and a published size rounded to the inch or millimeter does not warn. On a 100 in machine it lets 2 in stand outside the box; if that is too much for clearances, take C.
- Answer (owner, 2026-12-24, "all a on the model questions"): A.

## Q-459: Where does a model smaller than its box sit? (T-616) (status: answered)
- Spec: 10.2, 6.3. Today every model has the box's size, so the question does not arise. The export, the app and the host place a model's footprint center at the box's center and its base at the box's bottom.
- A: by how the item is mounted. On the floor: centered, on the floor (as now). On a wall: its back against the wall, centered across, at the box's bottom. On a ceiling: its top at the ceiling, centered.
- B: as now for all. A wall item with a shallower model then stands off the wall by half the difference, and a shorter ceiling item hangs below the ceiling.
- Recommendation: A.
- Answer (owner, 2026-12-24, "all a on the model questions"): A.

## Q-460: May a model much smaller than its box be scaled up? (T-616) (status: answered)
- Spec: 10.2 ("Uniform scale is applied freely"). T-616 offers growing the box or scaling down only.
- Today: a file exported in the wrong units is corrected by typing the right size. Under Q-456 A a file that is far too large is corrected by "Scale the model down"; one far too small stays small in its box.
- A: no scale up. The file is fixed where it was made. glTF is in meters by its format and STEP states its units, so this should be rare.
- B: the dialog also offers "Scale the model up" (uniformly) when the model is smaller than its box on every side. It is beyond what the task asks.
- Recommendation: A.
- Answer (owner, 2026-12-24, "all a on the model questions"): A.

## Q-476: Is a new tool, `export_ifc`, wanted for the assistant? (T-655) (status: Proposed (owner away: recommended taken))
- Context: T-655 says "the MCP `export` tool offers it too, if T-583's rule allows". There is no `export` tool: spec 9.1 has export_dxf and export_scene_package, and offering IFC means adding a tool to that table.
  - (a) add `export_ifc`, which waits for the user's Confirm like the other two;
  - (b) leave IFC to the app and the CLI, as GLB is.
- Recommendation: (a). The task asks for it and nothing is written without Confirm.

## Q-491: Should a texture set have a name of its own? (T-618) (status: open)
- Spec: 10 (an Asset has a kind, hash, source, license and fidelity, no name). T-618 says "rename library assets".
- Today: the Textures tab lists a texture set under its material's name, or "Texture set 1a2b3c4d" if no material uses it.
- A: no name of its own; renaming the material renames the row. This is what was built.
- B: an optional name on the Asset, renamed on the Textures tab.
- Recommendation: A. Every import makes a material with the set, so a second name would mostly repeat it.

## Q-501: How many lights does a ceiling light grid have? (T-624) (status: Proposed (owner away: recommended taken))
- Spec: 8.5. T-624: "The distance to the walls plays no part in the spacing."
- Today (version 1): along each side of the room, as many lights as the spacing divides into the side (at least one), centered. So a light is only added while each wall keeps at least half a spacing.
- Proposed (version 2): along each side, as many lights as fit at exactly the spacing with every fixture clear of the walls (at least one), centered. What is left over is the distance to the walls, however small; a fixture may touch a wall and never crosses one.
- Example: 6 in can lights (7 1/4 in trim) at 4 ft.
  - 12 ft by 14 ft room. Today: 3 by 3 = 9 lights, 2 ft from the side walls and 3 ft from the end walls. New: 3 by 4 = 12 lights, 2 ft and 1 ft.
  - 9 ft side. Today: 2 lights, 2 ft 6 in from each wall. New: 3 lights, 6 in from each wall (the trim 2 3/8 in clear).
- Options:
  - (a) as proposed above;
  - (b) count the light's center only, so a fixture may stand half inside a wall. It is then reported as overlapping the wall, which blocks the commit;
  - (c) keep a stated smallest distance to the walls, as a new parameter. The task does not ask for one.
- Recommendation: (a).

## Q-502: What happens to the light grids a project already has? (T-624) (status: Proposed (owner away: recommended taken))
- Context: a grid's lights are derived again from its parameters at every change and when a log replays. A new rule applied to a stored grid would add and move lights nobody asked for.
- Options:
  - (a) the new rule is version 2 of the operator. A stored version 1 grid keeps the old rule, also when its room changes; editing one of its parameters applies it again at version 2, which the preview and the review show. A new version 1 grid is refused;
  - (b) every grid takes the new rule at once.
- Recommendation: (a).

## Q-511: Should a reload take the new file's size as the box? (T-620) (status: Proposed (owner away: recommended taken))
- Context: the box may have been read from the file at import (T-590). After an edit that makes the model smaller, the box is still the old size.
  - A: keep the box; ask only when the model is larger (DEC-454).
  - B: when the box was read from the file, set it to the new file's size.
- Recommendation: A. The box drives clearances and the plan; it changes only when the user says so.

## Q-526: Are the softer thin shadows under MegaLights acceptable? (T-672) (status: open)
- Context: with MegaLights on, the ray-traced shadows that the shop's tube lamps cast through the wire shelves lose the fine grid that the shadow maps drew (DEC-466).
  - (a) Keep it: long lamps cast soft shadows, and the frame is about 13 ms faster on the shop at 1920x1080.
  - (b) `r.MegaLights.DefaultShadowMethod=1`: MegaLights with shadow maps. It keeps their sharper shadows and pays their per-lamp cost again; not measured.
  - (c) MegaLights off (DEC-78).
- Recommendation: (a). The branch has it.

## Q-531: What should a door with no style do? (T-626) (status: Proposed (owner away: recommended taken))
- Context: a *Plain* door, or a styled one drawn plain because it does not fit, has no hinge, no slide and no kind. It is drawn closed and has no collision.
  - A: leave it: it does not open and is walked through.
  - B: give it collision. It could then never be passed.
  - C: swing it on the catalog's default hinge and side.
- Recommendation: A. Give the door a type to make it open.

## Q-532: Which door is the "sliding" one? (T-626) (status: Proposed (owner away: recommended taken))
- Context: the task lists swing, sliding, barn and garage doors. The only door styles are hinged, garage and barn; `slider_2` is a window.
  - A: the barn door is the sliding door.
  - B: a sliding (pocket or bypass) door style is added by a new task.
- Recommendation: A.

## Q-533: Should a barn door with no room to slide still open? (T-626) (status: Proposed (owner away: recommended taken))
- Context: it is drawn without its rail and listed. If it slides, its leaf runs into the corner wall or whatever is beside it.
  - A: it slides all the same.
  - B: it does not open, and so cannot be passed.
- Recommendation: A.

## Q-536: A change made in the 3D view still waits for the whole scene (T-674) (status: open)
- Context: the view rebuilds every element and uploads every vertex after each commit. On the shop (6.2 million triangles) that is about 2.5 s in a release build, with the window not answering. It was so before T-674, only longer. Items of the same type each hold their own copy of the model's triangles.
  - (a) Upload each model once and draw it once for each item (instancing), so a change writes only what changed. It changes the renderer, picking and section cuts.
  - (b) Keep the unchanged elements' vertex buffers between commits, one buffer for each element. Smaller change; the first load is unchanged.
  - (c) Leave it.
- Recommendation: (a), as its own task. It also lowers memory use and the first load.

## Q-541: Should a hinged door's frame follow its material? (T-627) (status: Proposed (owner away: recommended taken))
- Context: the frame and casing are painted wood by default. A door given veneer or steel keeps a painted frame.
  - A: only the leaf follows.
  - B: the frame and casing follow too.
- Recommendation: A, a painted frame around a wood or steel door being common.

## Q-542: Should a default door show its finish's color in the app's 3D view? (T-627) (status: Proposed (owner away: recommended taken))
- Context: DEC-484.
  - A: no: doors keep the door color until a material is picked.
  - B: yes, as windows show white frames (T-623).
- Recommendation: A, until the owner says the app should look more like the viewer.

## Q-543: Should brushed steel stay as a finish? (T-627) (status: Proposed (owner away: recommended taken))
- Context: the task asked for a metal default. The owner's garage photo is white painted steel, so that is the garage default.
  - A: brushed steel stays pickable, and on the garage track.
  - B: only the three default finishes.
- Recommendation: A.

## Q-546: Should a command be able to make a demoted Align driving again? (T-682) (status: Proposed (owner away: recommended taken))
- Context: a commit can also demote a Measured Align (a set value of higher authority that pulls its two references apart by less than 1/4 in). An Align has no value, and only SetConstraintValue changes a status, so no v1 command can restore it. `inverse` now returns `NotRestorable` naming it. Undo restores it exactly. Nothing in the app calls `inverse`.
  - A: leave it: there is no inverse delta for such a commit, and Undo is the way back.
  - B: add a SetConstraintStatus command, which also lets the user make an Align driving again.
- Recommendation: A, until a user needs to change an Align's status.

## Q-551: Should the garage door hang on the inside face of the wall? (T-628) (status: Proposed (owner away: recommended taken))
- Context: DEC-63 kept the whole door within the opening. The owner's photo shows the door and tracks on the wall's inside face.
  - A: on the face, and in the reveal only when there is no headroom (DEC-492).
  - B: always in the reveal; the tracks then come out of the wall above the head.
- Recommendation: A.

## Q-552: Where does the torsion bar go with little headroom? (T-628) (status: Proposed (owner away: recommended taken))
- Context: under about 11 1/2 in over the head, a panel on the bend passes where a bar over the head would be.
  - A: at the back of the tracks, as low headroom kits do.
  - B: leave it out.
- Recommendation: A.

## Q-553: Should a change of ceiling show on the door with no other change? (T-628) (status: Proposed (owner away: recommended taken))
- Context: the track now depends on the ceiling over it, so lowering or removing a ceiling changes the door's model at the next export. The door clearance report (DEC-62) still reserves 12 in over the head, whatever the ceiling.
  - A: leave the report as it is.
  - B: make it follow the track.
- Recommendation: A, since it is advisory.

## Q-556: Should the barn pull count in the door clearance zone? (T-681) (status: Proposed (owner away: recommended taken))
- Context: the zone reaches the leaf's face. The pull stands 1 5/8 in past it.
  - A: leave the zone; the reports stay as they are (DEC-500).
  - B: widen a barn door zone by the pull, which can list new advisory violations.
- Recommendation: A.

## Q-557: Which side of a barn leaf has the pull and the meeting braces? (T-681) (status: Proposed (owner away: recommended taken))
- Context: the owner's photo has both on the right; a door may slide either way.
  - A: the side away from the slide, so it leads as the door closes.
  - B: always the right side seen from the room.
- Recommendation: A.

## Q-558: Should the hinges of a hinged door be satin nickel too? (T-681) (status: Proposed (owner away: recommended taken))
- Context: the photo shows the knob only; the hinges and knob share one slot.
  - A: satin nickel for both, the usual set (DEC-498).
  - B: a second slot, so the hinges stay black.
- Recommendation: A.

## Q-559: Should a barn leaf have a pull on its wall face? (T-681) (status: Proposed (owner away: recommended taken))
- Context: the photo shows the front only; the leaf stands 2 in off the wall.
  - A: front only.
  - B: a flush pull on the back as well.
- Recommendation: A.

## Q-560: Are garage ribs on both faces? (T-681) (status: Proposed (owner away: recommended taken))
- Context: the owner's photo is from inside. A viewer may stand on either side.
  - A: both faces alike (DEC-499).
  - B: grooves inside and raised panels outside.
- Recommendation: A.

## Q-516: Where does the app let the user give a fixture its IES file? (T-643) (status: Proposed (owner away: recommended taken))
- Context: T-643 says "importing an IES file stores it as an asset" and names no control. A control in the app needs a mockup the owner reviews.
  - (a) the command and the CLI subcommand now; the app control as its own task with a mockup;
  - (b) a button in the fixture inspector now, without a mockup review.
- Recommendation: (a). Taken: the app has no control until the owner asks for the task.

## Q-561: Do lights switched off stay off over a reload? (T-625) (status: Proposed (owner away: recommended taken))
- Context: the document has no switch, so selections.json cannot hold it.
  - (a) every load starts with the lights on, as doors start closed;
  - (b) the viewer remembers them over R, not over a restart.
- Recommendation: (a). "On by default" holds after every load.

## Q-562: Which lights does E on a ceiling switch? (T-625) (status: Proposed (owner away: recommended taken))
- Context: the package does not name a light's room or how its item is mounted.
  - (a) the catalog fixtures under the surface; a roof over two rooms without ceilings switches both together;
  - (b) every light under the surface, desk and floor lamps too;
  - (c) the export names each ceiling's lights in scene.json, by room and mounting.
- Recommendation: (a). A ceiling-mounted light of another kind (an imported pendant) is not switched; (c) would cover it, and rooms under one roof.
