# ArchViz user guide

ArchViz turns the dimensions on your paper plan into an exact floor plan, a 3D model and the
files your CAD program and the Unreal Engine viewer need. You say what each measurement is.
ArchViz works out where everything goes, and it never moves anything you did not ask it to
move. The pictures below show the example shop that comes with the program.

## 1. The ideas in one minute

- **You give measurements; the program does the math.** You never type a coordinate. You
  say "this wall is 18 feet long" or "the window is 9 feet from that wall".
- **Nothing changes until you press Confirm.** Every edit is first shown as a proposal, with
  a sentence that says what will happen. If it is not what you meant, press Discard.
- **Lengths are in feet and inches.** They are shown to 1/16 of an inch. A value with a `~`
  in front of it is not on that 1/16 inch grid, so it is a close figure, not an exact one.
- **Everything can be undone.** Undo and Redo are on the top bar, and `Ctrl+Z` and
  `Ctrl+Y` work when no text box is selected.
- **The program tells you what it has guessed.** A value ArchViz had to assume (a wall
  thickness you did not state, for example) is marked *proposed*, and it is listed on the
  right under "Required parameters" until you type a value to confirm it.

## 2. Start a project

![The shop project open in the plan view](user-guide/01-plan.jpg)

The strip at the top holds the project controls.

- **Open an existing project:** type or paste its folder in *Project folder*, or press
  *Browse...* or *Recent*, then press *Open*. The right panel shows the folder and its
  version number. Each confirmed change is saved as it is made, so there is no Save button.
- **Start a new one:** type a name in *New project name*, a building name, choose
  *Inches* or *Feet* as the default unit, and press *Create in project folder*.
- **Keep a copy:** type a name in *Save a copy as* and press *Save copy*.
- **Close:** press *Close*.

A project is a folder. Copy the whole folder to move or back it up.

## 3. Read the plan

The big area is the plan, seen from above.

- White lines are walls, each with a label such as `W-001`. Green boxes are equipment.
  Dashed lines with numbers are the dimensions you gave.
- Scroll to zoom. Drag with the right mouse button to pan. *Fit* shows the whole plan,
  and *Frame selected* zooms to what you have selected.
- The bottom right shows the scale and the pointer's position in feet and inches.
- The line at the bottom explains what the current tool is waiting for. Read it when you are
  not sure what to do next.

Click something to select it. The right panel then tells you what it is. In the picture
below a window in wall `W-002` is selected: the panel shows its position, width, height and
sill height, and what each one was based on (here *UserStated*, meaning you said it).

![A selected window, with its measurements on the right](user-guide/04-window.jpg)

To move the window, type a new distance in the box (for example `9'-6"`) and press *Move*.
The program shows what the change will do before it happens.

## 4. Give a measurement

Press *Dimension* at the bottom, then:

1. Click the first thing you are measuring from: a wall face, a wall's center line or a datum
   (a named point such as *Origin*).
2. Click the second thing.
3. Type the distance in the panel on the right. The box repeats what it understood, for
   example "reads as 9'-0"". Check it.
4. Press *Propose*, read the sentence under the plan, and press *Confirm*.

![The Dimension tool waiting for the first reference](user-guide/02-dimension.jpg)

Under *Dimension kind* on the right you can choose *Distance* (the usual choice), *Align*,
*Equal*, *Fixed* or *Diagonal*. If two measurements disagree, ArchViz does not pick one. It
names both measurements and waits for you to decide. Press `Esc` to leave the tool.

## 5. Build the plan

The tools at the bottom left each have a hint on the status line.

| Tool | What it does |
| --- | --- |
| *Draw walls* | Click each corner. Click the first corner again to close the shape. Press `Enter` or double-click to finish, `Esc` to cancel. |
| *Opening tool* | Click on a wall to place a door, window or plain opening. Click a reference along the wall to measure from it. |
| *Equipment tool* | Click where the center of a piece of equipment goes. |
| *Room tool* | Click inside a ring of walls to make the room, its floor and its ceiling. |
| *Measure* | Click two points to read the distance across, up and straight. Nothing is changed. |
| *Phases* | Show existing, new and demolished walls together. |

Everything you draw becomes a proposal first. Press *Confirm* to keep it or *Discard* to
drop it. *Delete* removes what is selected, and the review panel lists everything that goes
with it, such as a window in a wall you are deleting.

The right panel also shows *Required parameters*: values the program assumed and marked
*proposed*, such as a wall thickness. Type a value to confirm each one when you know it.

### Auto-commit

*Auto-commit* on the right is *Off*, so every change waits for Confirm. Leave it off unless
you are doing a long run of small edits you trust.

## 6. See it in 3D

Press *3D* at the bottom left of the drawing.

![The shop in 3D](user-guide/05-3d.jpg)

- **Orbit:** drag to turn the model, drag with the right button to pan, scroll to zoom.
  Double-click to turn about a point.
- **Walk:** move through the building at eye height.
- **Measure:** click two points to read the distance between them.
- **Section:** tick *Section* and type a height, such as `4'`, to cut the building at that
  height. *Keep below* chooses which half you keep.

Press *Plan*, beside it, to return to the plan.

## 7. Export

Press *Export* at the top, choose a format, then choose the folder to write to. The files
are named after the project (`Shop.dxf`, `Shop.glb`, `Shop-scene`), and the status line at
the bottom says what was written and where.

![The Export menu](user-guide/03-export.jpg)

- **DXF plan (.dxf)** for AutoCAD. It carries the walls, openings, equipment and the
  dimensions you gave, in inches, so it lays over your own drawing.
- **3D model (.glb)** for 3D viewers and Blender.
- **Scene Package (folder)** for the Unreal Engine viewer. Keep the folder together.

If some values in the plan are still *proposed* (section 5), the status line says the
exported model is provisional. Confirm them first if the export is for anyone else.

## 8. The assistant

The *Assistant* section on the right lets an AI assistant propose changes in plain
language, such as "add a window 3 feet wide, 4 feet from the north wall". The assistant
does not do any arithmetic. ArchViz works out every position, shows its proposal in the same
review panel, and nothing changes until you press *Confirm*. If an instruction could mean
two things, you will be asked which. You can ignore the assistant entirely.

## 9. When something looks wrong

- **A message in the review panel:** read it before you confirm. It names what is in
  conflict, for example two measurements that cannot both be true.
- **A value with `~`:** it is off the 1/16 inch grid. Retype it if you need it exact.
- **You pressed Confirm by mistake:** press *Undo* on the top bar.
- **The program closed unexpectedly:** open the project again. Every confirmed change was
  saved when it was made.

## 10. Handy keys

| Key | What it does |
| --- | --- |
| `Esc` | Leave the current tool and drop what you are drawing. |
| `Enter` | Finish a run of walls. |
| `Delete` | Propose removing the selected wall, opening, equipment or slab. |
| `Ctrl+Z`, `Ctrl+Y` | Undo and redo (not while you are typing in a box). |
| Scroll, right-drag | Zoom and pan the plan. |
