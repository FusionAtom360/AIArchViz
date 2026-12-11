# Phase 3 owner feedback (2026-12-11)

Source: an owner session with the built-in agent (12 x 14 ft room, door, window, bed, slab, ceiling). Triage only: no spec text is changed here. Items that touch the spec are in Q-124 (docs/QUESTIONS.md). Proposed tasks need owner approval before entering docs/PLAN.md.

## What the transcript shows

- About 30 user turns for one room. Roughly half were "I confirmed", answers to questions with an obvious answer, or coordinates the user had to compute.
- The agent stopped after every committed step because it cannot see a proposal commit until told, and it cannot chain proposals that depend on each other.
- Walls were created with node positions only. Dimensions and an anchor to the origin were added after the user asked, and then to all four walls rather than the two that determine a rectangle.
- Door and window "center of wall" failed to resolve three times; the agent fell back to asking for an offset. The bed (against a wall, 3 ft from another) could not be placed without raw coordinates, and a placement the user gave overlapped walls.

## Items

| # | Feedback | Class | Spec | Proposed handling |
|---|----------|-------|------|-------------------|
| 1 | Origin datum should exist by default | Bug/default | 6.1 datum "at least one per axis is REQUIRED" | New project creates origin datums on both axes; Draw walls no longer creates them. Needs Q-124 (a) only if existing projects must migrate. |
| 2 | Agent proposals not visible in 2D before confirm | App | 9.4, DEC-28, T-304b | Draw the pending proposal's diff as a ghost overlay in the plan view (new entities dashed, moved ones both positions). |
| 3 | Optional auto-confirm; several dependent changes per run | Spec change | 9.4 `auto_commit_unambiguous` excludes Proposed values and consequence moves | Q-124 item 1. |
| 4 | Agent needs "I confirmed" every step | Agent/host | 8.3, 8.4, 9.4 | Q-124 item 1, plus: `commit_proposal` blocks (bounded wait) or the app notifies the agent on Confirm, so no user message is needed. |
| 5 | Agent places walls by length but does not dimension or anchor them | Agent prompt/tools | 7.3, 8.6; P1 (dimensions drive) | Prompt rule plus a tool: when it creates geometry, also propose the dimension constraints that determine it. Evaluation cases for it. |
| 6 | Agent unaware of under-dimensioning, or does not treat it as urgent; dimensioned all four walls instead of two | Core/agent | 7.3 Underconstrained, 9.1 `required_parameters` | (a) `propose_edit` result lists new Underconstrained classes it introduces; (b) a core "minimal determining set" query returning the fewest dimensions that fix every free class; agent proposes those. Computation is core, not the agent (P2). |
| 7 | Agent cannot compute center from available dimensions | Core | 6.2 WallCenter, OpeningEdge(center), 7.3 | Cause of three failed "centered" placements is not known from the transcript; reproduce first. Expected fix: an opening `centered_on` wall resolves in core to the offset (half wall length minus half width), no coordinates from the agent. |
| 8 | Agent expects coordinates; poor semantic ability | Agent/core | P2, DEC-36 | Add semantic placement args resolved in core: `against` (wall face), `gap_from` (wall face or item edge), corner/edge anchors for an item. Bed case: "against W-004, 3 ft from the north wall". |
| 9 | Unnecessary questions ("should I use defaults?") | Agent/spec | 9.2 | Q-124 item 2: Proposed defaults for PolicyChoice are committed as Proposed and listed, not asked. |
| 10 | Copy transcript | App | none | Small app task: button in the chat panel copying the exchange as plain text (egress notice excluded). |
| 11 | UI/UX redesign mockup later | Design | none | Deferred until functionality is in place; no work now. |

## Proposed tasks (not yet in docs/PLAN.md)

1. Default origin datums and plan-view proposal overlay (items 1, 2).
2. Minimal determining dimension set and under-constraint report on propose (items 5, 6). Core, tests first, proptest on "set fixes every free class and is minimal".
3. Semantic placement commands: centered, against, gap (items 7, 8). Reproduce the failed center resolution first.
4. Auto-confirm and chained proposals (items 3, 4, 9), after Q-124.
5. Copy transcript (item 10).
6. Evaluation set version 5 with cases from this transcript, then rerun (needs owner go-ahead for cost, as T-390).
