# T-333 UI and UX mockups (draft for owner review)

Status: proposed, awaiting owner approval (DEC-57 in docs/DECISIONS.md). Open it with docs/mockups/*.svg in a browser. No product code. Q-150 fixed the form: static SVG, Mermaid statecharts with event tables, four views plus a panel inventory.

## What is wrong with the built layout

Measured in `crates/app/src` (main.rs `layout`, info_ui.rs `info`):

1. **One right panel holds about 30 sections in one scroll.** `info()` stacks review, agent proposals, assets, chat, wall tool options, project folder, report, selection, about 12 selection forms, operators, openings, roof, room, equipment, assertions, dimensions, diagonals, storeys, underlays, required parameters (92 rows) and contents. What matters now (the selection, a pending proposal) can be anywhere in the scroll, and the position of a section moves when another appears.
2. **The top bar always shows four rows of project fields** (open, create, save copy), used a few times per project.
3. **Tools sit in a bottom bar with the status line**, so tools, view controls, undo and the status text share two rows that wrap.
4. **The proposal review is part of the scroll.** The text the user must confirm is not always on screen.

## Direction

Same look (egui dark theme, the app's own plan colors, plain widgets, no icons, no cards, no shadows, no animation). Four changes of layout:

| Change | Why |
| --- | --- |
| Top bar is one row: project name and version, Open, Save copy, Export, the Plan/3D switch, Undo, Redo, Help. Project creation moves to the start screen (05). | Predictable: same row in every state. |
| Tools move to a **left rail**, grouped Draw / Annotate, each with its key. In 3D the rail shows the 3D controls. | One place for "what am I doing". The bottom bar becomes the status line only. |
| The right panel has **four tabs**: Inspect, Constraints, Assistant, Project. A tab changes only when the user clicks it or presses "Details", "Select", or Send. | Predictable. Each tab is short enough to read without a long scroll. |
| The assistant's input box is **docked at the bottom of the right panel in every tab**. Send switches to the Assistant tab. | The assistant is one keystroke away from any view, and the conversation still has one home. |
| A **proposal bar** above the status line shows the text to confirm, with Confirm and Discard, in every tab and both views. Confirm and Discard exist nowhere else. | The thing the user must read is never hidden; one place to act. |

## Files

| File | Content |
| --- | --- |
| 01-plan-inspect.svg | Plan view, a wall selected, Inspect tab |
| 02-view3d.svg | 3D view, Orbit, section on |
| 03-proposal-assistant.svg | A proposal pending: proposal bar and Assistant tab |
| 04-constraints.svg | Constraints tab |
| 05-start.svg | No project open |
| 06 to 09 (import) | Material and asset import: Import dialog, downloaded material review, Library window, result; see import-flow.md |
| 10 to 13 (walkthrough) | The first-run walkthrough: first run, a step, the Steps list, the last page; see walkthrough-flow.md (approved; task T-333n) |
| 17-library-browser.svg | Library browser (T-571); see panel-inventory.md |
| 20 to 27 (UE overlay) | The Unreal host: reticle, status lines, Esc menu; see ue-overlay-flow.md (approved, DEC-121). 27's T rows were reworded and a Tap row added, approved by the owner 2026-12-24 (Q-438, DEC-380) |
| 28 to 30 (UE loading screen) | The Unreal host while it starts and loads a package; see ue-overlay-flow.md (approved, DEC-124) |
| 32-ue-reload.svg | The Unreal host while R reloads: the line, its results, the Project tab (approved by the owner; T-670) |
| 31-site.svg | The Project tab's Site section: no site, add form, filled in, a wrong value (approved by the owner 2026-12-24; T-603, Q-436) |
| import-flow.md | The import statechart, the built paths, open questions |
| statecharts.md | Statecharts and event tables for the shell, plan tools, 3D controls, proposals, tabs |
| panel-inventory.md | Every existing panel and dialog and where it goes |

## Style tokens (read from the code and the screenshots in docs/user-guide)

| Token | Value | egui |
| --- | --- | --- |
| Panel fill | #1b1b1b | `Visuals::dark().panel_fill` |
| Text box fill | #0a0a0a | `extreme_bg_color` |
| Button | #3c3c3c, hover #464646 | `widgets.inactive.weak_bg_fill` |
| Selected button or tab | #005c80 | `selection.bg_fill` |
| Body text | #b4b4b4 13 px; strong #ffffff | `ui.label`, `ui.strong` |
| Selected on the plan | #008cff | `plan_view::SELECTED` |
| Proposed | #00a0aa | `plan_view::PROPOSED` |
| Conflict, violation | #e62828 | `plan_view::CONFLICT` |
| Warning, Proposed value | #d77d00 | `plan_view::WARNING` |
| Existing | #787878 | `plan_view::EXISTING` |
| Spacing | 8 px between items, 4 px inside a button | `Spacing::default()` |
| Rail width 104, right panel one quarter of the window (320 at 1280 wide; resizable, never under 300), status row 28, top bar 30 | | `Panel::left`, `Panel::right`, `Panel::bottom`, `Panel::top` |

## egui mapping

| Mockup element | egui |
| --- | --- |
| Top bar | `Panel::top("top")` with `ui.horizontal` |
| Tool rail | `Panel::left("tools")`, `Button::selectable` per tool, `ui.separator` between groups |
| Right tabs | `Panel::right("info")`, `ui.horizontal` of `selectable_value(&mut tab, ...)`, then a `ScrollArea::vertical` |
| Docked assistant input | `Panel::bottom("ask")` inside the right panel's `Ui`, added before the scroll area, so it stays under every tab |
| Property rows | `egui::Grid` with two columns (label, value) |
| Section with a count | `CollapsingHeader::new("Required parameters (92)")` |
| Proposal bar | `Panel::bottom("proposal")` added after the side panels, so it spans the canvas only |
| Status line | `Panel::bottom("status")` added first, so it spans the window |
| Canvas overlays (Fit, Frame, scale) | `Area` anchored to a canvas corner |
| Start screen | `CentralPanel` only, no side panels |
