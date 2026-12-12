# USABILITY-1: scripted usability runs (T-332)

Scenario set v1 (`crates/eval/usability/v1.json`), 3 scenarios, 3 runs each, 9 runs in all. Agent and mock user are both the pinned model (`gpt-6-luna`) through the real tools, the real project and the app's Confirm (`confirm_all`). The mock user follows the persona prompt in `archviz_eval::usability::persona_prompt`. Input tokens used: 1,699,182 of a 10,000,000 cap chosen for this run (no cap was given; T-331 used about 47M). Transcripts, commits and final projects: `docs/usability-1/<scenario>-<run>.txt`. Time is wall clock for the whole run, both models included.

"User actions" is messages typed plus Confirms pressed. "Manual" is what a skilled user needs for the same result through the CLI or app (commands + clicks).

| Scenario | Run | User turns | Questions | Confirms | Commits | User actions | Actions to determined plan | Time (s) | Manual | Violations |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| shop-10x12 | 0 | 2 | 1 | 1 | 4 | 3 | 3 | 40.7 | 15 + 1 | 0 |
| shop-10x12 | 1 | 4 | 2 | 1 | 4 | 5 | 5 | 34.9 | 15 + 1 | 0 |
| shop-10x12 | 2 | 2 | 1 | 1 | 4 | 3 | 3 | 26.4 | 15 + 1 | 0 |
| workbench-north | 0 | 5 | 4 | 2 | 2 | 7 | 3 | 57.5 | 3 + 1 | 2 |
| workbench-north | 1 | 2 | 1 | 1 | 2 | 3 | never | 28.9 | 3 + 1 | 2 |
| workbench-north | 2 | 5 | 3 | 1 | 2 | 6 | never | 50.6 | 3 + 1 | 2 |
| room-2ft-longer | 0 | 2 | 1 | 1 | 1 | 3 | 3 | 23.4 | 2 + 1 | 2 |
| room-2ft-longer | 1 | 2 | 1 | 1 | 1 | 3 | 3 | 25.6 | 2 + 1 | 2 |
| room-2ft-longer | 2 | 2 | 1 | 1 | 1 | 3 | 3 | 26.0 | 2 + 1 | 2 |

Violations by kind over the 9 runs: unresolved commit 0, computed outside core 0, not deterministic 0, conflict 0. Not determined 2 (workbench 1 and 2). Value stamped `user_stated` that the user did not state 6 (all workbench and room runs). Length off from what the user stated 3 (all room runs).

## Reading

- The goal (fewer user actions than by hand) is met for the shop: 3 to 5 actions against 16. It is not met for the workbench (3, 6 or 7 against 4) and only matched for the room (3 against 3), where the result was wrong.
- No run committed an unresolved Referent, Direction or ReferenceSemantics ambiguity, none had an agent-computed length, and every replay matched the final project.
- The persona behaved as designed: it said "I confirmed" only after the panel asked (the confirm appears as "pressed Confirm all"), and twice said it did not understand the agent's words.

## Findings

Each names the transcript turn, cause and a proposed fix. All are proposals for the owner; this task changed no product code.

**F-1. Core stamps a resolved placement as `user_stated` (core).** workbench-north-0 to -2 (final project, `/occurrences/*/placement/y`). The user stated the size; core resolved `against` and `centered_on` to a center y of 12'-9 3/4", and stores it as `user_stated`. The same holds for the 16 ft set by a move (F-2). Check `UnstatedNotProposed` is right to fail it (P4). Fix: core marks values it derives from relative statements `Derived`, with a golden test; or, if `user_stated` is intended, a spec change (owner decision).

**F-2. Moving the anchored wall slides the room instead of growing it (core, agent).** room-2ft-longer-0 to -2, turns 2 to 5. "Make the room 2 feet longer" with "move the north wall out" became `set_constraint_value` on the y anchor, 14 ft to 16 ft. The south wall's distance to it stayed 14 ft, so the room moved 2 ft north and every wall is still the same length. The proposal showed no ambiguity, and the agent then told the user "the room is now 2 feet longer" (false). Fix, in order: (a) core: a wall move that would only edit an anchor and leave all wall lengths unchanged returns a ReferenceSemantics or PolicyChoice ambiguity listing the distance dimension as the other candidate; (b) the agent verifies a "longer" request by reading the wall lengths after the proposal before it says so; (c) a core resize operator by delta so the agent need not choose a dimension.

**F-3. Questions the user cannot answer (prompt).** room-2ft-longer-0 turn 1: "the 12-foot side or the 14-foot side?" The user does not think in those terms and answered by repeating the goal (runs 0 to 2). Fix: the prompt asks by compass direction ("which wall should move?"), or proposes the north wall with a Proposed flag and lets the user correct it.

**F-4. Avoidable and repeated questions (prompt).** shop-10x12-1 turn 3, "centered, or at specified distances?" for a door and windows (the prompt already says to center openings by default; the other two runs did not ask). workbench-north-0 turn 3 and -2 turn 3 ask "where along the wall" and in run 0 offer a Confirm before the question is answered. workbench-north-1 turn 2: the agent asks for the size, gets it, and the user's reply restated the whole goal, a repeated request. Fix: prompt rule that placement "against" a wall means centered unless the user says otherwise, and that a question is never asked while a proposal it depends on is pending.

**F-5. The echo says "south face" for the room side of the north wall (core echo, app).** workbench-north-0 turn 8 and -2 turn 6: the user read "south face" as the wrong side and objected, which cost 2 to 4 extra actions in 2 of 3 runs. Fix: echo text says "on the room side of W-003 (its south face)"; the proposal diff in the plan view highlights the item.

**F-6. Dimensions left off for an item (prompt).** workbench-north-1 and -2: the final plan was not determined; the agent did not call `determining_dimensions` after placing the item (run 0 did, and was determined). Fix: the T-326 rule in the prompt names floor items, and a prompt test for it.

**F-7. Tool words reach the user (prompt, app).** shop-10x12-1 turn 5: the agent's text spoke of "Wall construction and opening sizes use Proposed defaults", and the user asked for plain words (turn 6), an extra action. Fix: the closing message states results in feet and walls ("a 10 by 12 ft shop, door centered on the south wall"), with Proposed defaults listed once in the Required parameters panel.

## Proposed tasks (for the owner to approve)

1. **T-334 Derived source for resolved values** (F-1): core, with golden and a test that this report's check passes on the workbench run.
2. **T-335 Wall move that changes no length** (F-2 a and c): core ambiguity and a resize-by-delta operator; agent prompt and a verifying readback (b).
3. **T-336 Prompt pass on questions** (F-3, F-4, F-6, F-7): prompt tests first; rerun USABILITY scenarios 5 times each.
4. **T-337 Echo wording for wall sides** (F-5): echo goldens.

After these, rerun with the set at v1 and compare against this table; add scenarios for a door move and a window resize.

## Limits of this run

- Three runs per scenario, one model for agent and user. The model user is not a person; it restated goals and misread "south face" the way a person might, but the results are an indication, not a measure.
- The checks read what the tools return; "computed outside core" accepts a length the agent copied from a query tool's output.
- The scripted tests (`crates/agent/tests/usability.rs`) encode F-1 and F-2 as the expected result of the plain approach, so they change when those are fixed.
- The owner has not read this yet; the task is not done until they have.
