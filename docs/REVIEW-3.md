# REVIEW-3: Phase 3 (Agent)

- Date: 2026-12-09
- Reviewed: `phase-2..1dc46f5` (T-301 to T-308), against spec 3.1, 8.3, 8.7, 9.1 to 9.8, S-5.
- Nothing was fixed. This file is the only change to the repository.
- Line numbers are as of `1dc46f5`.

## Summary

| Severity | Count |
| --- | --- |
| Critical | 0 |
| High | 6 |
| Medium | 8 |

Nothing found commits without the user's Confirm, writes outside the project folder, or leaks the key. The main gaps are in what the agent and the user are told before a commit, and in two 9.8 and 9.7 requirements that the tests measure differently from the spec.

"Probe" below means a throwaway program outside the repository that called `tools::call` and `Shared::confirm` on projects built from the shipped scenes.

## High

### H-1 The agent and the user are told that something is wrong, but not what

- `crates/core/src/edit_tools/mod.rs:87` (`ProposalResult`), `:288` (`summarize`); `crates/app/src/agent_ui.rs:52`; `crates/cli/src/host.rs:140` (`PendingProposal`).
- 8.3 says a proposal returns diff, constraint status, violations, ambiguities and flags. The tool returns counts only. The T0 tools read the committed document, so nothing can read them afterwards.
- 8.7 (b) MUST offer each alternative absorber with its resulting dimensions, and 8.7 (c) MUST name each candidate constraint so the agent can ask. The agent gets `{"kind":"reference_semantics","candidates":2}`, with no ids or names, so it cannot ask a useful question or fill `edit` or `absorb`.
- Probe: moving EQ-001 10 ft east gave `blocked: true, violations: 1`. The echo did not mention a violation, and `list_violations` then returned `blocks_commit: false, total: 0`.
- The app panel shows only the echo. Confirm is enabled on a blocked proposal (`agent_ui.rs:68`): probe `confirm` succeeded, and the commit then failed with "unacknowledged violations, conflicts or ambiguities block commit". The user never sees violations, flags or policy alternatives before confirming a proposal that does commit.

### H-2 An approximate move cannot be flagged Proposed (9.2 MUST)

- `crates/core/src/command.rs:106` (`Motion`), also `SetConstraintValue`; `crates/agent/src/lib.rs:48`; `crates/eval/cases/dev.json` dev-09 to dev-12 and dev-23.
- 9.2: the agent MUST propose one specific value flagged Proposed and MUST NOT commit it silently. `Motion` and `SetConstraintValue` carry no source, and core never raises a Magnitude ambiguity. "Move the lathe about 6 inches" produces the same command, echo and log entry as "move it 6 inches".
- The system prompt asks for "marked as Proposed", which the model cannot do for a move. The evaluation expects the plain delta, so it counts this as correct.
- The same line of 9.2 says a PolicyChoice may be committed only as Proposed values (`crates/core/src/proposal.rs:479`). Probe: a move with a policy choice committed as a plain `set_constraint_value`.

### H-3 The agent computes coordinates (P2, CLAUDE.md hard rule)

- `crates/core/src/command.rs:63` (`CreateNode`) and the other commands that take points; `crates/agent/src/lib.rs:58`.
- P2: the agent supplies user-stated values verbatim, and deterministic code computes every coordinate.
- The prompt tells the model to convert feet and inches to integer nanometers itself ("5 feet is 1524000000"). Nothing checks the result against the user's words except the user reading the echo.
- `create_node`, `place_occurrence` and the outline commands take absolute x and y. No tool returns coordinates (9.8), so "add a wall 4 ft north of W-007" can only be done by the model inventing them.
- This needs a spec-level decision (a QUESTIONS entry), not only a code change.

### H-4 Export results are not bounded (9.8, T-301)

- `crates/cli/src/tools.rs:757`; `crates/cli/src/export.rs:56` (`files`).
- `commit_proposal` on a confirmed export returns every file with its SHA-256, unpaged.
- Probe: 5,738 bytes for the shop (38 files); **74,421 bytes** with 500 occurrences (502 files), against a bound of 8,192. That is about 25,000 of the agent's 28,000 request tokens in one result, and the chat then fails with TooLarge.

### H-5 A 500-element project is not shown to be workable in 32K tokens (9.8 MUST)

- `crates/agent/src/lib.rs:53`, `:320` (`fit`), `:335`; `crates/core/src/query/tests.rs:378`.
- The only 500-element test checks the size of each page. No test runs the agent loop on such a project.
- Probe: listing 500 occurrences with `find_entities` takes 19 pages, about 48,900 tokens. Tool definitions take another 8,600. `fit` never cuts the exchange in progress, so the request ends in `TooLarge`.
- The system prompt prescribes exactly this listing when a shortened name matches nothing, because `resolve_reference` matches whole names only.

### H-6 The "85% correct in every run" metric measures something weaker (9.7, S-5)

- `crates/eval/src/runner.rs:107` and `:127`; `crates/eval/src/report.rs:23`.
- 9.7 and T-308 require at least 85% of cases to be correct in every run. The runner takes the lowest single-run accuracy. With five runs each failing a different 15% of cases, it reports 85% while only 25% of cases are correct in every run.
- DEC-32 still passes under the strict reading: the held-out runs failed 1, 0, 2, 0 and 3 cases, so at least 44 of 50 (88%) were correct in all five. The report does not state that figure, and a later model or prompt could pass wrongly.

## Medium

### M-1 Nothing enforces "no commit with an unresolved Referent or Direction" (9.2)

- `crates/core/src/query/resolve.rs:239` and `:505`; `crates/cli/src/tools.rs` (`propose_edit`).
- The ambiguity is advice in a query result. It is not tied to any proposal, so after `resolve_direction` reports two senses, `propose_edit` with either one gives an unblocked proposal. Only the system prompt and the user's reading of the echo stop it. MCP clients do not get that prompt, and DEC-32 says the numbers say nothing about them.

### M-2 The data-egress disclosure leaves out names (9.5 MUST)

- `crates/agent/src/lib.rs:25`.
- It lists "labels, types, dimensions, selection and view". Project, space, datum, material and element type names, asset source URLs and echo text are also sent. The test only checks that the constant is shown.

### M-3 Agent and chat commits are all logged as actor `mcp`

- `crates/cli/src/tools.rs:769`; `crates/app/src/session.rs:193`.
- A commit made by the user's Confirm on a chat proposal, or by the built-in agent, is recorded as `mcp`. The log cannot show who made a change (P6).

### M-4 The confirmed text omits the state of the proposal (9.4)

- `crates/cli/src/host.rs:140`; `crates/app/src/agent_ui.rs:52`.
- Separate from H-1: even with counts only, `PendingProposal` drops `blocked`, `provisional` and the violation count, so the panel could not show them. "Confirm commits this." is shown for a chat proposal that cannot commit.

### M-5 Eval results are recorded for set version 2; the set is now version 3

- `docs/DECISIONS.md` DEC-32 and DEC-33.
- Only one development case changed, and the owner approved not re-running. Recorded so it is not lost: the shipped set has no recorded result.

### M-6 Done when lines that rest on ignored tests

- `crates/agent/tests/live.rs:103` (T-306: three scripted edits and a clarifying question) and `crates/agent/tests/eval.rs` (T-308) need the stored key and are ignored. `cargo xtask check` does not run them. T-306's "no key appears in logs" is covered by `tests/openai.rs`, which does run.

### M-7 MUSTs and Done when lines with no test

| Requirement | State |
| --- | --- |
| 8.3 the proposal returns diff, violations, ambiguities, flags (through the tool) | no test; not implemented (H-1) |
| 8.7 (b), (c) alternatives and candidates reach the agent | no test; not implemented (H-1) |
| 9.2 MUST NOT commit unresolved Referent or Direction | no deterministic test; model behaviour only (M-1) |
| 9.2 MUST ask the user on a blocking ambiguity | only the ignored live and eval tests; `agent.rs` checks the prompt text |
| 9.2 approximate values flagged Proposed, never committed silently | no test; not implemented for moves (H-2) |
| 9.2 PolicyChoice committed only as Proposed | no test; not implemented (H-2) |
| 9.5 the key is never stored in the project file | no test reads the project folder after a chat |
| 9.7 at least 85% of cases correct in every run | tests check the per-run minimum instead (H-6) |
| 9.8 every tool result is bounded | T0 and proposals tested; export results not (H-4) |
| 9.8 500-element project workable in 32K | no test (H-5) |
| T-308 thresholds | recorded in DEC-32 by hand; no test that runs by default |

Done when lines checked and covered: T-301 (bound, paging, untrusted marker), T-302 (view context, mirrored, diagonal, each ambiguity kind), T-303 (golden echo for every command kind in `echo.rs` `one_rendering_per_command_kind`; no commit without confirmation), T-304 (binary harness and fuzz; the Claude Code call is gate G-15), T-304b, T-304c, T-305, T-307 (injection cases, path confinement), T-307b.

### M-8 A destination can reorder the text the user confirms

- `crates/cli/src/tools.rs` (`confine`), `crates/cli/src/exports.rs` (`Job::echo`).
- `confine` refuses control characters, but not Unicode format characters such as U+202E. The echo prints the destination unescaped, so an export path can display differently from the file written. It still cannot leave the project folder. Found by reading, not run.

## Determinism

No difference found.

- DXF, GLB and Scene Package were exported twice from each of the `shop`, `l-room`, `names` and `dims` projects: all files identical (40, 16, 9 and 13 files).
- Each project was rebuilt from scratch: identical.
- Each was rebuilt three more times with every consecutive run of `create_node`, `create_material`, `create_element_type` and `create_datum` log lines shuffled: identical. Walls and occurrences were not reordered, because their labels follow creation order by design.
- Not covered: tool and proposal results through a running app, and exports confirmed through the app (they call the same `export` function).

## Searches with no finding

- No `f32` or `f64` in `crates/core`.
- No `unwrap`, `expect` or `panic!` on a non-test path in the Phase 3 modules; indexing there is on values the code built itself.
- No unordered map reaches output; results use `BTreeMap`, `BTreeSet` or an explicit sort.
- The proposal id is derived from its content and base version, so an agent cannot swap the commands behind an echo the user is about to confirm.

## Closure (2026-12-10)

Checked at HEAD ea8f40c (T-390). `cargo xtask check` passes. Closure is taken from the PROGRESS.md rows and the passing check, not from a second full audit.

| Finding | Closed by |
| --- | --- |
| H-1 | T-380, T-381 |
| H-2 | T-382 (Q-117, DEC-34) |
| H-3 | T-383 (Q-118, DEC-36) |
| H-4 | T-384 |
| H-5 | T-385 (Q-119, DEC-37) |
| H-6 | T-386 |
| M-1 | T-387 (Q-116, DEC-35) |
| M-2 | T-388 |
| M-3 | T-388 |
| M-4 | T-381 |
| M-5 | T-390 (set version 4, DEC-38) |
| M-6 | T-389; T-390 for the thresholds |
| M-7 | T-380, T-382, T-384, T-385, T-386, T-389 |
| M-8 | T-388 |

Limits that remain after the fixes:

- M-1: a proposal is held only after an ambiguous resolve call. A model that never calls a resolve tool is not held (T-387).
- H-3: core parses the text the model wrote, not what the user said. The echo and Confirm are the check (Q-118).
- M-6: the live and evaluation tests still need the stored key and are ignored. The thresholds are recorded by hand in DEC-38.
- Several Phase 3 PROGRESS.md rows say the running app window was not looked at.
