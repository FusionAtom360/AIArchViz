# Statecharts for the redesigned UI (T-333 draft)

Notation (Q-150 2): Mermaid `stateDiagram-v2`, one chart per concern, with an event table beside it. A table row is the exact rule; the chart is the overview. "As built" marks a rule the app already follows (with the module); "New" marks a rule this redesign adds. Every "New" rule was approved by the owner on 2026-12-19 (DEC-57).

Conventions
- Regions that run at the same time (`--` in a chart) are independent: a change in one never changes another unless a table row says so.
- No chart has a transition that computes a coordinate or a length (spec P2); the UI only passes typed values and picked entities to core.
- A length shown on a mockup follows the CLAUDE.md rule: feet-inches-fractions at 1/16 in, a leading `~` when off the grid.

## 1. Shell: project, view, tab, proposal

```mermaid
stateDiagram-v2
    [*] --> NoProject
    NoProject --> Open: open or create ok
    Open --> NoProject: Close project
    state Open {
        state "View" as V {
            [*] --> Plan
            Plan --> View3D: key 3 or Plan/3D switch
            View3D --> Plan: key 3 or Plan/3D switch
        }
        --
        state "Right tab" as T {
            [*] --> Inspect
            Inspect --> Constraints: click tab
            Inspect --> Assistant: click tab or Details
            Inspect --> Project: click tab
            Constraints --> Inspect: click tab or Select on a row
            Constraints --> Assistant: click tab or Details
            Constraints --> Project: click tab
            Assistant --> Inspect: click tab
            Assistant --> Constraints: click tab
            Assistant --> Project: click tab
            Project --> Inspect: click tab
            Project --> Constraints: click tab
            Project --> Assistant: click tab
        }
        --
        state "Proposal" as P {
            [*] --> NoProposal
            NoProposal --> Pending: propose from a tool, a form or the assistant
            Pending --> NoProposal: Confirm (commit) or Discard
            Pending --> Stale: the document changed under it
            Stale --> NoProposal: Discard
        }
    }
```

| Id | Region | State | Event | Guard | Next | Action |
| --- | --- | --- | --- | --- | --- | --- |
| C1.01 | Shell | NoProject | Open | folder is a valid project | Open | load, remember in Recent (as built: top_bar_ui.rs `opened`) |
| C1.02 | Shell | NoProject | Create project | name given, folder given | Open | propose first storey and origin datums, default unit (as built) |
| C1.03 | Shell | NoProject | Open or Create | invalid | NoProject | the reason is shown beside the field (as built) |
| C1.04 | Shell | Open | Close project | none | NoProject | clear all session state (as built: main.rs `close`) |
| C1.05 | Shell | Open | Close project | a proposal is Pending | Open | ask "Discard the pending proposal and close?" (New) |
| C1.06 | View | Plan | key 3 or switch | none | View3D | keep selection, keep tab, leave the plan tool (New: the active tool is left, see chart 2) |
| C1.07 | View | View3D | key 3 or switch | none | Plan | keep selection, keep tab |
| C1.08 | Tab | any | click a tab | none | that tab | none. **A tab changes only by a click, Details, Select on a Constraints row, or Send.** (New) |
| C1.09 | Tab | Assistant | a proposal becomes Pending | none | Assistant | none; the tab label shows a count and the proposal bar appears (New: no auto switch) |
| C1.10 | Tab | any | Details in the proposal bar | Pending | Assistant | none |
| C1.11 | Tab | any | Send in the docked input | text not empty | Assistant | the message joins the conversation; the input clears and keeps focus (New) |
| C1.12 | Tab | any | Enter in the docked input | text not empty | Assistant | same as Send (New) |
| C1.13 | Tab | Constraints | Select on a row | the row names an entity | Inspect | select the entity on the plan or in 3D and focus its field (New) |
| C1.14 | Proposal | NoProposal | a tool, form or the assistant proposes | core accepts | Pending | show the proposal bar; draw the proposal in the view (as built: review.rs) |
| C1.15 | Proposal | NoProposal | propose | core rejects | NoProposal | status line shows core's message with its path and reason |
| C1.16 | Proposal | Pending | Confirm | no violation, or each is acknowledged | NoProposal | commit; version +1; Undo enabled |
| C1.17 | Proposal | Pending | Confirm | an unacknowledged violation | Pending | status line: "Acknowledge the violations first"; Confirm stays enabled (New: the click says why, nothing is greyed without a reason) |
| C1.18 | Proposal | Pending | Discard | none | NoProposal | drop it; nothing is persisted (spec 8.3) |
| C1.19 | Proposal | Pending | Esc | none | Pending | none. **Esc never touches a proposal.** (as built: escape.rs) |
| C1.20 | Proposal | Pending | the document version changes | none | Stale | the bar says "Out of date: Discard and ask again" and Confirm is disabled (spec 8.4) |
| C1.21 | Proposal | Pending | Undo, Redo | none | Pending | disabled while a proposal is Pending (New) |

## 2. Plan: tool and work in progress

One tool is active at a time (New; as built the plan keeps several booleans and `escape.rs` picks the first active one, which this makes unambiguous). The rail is a radio group.

```mermaid
stateDiagram-v2
    [*] --> Select
    Select --> Walls: W
    Select --> Opening: O
    Select --> Equipment: E
    Select --> Room: R
    Select --> Split: S
    Select --> Dimension: D
    Select --> Measure: M
    Walls --> Select: Esc with no work
    Opening --> Select: Esc with no work
    Equipment --> Select: Esc with no work
    Room --> Select: Esc with no work
    Split --> Select: Esc with no work
    Dimension --> Select: Esc with no work
    Measure --> Select: Esc with no work
    state Walls {
        [*] --> WallsIdle
        WallsIdle --> WallsDrawing: click first point
        WallsDrawing --> WallsDrawing: click next point
        WallsDrawing --> WallsIdle: Esc or double click
    }
    state Dimension {
        [*] --> DimIdle
        DimIdle --> DimFirst: click first reference
        DimFirst --> DimTyping: click second reference
        DimTyping --> DimIdle: Enter proposes, Esc cancels
    }
    state Measure {
        [*] --> MeasureIdle
        MeasureIdle --> MeasureFirst: click first point
        MeasureFirst --> MeasureIdle: click second point shows the length
    }
```

| Id | State | Event | Guard | Next | Action |
| --- | --- | --- | --- | --- | --- |
| C2.01 | Select | click an entity | none | Select | select it; Inspect shows it (as built) |
| C2.02 | Select | click empty plan | none | Select | clear selection |
| C2.03 | Select | drag an entity | the entity is movable | Select | propose a Move; the proposal bar appears (as built) |
| C2.04 | Select | tool key or rail click | none | that tool | Inspect shows the tool's options above the selection (New) |
| C2.05 | any tool | its key or its rail row again | none | Select | same as Esc with no work (New: toggles like the built buttons) |
| C2.06 | any tool | another tool's key | none | that tool | work in progress of the first is dropped first (New) |
| C2.07 | any tool | Esc | work in progress | same tool, idle | drop the work (as built: `Step::Cancel`) |
| C2.08 | any tool | Esc | no work | Select | leave the tool (as built: `Step::Leave`) |
| C2.09 | Select | Esc | something selected | Select | clear selection (as built: `Step::Clear`) |
| C2.10 | Select | Esc | nothing selected | Select | nothing (as built) |
| C2.11 | any tool | switch to 3D | none | Select in the plan | drop work; the 3D rail starts at Orbit (New) |
| C2.12 | Walls | click a point | thickness blank | Walls | the wall is proposed with catalog thickness, values Proposed (as built: wall_ui.rs) |
| C2.13 | Dimension | type a value, Enter | the value parses | DimIdle | propose; the length is stored UserStated (spec 7.2) |
| C2.14 | Dimension | type a value, Enter | does not parse | DimTyping | the field shows the parse error; nothing is proposed |

## 3. 3D: camera, measure, section

```mermaid
stateDiagram-v2
    state Controls3D {
        [*] --> Orbit
        Orbit --> Walk: W
        Walk --> Orbit: O or Esc
        --
        [*] --> MeasureOff
        MeasureOff --> MeasureFirst: M then click a point
        MeasureFirst --> MeasureOff: second click shows the length, or Esc
        --
        [*] --> SectionOff
        SectionOff --> SectionOn: X
        SectionOn --> SectionOff: X or Esc
    }
```

| Id | State | Event | Guard | Next | Action |
| --- | --- | --- | --- | --- | --- |
| C3.01 | Orbit | W | none | Walk | camera to eye height (as built: camera.rs) |
| C3.02 | Walk | O, or Esc | none | Orbit | keep the pose |
| C3.03 | Walk | key W again | none | Walk | none (the keys of the Walk mode move the camera, not the tool) |
| C3.04 | MeasureOff | M | none | MeasureOff, armed | status line: "Click two points on the model" |
| C3.05 | MeasureFirst | second click | hit on the model | MeasureOff | show the length in the status line and in Inspect; no proposal, nothing stored |
| C3.06 | SectionOn | edit axis, At, Keep in Inspect | the value parses | SectionOn | redraw (as built: view_ui.rs) |
| C3.07 | any | click an entity | Orbit or Walk | same | select it; Inspect shows it |
| C3.08 | any | Esc order | | | measure in progress, then measure, then section, then walk, then selection (as built: `escape_step`) |

## 4. Proposal bar and Assistant tab

```mermaid
stateDiagram-v2
    [*] --> Idle
    Idle --> Pending: propose
    Pending --> Idle: Confirm or Discard
    Pending --> Pending: tick or untick an alternative
    state Pending {
        [*] --> Clean
        Clean --> HasViolations: core reports violations
        HasViolations --> Clean: all acknowledged
    }
    Idle --> Question: the agent asks a question
    Question --> Idle: user answers or dismisses
    Idle --> Queued: the agent sends proposals while one waits
    Queued --> Pending: the pending one ends
```

| Id | State | Event | Guard | Next | Action |
| --- | --- | --- | --- | --- | --- |
| C4.01 | Idle | agent proposes | none | Pending | bar shows the echo text (the text the user confirms, spec 9) |
| C4.02 | Pending | agent proposes another | none | Pending, one queued | bar shows "1 more waiting"; the Assistant tab lists them (as built: agent_ui.rs "Confirm all") |
| C4.03 | Pending | tick an alternative | one only | Pending | core regenerates the proposal; the bar shows the new echo text and a "Changed" label until Confirm or Discard (New) |
| C4.04 | Pending | Confirm | auto-commit level Off | Idle | commit |
| C4.05 | Idle | agent proposes | auto-commit level allows it | Idle | commit without the bar; the Assistant tab logs it; Undo reverses the group at once (as built: agent_ui.rs) |
| C4.06 | Pending | Discard | none | Idle | drop; the assistant is told |
| C4.07 | Pending | no click for the wait time | wait set in Project, Settings | Idle | the assistant is told the user did not answer (as built: "Assistant waits for Confirm") |
| C4.08 | Question | answer | choice picked | Idle | return the answer to the assistant |
| C4.09 | any | user sends a chat message from the docked input | text not empty | same | append to the conversation; the right panel switches to Assistant (chart 1) |

Confirm and Discard exist only in the bar. The Assistant tab shows the details read-only, plus the alternatives (which change the proposal) and the conversation.

## 5. Constraints tab

```mermaid
stateDiagram-v2
    [*] --> Summary
    Summary --> ConflictChoice: Drive D-xxx
    ConflictChoice --> Summary: proposal made (see chart 4)
    Summary --> Focused: Select on a row
    Focused --> Summary: click the Constraints tab
    note right of Focused
        Select switches the tab to Inspect (chart 1)
        and selects the entity in the view.
    end note
```

| Id | State | Event | Guard | Next | Action |
| --- | --- | --- | --- | --- | --- |
| C5.01 | Summary | the document changes | none | Summary | counts and lists refresh; no scroll jump (New: sections keep their order, empty sections collapse to a count) |
| C5.02 | Summary | Drive D-xxx on a conflict | none | Summary | propose a SetConstraintValue or RemoveConstraint (spec 7.5); the user decides, the app never picks |
| C5.03 | Summary | Acknowledge on a violation | none | Summary | propose marking it Acknowledged; it is a proposal like any edit |
| C5.04 | Summary | Select on a row | the row names an entity | Focused | see chart 1 |
| C5.05 | Summary | filter changed | none | Summary | list filtered; the count in the tab label stays the total |
| C5.06 | Summary | type a value into a required parameter | parses | Summary | propose; the source becomes UserStated (spec 7.2) |

Section order is fixed, most urgent first: Conflicts, Violations, Required parameters, Underconstrained, Clearances, Diagonals and out of square, Dimensions by wall.

## 6. Project tab

No chart: it holds no mode. Every section is a `CollapsingHeader`, closed by default, opened by the user, with its count in the title. Opening one never changes any other region.

## Open questions in these charts (for the owner)

1. Tool exclusivity (chart 2): one active tool at a time, toggled by key. The built app allows combinations that `escape.rs` has to order. Approve as New?
2. Undo and Redo disabled while a proposal is Pending (chart 1): the built app does not say. Approve as New?
3. Closing a project with a pending proposal asks first (chart 1). Approve as New?
4. A ticked alternative (chart 4) changes the echo text. The bar labels it "Changed" so the user reads the new text before Confirm. Approve as New, or is the changed text alone enough?
