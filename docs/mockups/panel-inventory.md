# Panel inventory: where each built panel goes (T-333 draft)

Source: `info()` in crates/app/src/info_ui.rs, `layout()` in main.rs, bar_ui.rs, top_bar_ui.rs. Q-150 3: no mockup for these, only a place. "Inspect: tool options" means the section at the top of the Inspect tab, shown while that tool is active, above the selection (statecharts.md chart 2). "Inspect: selection" means shown when the selected entity is of that kind, in the order of 01-plan-inspect.svg (geometry, dimensions on it, openings, finish, layers and operators, actions).

## Window frame

| Built | Now | New place |
| --- | --- | --- |
| Top bar rows 1 to 4: project folder, Browse, Recent, Open, Close | Open project | Top bar: Open… (a popup with the folder field and Recent list); Close under the project name (a small menu) |
| New project name, default unit, building name, Create in project folder | Start screen | 05-start.svg, only with no project open |
| Save copy, Export | Top bar | Save copy…, Export… (popups) |
| Walkthrough button | Help | Top bar `?`, at the right (T-589) |
| Walkthrough panel (left) | Panel | Still `Panel::left` between the rail and the canvas, 260 wide; new frame, shed figure, Steps list, Done: 10-walkthrough-first-run.svg to 13, walkthrough-flow.md (approved) |
| Bottom bar: 3D view, Fit, Frame selected, Undo, Redo | Bar | Plan, 3D, Fit and Frame selected over the canvas, bottom left; Undo, Redo in the top bar after Export… (T-589, superseding DEC-60 (2)) |
| Bottom bar: Draw walls, Dimension, Opening, Equipment, Room, Measure, Phases, Split | Bar | Left rail (Select, Draw group, Annotate group, Show group) |
| Bottom bar in 3D: Orbit, Walk, Measure, Section and its axis, at, Keep below | Bar | Left rail (Camera, Inspect groups); section fields in Inspect |
| Status line and pointer coordinates | Bar | Status line, unchanged |
| Pointer scale "1 px = ..." | Plan | Canvas overlay, bottom right |

## Right panel, by tab

| Built section (function) | Tab | Notes |
| --- | --- | --- |
| Review of a pending proposal (`review`) | Proposal bar, with details in Assistant | The echo text, Confirm, Discard in the bar; changes, violations, alternatives, "rests on Proposed values" in Assistant |
| Agent proposals not yet committed (`agent_panel`) | Assistant | List with the queue; "Confirm all (n)" moves to the proposal bar as "Confirm all" when more than one waits |
| Held question from the agent | Assistant | Answer buttons, as built |
| Chat (`chat_panel`): transcript, Copy transcript | Assistant | |
| Chat input | Docked at the bottom of the right panel, in every tab | Send switches to Assistant |
| Chat disclosure (`DISCLOSURE`, what is sent to OpenAI) | Assistant, a line "Data sent to OpenAI" that opens to the full built text | As built it is always shown; this hides it until asked (owner to approve) |
| Assistant waits for Confirm, Auto-commit (`auto_commit_box`) | Project, Settings | Out of the daily path; they change rarely |
| Assets and spending, downloads and purchases waiting, converter tools, library (`assets_panel`) | Project, Assets and spending: one "Open library…" button, a count of what waits, the spending cap line; the rest in the Library window (08-library.svg, import-flow.md) | A download, purchase or material waiting shows its count there and in the Library window, with no bar (DEC-57 open item 3) |
| Material waiting for review (`assets_materials`), material options, new material, materials (`materials_ui`) | Project, Materials; a material waiting for review is treated like a download waiting | The model and texture import forms become one Import dialog (06, 07, import-flow.md) |
| Draw walls options: Existing, Thickness (`wall_tool_panel`) | Inspect: tool options | |
| Equipment tool (`equipment_panel`), Room tool (`room_panel`), Split and merge (`split_and_merge`), Opening kinds and Opening (`opening_kinds`, `opening_box`) | Inspect: tool options | |
| Dimension tool forms: dimension kinds, box, fixed, diagonal, edit, split (`dimension_kinds`, `dimension_box`, `fixed_box`, `diagonal_box`, `edit_box`, `split_box`) | Inspect: tool options | |
| Assertions, add a clearance (`assertion_panel`) | Constraints, Clearances | The "Use selection as item" buttons become "Add clearance…" with a two-step pick |
| Dimension status (`dimension_status`) | Constraints | Counts in the summary line |
| Diagonal, out of square (`out_of_square_panel`) | Constraints, Diagonals and out of square | |
| Required parameters, wall layers, thickness rows (`interview`) | Constraints, Required parameters | Wall layers stays under the wall in Inspect; the list here links to it with Select |
| Selection line, wall state, function, thickness, top, dimensions (`wall_state`, `wall_function`, `selection_dimensions`, `wall_thickness_box`, `wall_top_box`) | Inspect: selection | 01-plan-inspect.svg |
| Material boxes (`material_boxes`) | Inspect: selection | The Finish block |
| Operator list, feature panel, operator form (`operator_list`, `feature_panel`, `operator_form`) | Inspect: selection | The closed "Operators (n)" row of a wall, space or slab holds the Add and Select buttons; the Add form opens inline below the row, each parameter a row of label, field and tag (the default is the hint, the tag says Proposed, required or optional). A selected feature (T-333r, `feature_inspect.rs`) has a header, its parameters as rows that propose the edit on Enter (RemoveOperator and ApplyOperator in one proposal), "Derived items" read-only, Select target and Remove. "Edit parameters" is gone: the rows are the edit |
| Opening fields, roof fields, roof panel, room fields (`opening_fields`, `roof_fields`, `roof_panel`, `room_fields`) | Inspect: selection | One form per kind of selection, same layout as the wall: openings (`opening_inspect.rs`) and items (`equipment_inspect.rs`) in T-333q; roofs (`roof_inspect.rs`), spaces, slabs and ceilings (`room_inspect.rs`) in T-333r. A roof has High edge, Low edge, Pitch, Overhang, Thickness and Fascia depth as rows that propose SetRoof on Enter, Slope direction and Ledger read-only, Operators (0), Delete. A space has Name, Seed X and Seed Y, a slab or ceiling Thickness and Elevation, each proposed on Enter; Operators (n), the materials, and Shed roof, Select roof (a space) and Delete. `roof_panel` keeps only the open shed roof form, which a space's Shed roof button opens. The Room tool's own list of spaces, slabs and ceilings (tool options) keeps its "new" boxes |
| Selected dimension: selection line "Selection: dimension …", dimension rows and Retype box for a selected dimension (`selection_dimensions`, `describe_dimension`, the double-click `edit_box`) | Inspect: selection | `dimension_inspect.rs` (T-333s): a header with the bold kind and "Dimension", the sentence under it, Geometry rows Value (a field, Enter retypes, tagged Proposed or stated) and Status (the word and Make reference or Make driving), the residual line of a Reference, "References (n)" with a Select on each row, and Delete. Nothing selected keeps the selection line "Selection: nothing" and the Materials boxes. The Constraints tab keeps its Make reference or Make driving button and the double-click still opens the retype box. |
| Rotate buttons (`rotate_buttons`) | Inspect: selection (equipment) | |
| View context (`view_context`) and the camera line | Inspect, in 3D | 02-view3d.svg |
| Report "Changed in version N" (`report::show`) | Project, Last change | Also, after a commit, one line in the status line |
| Folder path, version, "commands sent from the command line run here" | Top bar (name, version) and Project, Versions | The command-line sentence moves to the Project tab |
| Storey settings, storey panel (`storey_panel`) | Project, Storeys | |
| Underlays, calibration (`underlay_panel`) | Project, Underlays | Calibration is a tool state while it runs (Esc leaves it, as built) |
| Project contents tree (`contents`) | Project, Contents | |
| Settings panel, preferences (`settings_ui`) | Project, Settings | |

## What this leaves out on purpose

- No icons, badges or colors beyond the app's plan palette. A count in a tab label is text.
- No floating tool windows. Dialogs stay for file pickers, texture and model import, and the confirm-on-close question.
- Nothing in the table changes what core computes, or any command, spec or file format.

## Door and window markings (T-552; 14-door-hinged.svg to 16-door-garage.svg)

One layer on the plan, drawn over the walls and openings, in the clearance color; a door core reports a clearance violation of (DEC-62) is drawn in the conflict color. The "Door clearances" box under Show in the left rail (plan and 3D, on by default) hides the whole layer, the 3D decals too.

| Style | On the plan |
| --- | --- |
| Hinged door | The leaf at its swing angle as a line, the swing arc as a thin line, a dot at the hinge |
| Barn door | The rail along the mount face, the closed leaf outlined, the fully slid leaf dashed, the track span shaded |
| Garage door | The strip the open panels travel through, dashed |
| Slider window | The two sashes, one in each track, overlapping |

Hover on a marking: the door or window in the echo's words (it has no label), then for a hinged door the hinge as seen from the swing side and the room it swings into.

3D view: the swept sector of each hinged door, a flat translucent decal on the floor.

Inspect, selected door or window: a "Door" or "Window" section after Geometry. Type (Plain and the styles of the kind); hinged: Hinge, Swings toward, Swing angle; barn: Slides toward, Mounted on, Overlap, Standoff, Rail height, Thickness (the leaf's, T-579). A drop-down proposes on pick, a field on Enter.

## Hover text on the plan (T-578)

A tooltip at the pointer, in select mode only and not while dragging, the same as the door markings above. It describes what is drawn (the proposal under review when there is one). Lengths are feet-inches-fractions at 1/16 in, `~` off the grid.

| Under the pointer | Words |
| --- | --- |
| Dimension (its line or value) | `Distance from W-001 left face to W-003 right face along X: 30'-0"` |
| Diagonal check | `Diagonal: 36'-0" …` (the plan's own label, with its residual) |
| Equipment | `Band saw (EQ-001), 2'-0" wide, 3'-0" deep, 4'-0" high` |
| Door or window marking | Unchanged from T-552 |
| Operator feature (covering or light) | `Wainscot on W-001, height 3'-0"` |
| Opening, door or window | The marking's words; without a marking, `Door in W-002 at 3'-6" from …, 3'-0" wide, 6'-8" high` |
| Wall | `Wall W-001, new, 30'-0" long, 4 1/2" thick` |
| Floor, ceiling, room, roof | One line each for everything stacked there, in the order clicks step through it |

The stacked lines: `Floor slab, 30'-0" by 20'-0", 4" thick`; `Ceiling over Office, 30'-0" by 20'-0", 5/8" thick`; `Office, room, 29'-3" by 19'-3"` (`overall` when it is not a rectangle); `Shed roof, slopes down toward +X, 32'-0" by 22'-0" with overhangs, 6" thick`.

The order when several lie under the pointer is the click's: dimension, equipment or operator feature, door or window marking (hidden with "Door clearances"), then opening, wall, and what is on the floor. Hiding "Door clearances" hides no other hover text.

## Library browser (T-571; 17-library-browser.svg)

One window, opened by "Library" in the left rail (under an "Assets" group) or "Open library…" in Project, Assets and spending. It takes the place of the T-333f Library window (08-library.svg); what that did is kept.

| Built (library_ui, assets_ui) | In the browser |
| --- | --- |
| "Waiting for you (n)": domains, downloads, materials, purchases | Unchanged, at the top, above every tab |
| Tabs Models, Materials, Rules | Tabs Materials, Models, Textures, Rules |
| Library list (name, fidelity, license, packaged) | Grid at Small, Medium or Large, or List; a row also shows category, size and whether it is used |
| "Import model file…" | Models tab (the Add to project action) |
| "Import texture folder…" | Materials and Textures tabs |
| Rules: cap, assistant tier, domains, converter tools | Rules tab, unchanged |

| New | Where |
| --- | --- |
| Search box, sort (name, recently used, size) | Above the items |
| Filters: fidelity, license class, packaging permission, tile size known or Proposed, used or unused, category | Above the items. Tile size and category apply to Materials and Textures only |
| Detail pane: larger preview, name, tile size or declared dimensions with their source, license, source URL, provenance | Right side, for the selected item |
| "Used by", one Select button per user | Detail pane. Select closes the window and selects the user (from the Constraints tab it opens Inspect, as a row there does) |
| Edit tile size, Set category | Detail pane of a material. Each is a proposal |
| Place (T-592) | First button of the detail pane's bottom row, on a model or an accepted download. Closes the window and starts the Equipment tool with it chosen (a download is converted and proposed first) |
| Apply (T-592) | The same place, on a material. Closes the window; Inspect shows "Apply material" with the Floor or Ceiling choice (plan) and Cancel. Each click on a wall face, floor or ceiling is a proposal |
| Remove from project | Detail pane of an unused item only. A proposal; a used item says what uses it instead |

Lengths are feet-inches-fractions at 1/16 in, `~` off the grid. Thumbnails are drawn on their own thread (T-570); until one arrives its cell is blank.

## Color temperature (T-562; DEC-85)

On the Inspect tab of a selected item with a light, below Geometry:

| New | What it does |
| --- | --- |
| "Color temperature" section, "Offer color temperatures" tick | Proposes, or removes, a color temperature slot on every fixture that changes together with this one (its ceiling light grid, else its type in its room) |
| "Changes together: N lights" | Says how many that is |
| Five ticks, 2700 K to 5000 K (shown while offered) | Which values E steps through, for the same fixtures; at least two stay |

## Material popup (T-572; 18-material-popup.svg)

It takes the place of every material combo box: the wall's faces and inner layers, a slab's floor finish and a ceiling's finish, the roof, and an operator's material parameter.

| Built (combo box) | In the popup |
| --- | --- |
| "None" first, except for a wall layer | "None" first; hidden while searching or with a chip on |
| Names, sorted | Thumbnails in "Used in this project", "Recent" (8 at most) and "Library" |
| "New material…", "Import texture folder…" | The bottom row, with "Find online…" greyed until T-574 |
| Operator parameter: "(default)" and the project's materials | The same entries, without the bottom row |

New: a search box (name or category), category chips, a larger picture with name, tile size and license for the pointed swatch, a preview in the 3D view that proposes nothing, and arrows, Enter and Esc. The "Offer {name}" ticks and "Show {name}" radios of the variant selector keep their words and gain a small thumbnail.

## Type popup (T-573; 19-type-popup.svg)

The material popup, listing element types. It is used to choose the type of an item being placed (Equipment panel), to change the type of a placed item (its Inspect tab, "Type"), to add a model variant, and for an operator's "Fixture".

| Built | With the popup |
| --- | --- |
| Equipment panel: a list of type names with sizes | One "Type" field; the chosen type's size beside it |
| Inspect tab: the type only in the header | A "Type" row; picking proposes SetOccurrenceType |
| No model variants in the app | "Model variants": a radio for the one shown, "Remove variant", and "Add a variant…" |
| Operator parameter "Fixture": a combo box of type names | The popup |

The larger picture reads name, "Size: W x D x H", fidelity and license. A type with another footprint than the item's is marked "!" where a variant is added, and picking it shows why and proposes nothing. The catalog's light fixtures (cans of 4, 5 and 6 in; strips of 1, 2 and 4 tubes, 2, 4 and 8 ft) are listed under "Library" though the project has no type for them yet; picking one proposes its type with the change.

"Add a variant…" (T-588, DEC-150) lists those fixtures for an item with a light, and for an item that is not a light fixture the accepted downloads the project has no type for. Picking a download converts its model first (the status line says so), then proposes its type and the variant together.

## Consistency audit (T-589)

Rules the panels now follow:

| Rule | Where |
| --- | --- |
| A box for a length or a number is 84 wide (the wall's in Inspect); a box for a name is 140 | `widgets::value_box`, `name_box` |
| A button that is one choice of a group is filled, and highlighted while chosen; rail rows and tabs stay flat | `widgets::choice` |
| Every rail button is a flat row: label at the left, key at the right if it has one | `rail_ui::flat_button` |
| A label before a box or a choice has no trailing colon; a line that introduces a list keeps it | all panels |
| A value's source reads "stated", "Proposed" or "Derived" | all panels |

Fixed:

| Found | Was | Now |
| --- | --- | --- |
| Value boxes in Inspect | 60, 70, 90, and 84 shrunk by a grid to less than 84 | 84 |
| Value boxes in Constraints, Project, the 3D section and the Library's tile size | 60 and 90 | 84 |
| New material's name, underlay's name | the default width | 140 |
| "Door clearances" | a tick box among rail buttons | a rail row |
| "Library…" | a filled, centered button among flat rows | a rail row, highlighted while the window is open |
| Default unit (start screen, project menu, Project settings), Small, Medium, Large, List | flat when off, reading as text | filled choices |
| "Width:", "New name:", "Default unit:", "Auto-commit:" and the like beside "Name", "Thickness" | colons on some labels | no colons |
| The Room tool's and Storey settings' current values | "(UserStated)", "(ProposedDefault)" | "(stated)", "(Proposed)" |
| "Frame sel." | abbreviated; the messages say "Frame selected" | "Frame selected" |
| Library window | height changed with the tab | one size |

Left as they are and asked about: Q-210. Answered: items 1, 3, 4 and 5 are fixed; 2, 6, 7 and 8 stay as they are.
