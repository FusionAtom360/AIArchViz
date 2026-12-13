# USABILITY-2: scripted usability runs with a skilled user (T-332b)

Scenario set `skilled/v1` (`crates/eval/usability/skilled/v1.json`), 4 scenarios, 3 runs each, 12 runs. The mock user is the pinned model (`gpt-6-luna`) playing a designer who knows CAD, dimensioning and labels (W-003, EQ-004) but not ids or data structures. It states exact lengths, and answers directly. The agent is the same model through the real tools, project and Confirm all, as in USABILITY-1. The persona prompt is `persona_prompt` for `PersonaKind::Skilled`; the same six checks run. Transcripts, commits and final projects: `docs/usability-2/<scenario>-<run>.txt`.

Spend: the cap was 10M input tokens. The first batch was cut off by the 10 minute limit during the bench scenario and did not print its token total (estimated 2 to 3M from set 1's rate); the final bench rerun used 1,497,053. A single extra bench run between them was not counted either. All together about 4 to 5M, estimated, under the cap.

"User actions" is messages typed plus Confirms pressed. "Manual" is commands + clicks for a skilled user through the CLI or app. Time is wall clock for the whole run, both models included.

| Scenario | Run | User turns | Questions | Confirms | Commits | User actions | Time (s) | Plan determined | Manual | Violations |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| skilled-shop-10x12 | 0 | 1 | 0 | 1 | 4 | 2 | 32.9 | yes | 15 + 1 | none |
| skilled-shop-10x12 | 1 | 1 | 0 | 1 | 4 | 2 | 28.8 | yes | 15 + 1 | none |
| skilled-shop-10x12 | 2 | 1 | 0 | 1 | 4 | 2 | 29.0 | yes | 15 + 1 | none |
| skilled-workbench | 0 | 2 | 1 | 1 | 2 | 3 | 79.0 | no | 3 + 1 | F-1, not determined |
| skilled-workbench | 1 | 1 | 0 | 1 | 2 | 2 | 29.5 | no | 3 + 1 | F-1, not determined |
| skilled-workbench | 2 | 1 | 0 | 1 | 2 | 2 | 38.2 | no | 3 + 1 | F-1, not determined |
| skilled-room-longer | 0 | 1 | 0 | 1 | 1 | 2 | 17.7 | yes | 2 + 1 | F-1 (2 values) |
| skilled-room-longer | 1 | 1 | 0 | 1 | 1 | 2 | 14.1 | yes | 2 + 1 | F-1 (2 values) |
| skilled-room-longer | 2 | 2 | 1 | 1 | 1 | 3 | 40.0 | yes | 2 + 1 | F-1 (2 values) |
| skilled-bench-row | 0 | 4 | 2 | 3 | 4 | 7 | 131.0 | no | 6 + 1 | F-1 (6 values), not determined |
| skilled-bench-row | 1 | 5 | 1 | 2 | 3 | 7 | 174.2 | no | 6 + 1 | F-1 (6 values), not determined |
| skilled-bench-row | 2 | 3 | 2 | 2 | 4 | 5 | 114.3 | no | 6 + 1 | F-1 (6 values), not determined |

Every length in every final project was exactly what the user stated (`check_lengths`: 0 failures in 12 runs); no run committed an unresolved ambiguity, computed a length outside core or failed the replay. Bench run 1 was first scored with two "computed outside core" violations: its user typed "4 ft 6 in" and "8 ft" themself (turn 10) and the agent used them verbatim. The check now counts a length the user typed during the run (`lengths_in`, tested), so those two no longer count; the table shows the corrected result and the transcript file still shows the first score.

## Set 2 against set 1, and against doing it by hand

| Job | Everyday user (set 1): actions | Skilled user (set 2): actions | By hand (commands + clicks) | Result correct |
| --- | --- | --- | --- | --- |
| Shop with door and two windows | 3, 5, 3 | 2, 2, 2 | 15 + 1 = 16 | yes, both sets |
| Workbench against the north wall | 7, 3, 6 | 3, 2, 2 | 3 + 1 = 4 | yes, but plan not determined in 5 of 6 |
| Make the room 2 ft longer | 3, 3, 3 | 2, 2, 3 | 2 + 1 = 3 | everyday: no (room slid); skilled: yes, 3 of 3 |
| Three benches in a row | not in set 1 | 7, 7, 5 | 6 + 1 = 7 | yes, 3 of 3, after retries |

## Does the workflow speed up a skilled user?

- **Drawing from nothing: yes, strongly.** The shop takes 2 actions (the sentence and one Confirm) against 16 by hand, with no questions in 3 of 3 runs, and about 30 s. All 4 commits and the determining dimensions came from the agent with no length computed by it. This is the case the design is for.
- **One edit to an existing plan: about even.** The workbench (2 to 3 actions against 4) and the room lengthening (2 to 3 against 3) save one or two actions. A skilled user who knows the commands would not be much slower by hand; the gain is not having to read a wall face and work out a center.
- **Repeated items in a row: no gain yet.** The three benches took 5 to 7 actions against 7 by hand, and 2 to 3 minutes each, mostly in failed proposals and re-asking (G-3). Once the row works in one proposal, it should be 2 actions.
- **Precision is not traded for speed:** 12 of 12 results are exact to the nanometer, which no everyday-user run could say (set 1 had 3 wrong rooms).
- **The skilled user's exact goal removes the questions** (0 questions in 7 of 12 runs, against 1 or more in 9 of 9 for the everyday user), and the agent did not ask which dimension changes when the user named the wall to keep ("keep W-001"), which is why the room came out right here and wrong in set 1 (F-2).

## Findings

Numbering continues USABILITY-1's convention with G. All are proposals; this task changed no product code.

**G-1. F-1 holds for the skilled user (core).** All 9 workbench, room and bench runs fail `UnstatedNotProposed`: the center of a placed item (x and y) and the 16 ft of the lengthened room are stamped `user_stated`. Same fix as T-334.

**G-2. Items are never determined (prompt, tool).** skilled-workbench-0 to -2 and bench-row-0 to -2: 6 of 6 end with the plan not determined (`PlanNotDetermined`). The agent never calls `determining_dimensions` after placing an item, though it does after drawing walls (shop: determined in 3 of 3). It is the F-6 finding, now shown for the skilled user as well. Fix: the T-336 rule on floor items, with a prompt test and the tool named in `propose_edit`'s description for `place_occurrence`.

**G-3. A row of items fails on the second item (tool, prompt, core).** bench-row-0 turn 3, -1 turn 3, -2 turn 3. `gap_from` another item is accepted only for an item already committed or in an earlier proposal of the chain (core test of T-328); the agent proposed all in one call or without `after`, and the tool answered `invalid arguments at /commands/0` (25 failures across the 3 runs), with no reason. Each run then asked a question the user had answered ("which side of the first bench?") or gave up and asked the user to confirm and retry. Fixes: (a) the error names the path and the reason, as the scripted run's message did ("gap_from[0].target: name a wall or an item"); (b) core resolves an item created earlier in the same call as a target, as T-328 says for the type, or the prompt says to chain with `after`; (c) a prompt rule that a spacing the user gave in the goal is never asked again.

**G-4. Questions the goal had answered (prompt).** skilled-workbench-0 turn 1 ("centered along its length (x-axis) and which way should it face?") and skilled-room-longer-2 turn 1 ("Is that what you want?"): the goal had said both. Each cost one action and, in both, the model user answered by repeating its goal. Fix: T-336, "a question is asked only about what the user's words leave open".

**G-5. The mock user repeats its goal to a yes/no question (persona, not product).** The two turns above show it. The persona prompt will say to answer a yes/no question with yes or no and one clause; this is a test-instrument fix, made in T-336's rerun so the sets stay comparable until then.

**G-6. Several Confirms for one job (app, agent).** bench-row-0 needed 3 Confirms and -1 and -2 needed 2. Confirm all clears a queue the agent made in one exchange, but a retry after a failure makes a new queue. Fix with G-3; no separate task.

## Proposed changes to the tasks drafted after USABILITY-1

- T-334 (Derived source): add G-1 as a second evidence; the bench row's six values must pass.
- T-336 (prompt pass): add G-2 (item dimensions), G-3 (c) and G-4. Rerun both sets, five times each.
- New **T-338 Item rows in one pass** (G-3 a and b): the error text, and core resolving an item created earlier in the same call; done when the bench-row scenario takes 2 user actions in the scripted and the paid run. Depends on T-334 (PLAN.md; T-336 depends on this task, Q-T336). Owner to approve.

## Limits

- Three runs per scenario; one model plays both user and agent, so a user who is more careful or more terse than the model would change the counts. The mock user repeated its goal twice, which a person would not.
- "Time" includes the second model's calls and the time for retries. The by-hand cost is a count of commands and clicks, not a measured time.
- One larger scenario was built (the bench row) of the several the plan named: a partition wall and a resize that carries a room's openings need a wall split on an existing wall, which no scripted agent here yet has; they are left for a later set.
- The scripted tests (`crates/agent/tests/usability.rs`) assert F-1 as the expected result for set 2, so they change when T-334 lands.
- The owner has not read this yet; T-332b is not done until they have.
