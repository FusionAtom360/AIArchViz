//! The twelve pages of the walkthrough (T-208, T-333n). The words are the
//! built words, moved into a goal, numbered actions and notes; only the
//! titles' numbers and the three names in walkthrough-flow.md changed.

/// The part of the shed the figure shows in the selection blue.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Part {
    /// The whole shed, nothing marked.
    None,
    OutsideWalls,
    InsideWall,
    DoorA,
    DoorB,
    Window,
    Rooms,
    Workbench,
}

/// One page: its title, its goal (white), its numbered actions, its notes
/// (small and grey) and the part of the shed it is about.
pub(crate) struct Page {
    pub title: &'static str,
    pub goal: &'static str,
    pub actions: &'static [&'static str],
    pub notes: &'static [&'static str],
    pub highlight: Part,
}

pub(crate) const PAGES: &[Page] = &[
    Page {
        title: "How ArchViz works",
        goal: "In these pages you make a small shed. Use Next and Back below; the panel stays \
               open while you work.",
        actions: &[
            "Nothing in the model changes until you press Confirm. What you draw or type is \
             first a proposal, including the first storey and origin datum and a change of \
             default unit.",
            "A proposal appears in a colored bar above the line at the bottom. Read the \
             text there, then press Confirm or Discard; Details opens the rest in the \
             Assistant tab. Undo takes a confirmed change back.",
            "Esc leaves a tool. Do that before selecting things on the plan: Esc until the \
             line at the bottom begins with Select.",
            "The line at the bottom says what to do next. Scroll to zoom; drag with the \
             right button to move the view.",
        ],
        notes: &[],
        highlight: Part::None,
    },
    Page {
        title: "Start a new project",
        goal: "On the start screen, press Browse… and choose an empty folder for the project.",
        actions: &[
            "Under New project, type Shed in Project name and in Building name, then \
                    press Create project.",
        ],
        notes: &[
            "Default unit says how a number typed without a unit is read. The lengths in \
             these pages carry their units, so you can leave it. Once a project is open, it \
             is in the Project tab.",
        ],
        highlight: Part::None,
    },
    Page {
        title: "The outside walls",
        goal: "The shed is 16'-0\" wide (west to east) and 12'-0\" deep (south to north), \
               outside. North is up. All walls are new and 0'-6\" thick.",
        actions: &[
            "Press Walls in the rail at the left. The first time, this proposes the storey \
             and origin datum: press Confirm.",
            "In the panel at the right, type 0'-6\" in Thickness and leave Existing off.",
            "Click the four corners of a rectangle, starting on the purple dot named Origin \
             (the origin datum), then click the first corner again to close it. Rough sizes \
             are fine. Confirm.",
            "The walls are orange until dimensions tie them to each other and to the origin \
             datum. Press Dimension and make four, each by clicking two things, typing the \
             value, then Propose and Confirm:\n\
             • the origin datum and the outside face of the west wall: 0'-0\"\n\
             • the origin datum and the outside face of the south wall: 0'-0\"\n\
             • the outside faces of the west and east walls: 16'-0\"\n\
             • the outside faces of the south and north walls: 12'-0\"",
        ],
        notes: &[
            "The line at the bottom names what is under the pointer. Click a face partway \
             along its wall, away from the corners.",
        ],
        highlight: Part::OutsideWalls,
    },
    Page {
        title: "The inside wall",
        goal: "It runs north to south. Its center is 6'-0\" from the inside face of the west \
               wall.",
        actions: &[
            "Press Walls. Click the middle of the south wall's thickness about where \
             the new wall goes, then the north wall, and press Enter. Confirm. The south \
             and north walls are each split in two, so that the walls join.",
            "Press Dimension. Click the inside face of the west wall, then the center of \
             the inside wall, type 6'-0\" and Propose, then Confirm.",
        ],
        notes: &[],
        highlight: Part::InsideWall,
    },
    Page {
        title: "Door A",
        goal: "In the south wall, 3'-0\" wide and 6'-8\" high, its near edge 1'-0\" from the \
               inside face of the west wall.",
        actions: &[
            "Press Opening and, in the panel, Door. Click once on the south wall, in \
             the west room, nearer the west end.",
            "Type 1'-0\" in Offset, 3'-0\" in Width and 6'-8\" in Height. Press Propose, \
             then Confirm.",
        ],
        notes: &["The panel says what it measures from: the west wall's face."],
        highlight: Part::DoorA,
    },
    Page {
        title: "Door B",
        goal: "In the inside wall, 2'-8\" wide and 6'-8\" high, its near edge 2'-0\" from the \
               inside face of the south wall.",
        actions: &[
            "With the Opening tool and Door, click once on the inside wall near its south \
             end.",
            "Type 2'-0\" in Offset, 2'-8\" in Width and 6'-8\" in Height. Press Propose, \
             then Confirm.",
        ],
        notes: &[],
        highlight: Part::DoorB,
    },
    Page {
        title: "The window",
        goal: "In the south wall, 3'-0\" wide and 3'-0\" high, bottom 3'-0\" above the floor, \
               its near edge 2'-0\" from the inside face of the east wall.",
        actions: &[
            "With the Opening tool, press Window. Click once on the south wall, in the east \
             room, nearer the east end.",
            "The Offset box has a minus sign, because offsets count toward the wall's far \
             end. Keep the sign: type -2'-0\". If your box has no minus sign, type 2'-0\".",
            "Type 3'-0\" in Width, 3'-0\" in Height and 3'-0\" in Sill. Press Propose, then \
             Confirm.",
        ],
        notes: &[],
        highlight: Part::Window,
    },
    Page {
        title: "The rooms",
        goal: "Two rooms, Office (west) and Shop (east), each with a floor and a ceiling.",
        actions: &[
            "Press Room and click inside the west room. Type Office in Name, leave \
             Floor slab and Ceiling ticked, press Propose, then Confirm.",
            "Do the same inside the east room with the name Shop.",
        ],
        notes: &[],
        highlight: Part::Rooms,
    },
    Page {
        title: "The workbench",
        goal: "6'-0\" wide, 2'-0\" deep and 3'-0\" high, in the Shop, 0'-6\" from both the \
               north wall and the east wall.",
        actions: &[
            "Press Equipment, then New type. Type Workbench, 6'-0\", 2'-0\" and 3'-0\" \
             in the boxes, press Create type, then Confirm.",
            "Press the Type field in the panel and pick Workbench. Click in the Shop near its \
             north-east corner, clear of the walls, press Propose, then Confirm.",
            "Press Dimension. Click the workbench's north edge, then the inside face of the \
             north wall, type 0'-6\", Propose and Confirm. Do the same with its east edge \
             and the east wall.",
        ],
        notes: &[],
        highlight: Part::Workbench,
    },
    Page {
        title: "Look in 3D",
        goal: "Press 3D in the top bar and drag to look around. Fit shows the whole shed.",
        actions: &["Press Plan to come back to the plan."],
        notes: &[],
        highlight: Part::None,
    },
    Page {
        title: "A change",
        goal: "The inside wall must move: its center is now 6'-6\" from the inside face of \
               the west wall.",
        actions: &[
            "Press Esc until the line at the bottom begins with Select. Double-click the \
             6'-0\" dimension on the plan, type 6'-6\" and press Propose.",
            "The review shows what moves, and the plan shows it too. Press Confirm.",
        ],
        notes: &[],
        highlight: Part::InsideWall,
    },
    Page {
        title: "Finished",
        goal: "Your work is already saved: each Confirm is saved as it is made.",
        actions: &[
            "Required parameters, in the Constraints tab at the right, lists values the app \
             assumed, marked Proposed, such as wall finishes and heights. For this shed they \
             can be left Proposed. Type a value only if you know it.",
            "Tell us when you think you are finished. The ? at the top opens these pages \
             again.",
        ],
        notes: &[],
        highlight: Part::None,
    },
];
