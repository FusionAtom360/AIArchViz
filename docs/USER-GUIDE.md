# ArchViz user guide

ArchViz turns the dimensions on your paper plan into an exact floor plan, a 3D model and the
files your CAD program and the walk-through viewer need. You say what each measurement is.
ArchViz works out where everything goes, and it never moves anything you did not ask it to
move. The pictures below show the example shop that comes with the program.

## 1. The ideas in one minute

- **You give measurements; the program does the math.** You say "this wall is 18 feet long"
  or "the window is 9 feet from that wall". You never work out a position yourself.
- **Nothing changes until you press Confirm.** Every edit is first shown as a proposal, with
  a sentence that says what will happen. If it is not what you meant, press Discard.
- **Lengths are in feet and inches**, shown to 1/16 of an inch. A value with a `~` in front
  of it is not on that 1/16 inch grid, so it is a close figure, not an exact one.
- **Everything can be undone** with Undo and Redo on the top bar, or `Ctrl+Z` and `Ctrl+Y`
  when you are not typing in a box.
- **The program tells you what it has guessed.** A value it had to assume, such as a wall
  thickness you did not state, is marked *Proposed* and listed until you confirm it.
- **Each confirmed change is saved as you make it.** There is no Save button.

The installer puts two entries in the Start menu: **ArchViz** (the program in sections 2 to
11) and **ArchViz viewer** (the walk-through, section 12).

## 2. Start or open a project

![The start screen, with Open a project at the left and New project at the right](user-guide/01-start.png)

A project is a folder. Copy the whole folder to move or back it up.

- **Open:** type or paste the folder into *Project folder*, or press *Browse…*, then press
  *Open*. Projects you opened before are listed under *Recent*.
- **New:** put the folder to create it in on the left. On the right, fill in *Project name*
  and *Building name*, choose *Inches* or *Feet* as the default unit, and press
  *Create project*. The first floor level and the origin points are then proposed; press
  *Confirm*.

The `?` at the top right opens a twelve-step walk-through that builds a small shed. It is
the quickest way to learn the program. (Where it says to press *3D* "in the top bar", the
button is at the bottom left of the drawing.)

Once a project is open, the top bar has *Open…*, *Save copy…*, *Export…*, *Undo* and
*Redo*. Click the project's name to change the default unit or close the project.

## 3. Read the screen

![The shop project open in the plan view](user-guide/02-plan.png)

- **Left:** the tools, each with its key.
- **Middle:** the plan, seen from above. White lines are walls, labeled `W-001` and so on.
  Green boxes are equipment. Dashed lines with numbers are your dimensions.
- **Right:** four tabs. *Inspect* (what is selected), *Constraints* (problems and values to
  confirm), *Assistant* and *Project*.
- **Bottom:** the line that says what the program is waiting for. Read it when you are not
  sure what to do next.

Scroll to zoom and drag with the right button to move the view. *Fit* shows everything and
*Frame selected* zooms to what you picked. The *Plan* and *3D* buttons switch views. Rest the
pointer on anything to see its name and size. Press `Esc` to leave a tool.

Click something to select it. To move a wall, opening or piece of equipment you can drag
it, or change a number on the *Inspect* tab and press `Enter`. Either way you get a
proposal to confirm.

## 4. Confirm or discard

![A window being deleted, waiting for Confirm](user-guide/04-confirm.png)

A proposed change appears in a bar under the drawing, with *Confirm*, *Discard* and
*Details*. The plan marks what would change; here the deleted window is shown as a red dashed
line. *Details* lists, on the Assistant tab, everything that moves or is removed with it and
any problem it would cause. Read the sentence before you press *Confirm*.

`Delete` proposes removing what is selected. A window goes with its wall, and the proposal
says so.

## 5. Give a measurement

Press *Dimension* (`D`), then:

1. Click the first thing you measure from: a wall face, a wall's center line, or a named
   point such as *Origin*.
2. Click the second thing.
3. Type the distance on the right, for example `9'-6"`. The box repeats what it understood.
4. Press *Propose*, read the sentence, and press *Confirm*.

*Distance* is the usual kind. *Align*, *Equal*, *Fixed* and *Diagonal* are also offered.
Double-click a dimension on the plan to retype it. If two measurements disagree, ArchViz
does not pick one: it names both and waits for you.

*Measure* (`M`) reads the distance between two points and changes nothing.

## 6. Build the plan

| Tool | What it does |
| --- | --- |
| *Walls* (`W`) | Click each corner. Click the first corner again to close the shape; `Enter` or double-click ends a run that stays open. *Thickness* sets the wall thickness, and *Existing* draws walls that are already there. |
| *Opening* (`O`) | Choose *Door*, *Window* or *Opening*, click the wall, type *Offset*, *Width*, *Height* and (for a window) *Sill*, then *Propose*. |
| *Equipment* (`E`) | Pick a *Type* (or make one with *New type*: name, width, depth, height), click where its center goes, then *Propose*. |
| *Room* (`R`) | Click inside a ring of walls. Name it, and leave *Floor slab* and *Ceiling* ticked to get both. |
| *Split wall* (`S`) | Select a wall first, then click where to split it. |
| *Phases* (`P`) | Shows existing, new and demolished walls together. |

Select a wall to change its thickness, height or *Function* (*Existing*, *New* or
*Demolished*). Select a room to add a *Shed roof*.

On the *Inspect* tab of a wall, floor or room, *Operators* adds trim and patterns: a
baseboard, a wall or floor finish, or a ceiling light grid. A grid places as many lights
as fit at your spacing without a fixture crossing a wall, centered in the room, and the
plan shows them before you propose it. A grid holds at most 1,000 lights. A spacing that
would give more is refused, with the smallest spacing that fits.

To trace a paper plan, open *Project*, *Underlays*, choose a PNG or JPEG picture of it and
press *Import image*. Then follow the prompts to set its scale from a distance you know.

### Doors and windows

![A hinged door selected, showing its swing on the plan and its settings at the right](user-guide/03-door.png)

Select a door or window and pick its *Type*:

- Doors: *Plain*, *Hinged*, *Garage* or *Barn* (sliding on a rail).
- Windows: *Plain* or *Slider* (two panes).

For a hinged door set *Hinge*, *Swings toward* and *Swing angle*. For a barn door set which
way it slides, which side of the wall it hangs on, and its overlap, rail height and
thickness. The plan draws the space the door needs. It turns the warning color when the door
would hit a wall, another door or equipment, or when a barn door has nowhere to slide. This
is a warning only; it does not stop you. *Door clearances* at the left hides these markings.

A door or window that is too small for its style (a 4 in slider, say) is listed as an *opening
style* violation that says why. It does not stop you either: the 3D view and the exports draw it
as a flat leaf or a single pane, and the exports list it with the Proposed items.

### Values to confirm

![The Constraints tab listing values the program assumed](user-guide/05-required.jpg)

The *Constraints* tab lists conflicts and, under *Required parameters*, every value the
program assumed. Press *Select* to find the item, and type the value to confirm it. You can
leave any of them as they are while you work. Some lines use the program's internal names;
for a door's hinge or swing, check them on the door's *Inspect* tab.

## 7. See it in 3D

![The shop in 3D](user-guide/06-3d.jpg)

Press *3D* (or the `3` key).

- **Orbit** (`O`): drag to turn, drag with the right button to pan, scroll to zoom,
  double-click to turn about a point.
- **Walk** (`W`): move through the building with `W`, `A`, `S`, `D` and the mouse.
- **Measure** (`M`): click two points.
- **Section** (`X`): cut the building at a height you type, such as `4'`.

This view is for checking. It is plainer than the walk-through viewer in section 12.

## 8. Materials and the library

Each face of a wall has its own material: select the wall and pick one for each side. Select
a floor or a ceiling to set its finish. Tick *Offer* beside other materials to let them be
switched in the walk-through viewer.

![The Library window with a material selected](user-guide/07-library.png)

*Library…* at the left holds the project's materials, models and textures.

- Select a material and press *Apply*, then click wall faces, floors or ceilings. Each click
  is a proposal. Press *Cancel* or `Esc` to stop.
- Select a model and press *Place* to put it in the plan.
- *Import model file…* (on *Models*) takes `.glb`, `.gltf`, `.step` or `.stp`. The size is
  read from the file; check it, say where it came from and whether its license lets you
  include it in what you deliver.
  A model keeps its own size and proportions. The size you give is its box, which the plan,
  clearances and collision use: a smaller model stands in the middle of it on the floor,
  against the wall or up at the ceiling. If the model is larger than the box by more than 2%,
  ArchViz asks first: *Grow the box*, *Scale the model down* (every side alike) or *Cancel*.
- *Import texture folder…* (on *Materials* and *Textures*) makes a material from a set of
  pictures. You give the real size of one repeat. The pictures may be in subfolders; of
  two for the same map, the one nearer the top of the folder is taken.
- *Reload from file*, on a model or material you imported, converts the file again after you
  have changed it, and proposes putting it in place of the old one everywhere it is used.
  Where the file is on this computer is remembered here, not in the project; if it is not
  known, or the file has moved, ArchViz asks for it. A model that has become larger than its
  box is asked about as at import.
- A light fixture (recessed can or fluorescent strip) is picked in the equipment *Type*
  list. On its *Inspect* tab, *Offer color temperatures* lets the viewer switch the color of
  the light.

A `P` on a picture means a *Proxy*: a plain stand-in color, not a real finish.

### Finding things online

![The Online tab with the list of sources](user-guide/08-online.png)

ArchViz asks no website until you allow it. On the *Online* tab open *Sources*, press
*Add source* beside Poly Haven or ambientCG (free libraries), or add a maker's site or a
folder of your own, and approve its domain when asked. Then choose *Materials* or *Models*,
type a word and press *Search*. A download waits under *Waiting for you* at the top of the
window until you review it. The *Rules* tab holds the spending cap and what the assistant
may do. ArchViz never buys anything by itself.
One download runs at a time, yours or the assistant's. *Stop download*, on the Online tab
and in the Assistant tab, ends it and keeps nothing.

A folder of your own is searched by the names of its files and folders, nested ones
included: model files (GLB, glTF, STEP) under *Models*, folders of images under *Materials*.

What you approve (sources, domains, your own folders, what the assistant may do, the
spending cap, purchases and the auto-commit level) is kept for you on this computer, not in
the project folder, so a folder someone sends you approves nothing. A project you move or
copy asks again. If a folder lists approvals or a level of its own, ArchViz shows them once
and you tick the ones to grant.

## 9. The assistant

The box at the bottom right, *Ask for a change*, takes plain language, such as "add a window
3 feet wide, 4 feet from the north wall". The assistant does no arithmetic. ArchViz works out
every position and shows the result as a proposal, and nothing changes until you press
*Confirm* (unless you turn on auto-commit under *Project*, *Settings*; leave it off unless
you mean it).

It needs your own OpenAI key, and you pay OpenAI for what you use. Add the key once in
Windows *Credential Manager*, under *Windows Credentials*, *Add a generic credential*:
address `https://api.openai.com/v1`, user name `AIArchViz`, password: your key. What you type
and facts about your project are sent to OpenAI; *Data sent to OpenAI* on the *Assistant*
tab says which. You can ignore the assistant entirely.

## 10. Export

![The Export menu](user-guide/09-export.png)

Press *Export…*, choose a format, then the folder to write to. Files are named after the
project folder (`Shop.dxf`, `Shop.glb`, `Shop.ifc`, `Shop-scene`).

- **DXF plan (.dxf)** for AutoCAD: walls, openings, door swings, equipment and your
  dimensions, in inches.
- **3D model (.glb)** for 3D viewers and Blender.
- **IFC model (.ifc)** (IFC4) for building software such as FreeCAD. It holds walls with their
  layers, openings, doors, windows, rooms, and equipment and lights as plain boxes. It leaves
  out:
  - slabs, ceilings, roofs and coverings;
  - your dimensions, colors and textures;
  - the slope of a wall's top: a wall under a shed roof is level at its highest point;
  - door and window styles: each is a plain panel.
- **Scene Package (folder)** for the walk-through viewer. Keep the folder together.

Exporting again to the same place asks first: *Replace* writes over the old files, *Cancel*
leaves them. A scene folder keeps the choices you made in the viewer and any file you put
there yourself. A folder that is not a scene package of this project is never written over.

If the line at the bottom says the model is *provisional*, some values are still Proposed;
confirm them before sending it to anyone.

### The walk-through keeps itself up to date: change, then `R`

You do not need to export to look at your work in the walk-through viewer. While a project is
open, ArchViz keeps a scene folder named `scene-package` inside the project folder, and
rewrites what changed after every change you, the assistant or another program make,
undo and redo included. Proposals you have not confirmed are not in it.

1. Press *Launch in UE5* on the top bar. ArchViz writes what is not yet written and starts
   the viewer on that folder.
2. Change something in ArchViz.
3. Go to the viewer and press `R`.

At the bottom right ArchViz says *Package updating…* and then *Package up to date*. If it
says *Package out of date*, the line at the bottom says why; it tries again by itself.
Closing a project waits for the update to finish. To stop the updates for a project, untick
*Export…*, *Keep the scene package up to date*. *Save copy…* leaves the folder out; the copy
makes its own when it is opened.

## 11. When something looks wrong

- **A message in the proposal bar or the line at the bottom:** read it before you confirm.
- **Orange walls:** they are not yet tied down by enough dimensions.
- **A value with `~`:** it is off the 1/16 inch grid. Retype it if you need it exact.
- **You pressed Confirm by mistake:** press *Undo*.
- **The program closed unexpectedly:** open the project again. Confirmed changes are saved.

## 12. The walk-through viewer

The viewer shows a Scene Package with real lighting. For the project you have open, press
*Launch in UE5* on the top bar: it also works with the automatic updates switched off. Each
press starts another viewer, so afterwards use `R` in the one already open. If the line at
the bottom says no viewer was found, install ArchViz with its installer and start the
installed program, or, in a copy of the source, run `cargo xtask ue-build`.

To show another scene folder, start the viewer yourself. **Started from the Start menu it is
empty: it has to be told which folder to show.** Press `Windows`+`R` and enter the line below
on one line, with your version number and your scene folder. (Or ask whoever set up your
computer to make you a shortcut that does it.)

```text
"%LOCALAPPDATA%\Programs\ArchViz\0.4.0\viewer\ArchVizHost.exe" -ArchVizPackage="C:\Jobs\Shop-scene"
```

| Key | What it does |
| --- | --- |
| `W` `A` `S` `D`, mouse | Walk and look around. |
| `E` | Open or close the door you are looking at. On anything else, switch to its next choice (material, model or light). |
| `Shift`+`E` | For a light's color, change only that one light. |
| `Q` | If it offers more than one kind of choice, pick which `E` changes. |
| `1` to `9` | Jump to a saved viewpoint, if the scene has any. |
| Tap `T` | Set the sun by date and time, or by direction. |
| Hold `T`, move the mouse | Move the sun. By direction the wheel raises or lowers it; by date and time the mouse changes the time of day and the wheel the date. `Backspace` puts it back. |
| `P` | Take a picture (saved in the viewer's `Saved` folder). |
| `R` | Load the scene folder again, after a change in ArchViz. |
| `Esc` | Open or close the menu. |
| `Alt`+`F4` | Close. |

A small ring marks the middle of the screen. It turns blue when `E` would change what you are
looking at, and the words under it say what that is and its value now. What a key did shows at
the bottom for a few seconds; a problem, in red, stays until you press another of these keys.

Hinged, barn and garage doors open. A closed one stops you; an open one lets you through. A
door waits while you stand in its way, and every door is closed again after `R`. A *Plain* door
does not open and can be walked through.

`R` keeps a choice you made with `E`, unless ArchViz has since chosen something else for the
same thing; then you see ArchViz's. If the folder is still being written when you press `R`,
the viewer keeps what is on screen, tries again for a few seconds and then says so; press
`R` again.

The viewer checks every file it reads against the folder's `manifest.sha256`. A folder in which
a file was changed by hand, or is not listed, is not loaded, and the message names that file.
Export the scene again to repair it.

`Esc` pauses and opens a menu at the right, with a mouse pointer. Press `Esc` again or click
*Resume* to go back to walking; *Quit* closes the viewer at once. It has four tabs:

- **Project:** what is loaded and when it was written, the folder, *Reload*, the saved
  viewpoints (click one, or press its number, to go there) and the *Proposed values*, which
  are the values that were assumed. Click a line of that list to see each value.
- **Light:** under *Sun*, *Date and time* or *Direction*, the same choice a tap of `T` makes.
  By direction: *Bearing* (clockwise from the top of the plan) and *Elevation*. By date and
  time: *Date* and *Time*, which start at the site's date at noon. *Default sun* goes back.
  Under *Lamps*, the lighting choices of each room, which do what `E` does. The sun is not
  kept when you close the viewer.

  Date and time needs to know where the building is. In ArchViz, on the *Project* tab, open
  *Site*, choose *Add site…*, type the latitude and longitude (south and west are negative),
  the UTC offset of standard time, the daylight saving rule and the north bearing (degrees
  clockwise from true north to the top of the plan), then export again.
- **Display:** *Quality*, *Render scale* (lower is faster and less sharp), *Field of view*,
  the *Frame time* now, *Full screen* or *Window*, *V-Sync* and *Default display*. These are
  kept when you close the viewer.
- **Controls:** how fast the view turns with the mouse (*Sensitivity*, kept when you close
  the viewer) and the keys.

Choices you make with `E` are recorded in the scene folder; ask your designer if you want
them brought back into the project.

## 13. Handy keys in ArchViz

| Key | What it does |
| --- | --- |
| `Esc` | Leave the current tool and drop what you are drawing. |
| `Enter` | Finish a run of walls, or apply a number you typed. |
| `Delete` | Propose removing what is selected. |
| `Ctrl+Z`, `Ctrl+Y` | Undo and redo. |
| `Ctrl+C`, `Ctrl+V` | Copy the selected item of equipment; paste it at the pointer (in 3D, beside it). |
| `Ctrl+D` | Duplicate the selected item beside itself. |
| `3` | Switch between plan and 3D. |
| `Home`, `F` | Fit everything; zoom to the selection. |
