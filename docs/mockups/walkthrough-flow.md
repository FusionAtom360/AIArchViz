# The walkthrough (mockups 10 to 13; addendum to T-333)

Approved by the owner 2026-12-19 ("Approve as drawn"; DEC-57 walkthrough addendum; implementation is T-333n). The three open questions below are settled as recommended. Same rules as statecharts.md: "as built" cites the module, "New" needs approval. Source of the built flow: `crates/app/src/walkthrough.rs` and its tests (T-208, Q-101 (5), spec 3.1).

## What the built app does

A panel at the left (`Panel::left`, 300 px, resizable) takes a new user through the G-5 shed in 12 pages, one at a time. It opens by itself until it has been closed once (a marker file `walkthrough-seen` beside the Recent list, never in a project). The top bar's `?` opens it again where it was left. It shows text only: it changes no model, reads none, and computes nothing. Back and Next are always enabled except at the ends. Opening or closing a project does not move it. Tests drive the app through the pages' own words and build the shed (`following_the_pages_builds_the_shed`), so the page text is also a test fixture.

## What is wrong with it

1. **It takes the canvas.** At 1280 px wide: rail 104, walkthrough 300, right panel 320, so the plan has 556 px of 1280. The panel cannot be dropped, because the user types into the right panel while reading the left one.
2. **No picture of what is being built.** The shed's numbers sit inside paragraphs. A new user never sees the finished shed or which part this page is about.
3. **The numbering disagrees with itself.** Titles say "1. The outside walls" while the header says "Page 3 of 12".
4. **Where you are is one line of text.** There is no list of pages and no way to jump, so someone who stopped at "The window" has to press Back or Next one page at a time.
5. **A page is a column of paragraphs.** What to do, what is true, and what to expect are the same weight. Page 1 is five paragraphs of the same kind.
6. **Two lines name things that are not where they say.** Page 12 says "Walkthrough, at the top", but the button is `?`. Page 12 says Required parameters is "in the panel at the right", and DEC-57 moves it to the Constraints tab. Page 2 says Default unit is "in the menu of the project's name in the top bar", which no mockup draws (see open question 1).
7. **The last page has the same Next button.** It is disabled, and nothing says how to finish.

## Direction

- **Same place, narrower.** The panel stays a left panel between the rail and the canvas, default width 260 (not 300), still resizable. At 1280 the plan keeps 596 px. On the start screen there is no rail, so the panel is at the left edge (mockup 10).
- **One frame for every page**, top to bottom: header (the word Walkthrough, Steps, Close); a progress strip of 12 segments; "Step n of 12" and the title; the shed figure; the page body in a scroll area; a docked footer with Back and Next. The footer does not move with the text, so Next is always in the same place.
- **The shed figure.** One small plan of the finished shed, drawn the same on every page, with the part this page is about in the selection blue. It carries the two outside lengths, north, and the origin dot. It is drawn from constants in the page data, never from the model (spec P2): the lengths in it are the same literal strings the pages already print.
- **A page body is a goal, numbered actions, and notes.** The goal is the page's first sentence in white. Actions are numbered, each one thing to do. Notes (what to expect, what the panel says) are small and grey. The words are the built words, moved into those three places, except the changes listed below.
- **Steps list.** A popup of the 12 titles, the current one highlighted; a click goes to that page. Clicking a progress segment does the same.
- **Last page ends with Done**, which does what Close does.
- **Titles lose their numbers.** The header says "Step n of 12" and that is the only number. (Pages 1 and 2 are steps too, so the strip, the header and the Steps list agree.)

Text that must change with the layout (the tests that read the page words change with it):

| Page | Built | Mockup |
| --- | --- | --- |
| all | titles "1. The outside walls" … "10. Finished" | titles without numbers; "Step n of 12" in the header |
| 12 | "in the panel at the right" | "in the Constraints tab at the right" |
| 12 | "Walkthrough, at the top, opens these pages again" | "The ? at the top opens these pages again" |
| 2 | "…in the menu of the project's name in the top bar" | not drawn; see open question 1 |

## Mockups

| File | Shows |
| --- | --- |
| 10-walkthrough-first-run.svg | First run: no project open, the panel open by itself on step 1, at the window's left edge |
| 11-walkthrough-step.svg | Step 5 (Door A), the Opening tool active, its form in Inspect, the opening's preview on the plan; the panel and the form are read side by side |
| 12-walkthrough-steps.svg | The Steps list open on step 7 |
| 13-walkthrough-finished.svg | Step 12: the shed finished, the Constraints tab showing Required parameters, Done in place of Next |

Numbers in the plan (92 parameters, version 31) are illustrative.

## Statechart

```mermaid
stateDiagram-v2
    [*] --> Hidden: marker exists
    [*] --> Open: no marker
    state Open {
        [*] --> Page
        state "Page n (1 to 12)" as Page
        --
        state "Steps list" as S {
            [*] --> ListClosed
            ListClosed --> ListOpen: Steps
            ListOpen --> ListClosed: pick, Esc or click outside
        }
    }
    Hidden --> Open: ? button
    Open --> Hidden: ? button, Close, or Done
```

| Id | State | Event | Guard | Next | Action |
| --- | --- | --- | --- | --- | --- |
| W.01 | app start | start | no marker file | Open, page 1 | as built (`at_start`) |
| W.02 | app start | start | marker file exists | Hidden | as built |
| W.03 | Hidden | `?` | none | Open, the page left | as built (`toggle_walkthrough`) |
| W.04 | Open | `?` or Close | none | Hidden | write the marker; if it cannot be written, the status line says the walkthrough will open again (as built) |
| W.05 | Open, page n | Next | n < 12 | page n+1 | as built |
| W.06 | Open, page 12 | Done | none | Hidden | as W.04. New: Done replaces Next on the last page |
| W.07 | Open, page n | Back | n > 1 | page n−1 | as built. Back is disabled on page 1 |
| W.08 | Open | click a progress segment | none | that page | New |
| W.09 | Open, list closed | Steps | none | list open | New |
| W.10 | Open, list open | pick a title | none | that page, list closed | New |
| W.11 | Open, list open | Esc or a click outside | none | list closed | New. Only the list closes; Esc does not leave a tool while the list is open |
| W.12 | any | open or close a project | none | no change | as built (`opening_a_project_leaves_the_walkthrough_where_it_is`) |
| W.13 | any | a proposal, a commit, an undo, any model change | none | no change | as built: the walkthrough reads nothing from the model |
| W.14 | Open | resize the panel | none | width kept for the session | as built. New default 260, never under 200 |

## Open questions (settled as recommended)

1. **Default unit after the project exists.** Page 2 says it is in the menu of the project's name in the top bar. The T-333 mockups put the project's name as plain text and draw no menu. Where should the unit live? Recommendation: the Project tab, as a row in its project section, and page 2 says "in the Project tab". The built place is not named by any approved mockup, so this is a gap in 01 to 05, not only in the walkthrough.
2. **The shed figure.** It is the one thing here that is not in the built app, and it is a drawing, not a feature: constants, no model access. Recommendation: keep it. If you would rather have no figure, the panel loses 150 px of height and nothing else changes.
3. **Wording.** The three text changes in the table above are the only ones. If you want the page words to stay exactly as built, the two wrong names on page 12 stay wrong.

## Task

T-333n, depending on T-333c (the right-panel tabs, where Required parameters lands), after T-333d: restructure `Page` into title, goal, steps, notes and highlight; the footer, strip, Steps list and figure; the text changes; the tests in `walkthrough/tests.rs` updated to the new data (the shed-building test keeps driving the app from the pages' words). A DEC-57 addendum records the approval.
