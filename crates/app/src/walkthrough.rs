//! The first-run walkthrough (T-208, spec 3.1; Q-101 (5)).
//!
//! A panel at the left that takes a new user through a small shed, one page
//! at a time, following the gate G-5 card. It opens by itself until it has
//! been closed once, which a marker file in the user's app data folder
//! remembers, never a file in a project. It only shows text: it changes no
//! model and the app computes nothing for it.

use crate::App;
use eframe::egui;
use std::path::PathBuf;

/// The width the panel opens at.
const WIDTH: f32 = 300.0;

/// One page: its title and its paragraphs.
pub(crate) struct Page {
    pub title: &'static str,
    pub lines: &'static [&'static str],
}

pub(crate) const PAGES: &[Page] = &[
    Page {
        title: "How ArchViz works",
        lines: &[
            "In these pages you make a small shed. Use Next and Back below; the panel stays \
             open while you work.",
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
    },
    Page {
        title: "Start a new project",
        lines: &[
            "On the start screen, press Browse… and choose an empty folder for the project.",
            "Under New project, type Shed in Project name and in Building name, then press \
             Create project.",
            "Default unit says how a number typed without a unit is read. The lengths in \
             these pages carry their units, so you can leave it. Once a project is open, it \
             is in the menu of the project's name in the top bar.",
        ],
    },
    Page {
        title: "1. The outside walls",
        lines: &[
            "The shed is 16'-0\" wide (west to east) and 12'-0\" deep (south to north), \
             outside. North is up. All walls are new and 0'-6\" thick.",
            "Press Walls in the rail at the left. The first time, this proposes the storey and origin datum: \
             press Confirm.",
            "In the panel at the right, type 0'-6\" in Thickness and leave Existing off.",
            "Click the four corners of a rectangle, starting on the purple dot named Origin (the origin datum), then click \
             the first corner again to close it. Rough sizes are fine. Confirm.",
            "The walls are orange until dimensions tie them to each other and to the origin \
             datum. Press Dimension and make four, each by clicking two things, typing the \
             value, then Propose and Confirm:",
            "• the origin datum and the outside face of the west wall: 0'-0\"",
            "• the origin datum and the outside face of the south wall: 0'-0\"",
            "• the outside faces of the west and east walls: 16'-0\"",
            "• the outside faces of the south and north walls: 12'-0\"",
            "The line at the bottom names what is under the pointer. Click a face partway \
             along its wall, away from the corners.",
        ],
    },
    Page {
        title: "2. The inside wall",
        lines: &[
            "It runs north to south. Its center is 6'-0\" from the inside face of the west \
             wall.",
            "Press Walls. Click the middle of the south wall's thickness about where \
             the new wall goes, then the north wall, and press Enter. Confirm. The south \
             and north walls are each split in two, so that the walls join.",
            "Press Dimension. Click the inside face of the west wall, then the center of \
             the inside wall, type 6'-0\" and Propose, then Confirm.",
        ],
    },
    Page {
        title: "3. Door A",
        lines: &[
            "In the south wall, 3'-0\" wide and 6'-8\" high, its near edge 1'-0\" from the \
             inside face of the west wall.",
            "Press Opening and, in the panel, Door. Click once on the south wall, in \
             the west room, nearer the west end.",
            "The panel says what it measures from: the west wall's face. Type 1'-0\" in \
             Offset, 3'-0\" in Width and 6'-8\" in Height. Press Propose, then Confirm.",
        ],
    },
    Page {
        title: "4. Door B",
        lines: &[
            "In the inside wall, 2'-8\" wide and 6'-8\" high, its near edge 2'-0\" from the \
             inside face of the south wall.",
            "With the Opening tool and Door, click once on the inside wall near its south \
             end.",
            "Type 2'-0\" in Offset, 2'-8\" in Width and 6'-8\" in Height. Press Propose, \
             then Confirm.",
        ],
    },
    Page {
        title: "5. The window",
        lines: &[
            "In the south wall, 3'-0\" wide and 3'-0\" high, bottom 3'-0\" above the floor, \
             its near edge 2'-0\" from the inside face of the east wall.",
            "With the Opening tool, press Window. Click once on the south wall, in the east \
             room, nearer the east end.",
            "The Offset box has a minus sign, because offsets count toward the wall's far \
             end. Keep the sign: type -2'-0\". If your box has no minus sign, type 2'-0\".",
            "Type 3'-0\" in Width, 3'-0\" in Height and 3'-0\" in Sill. Press Propose, then \
             Confirm.",
        ],
    },
    Page {
        title: "6. The rooms",
        lines: &[
            "Two rooms, Office (west) and Shop (east), each with a floor and a ceiling.",
            "Press Room and click inside the west room. Type Office in Name, leave \
             Floor slab and Ceiling ticked, press Propose, then Confirm.",
            "Do the same inside the east room with the name Shop.",
        ],
    },
    Page {
        title: "7. The workbench",
        lines: &[
            "6'-0\" wide, 2'-0\" deep and 3'-0\" high, in the Shop, 0'-6\" from both the \
             north wall and the east wall.",
            "Press Equipment, then New type. Type Workbench, 6'-0\", 2'-0\" and 3'-0\" \
             in the boxes, press Create type, then Confirm.",
            "Press Workbench in the panel, click in the Shop near its north-east corner, \
             clear of the walls, press Propose, then Confirm.",
            "Press Dimension. Click the workbench's north edge, then the inside face of the \
             north wall, type 0'-6\", Propose and Confirm. Do the same with its east edge \
             and the east wall.",
        ],
    },
    Page {
        title: "8. Look in 3D",
        lines: &[
            "Press 3D in the top bar and drag to look around. Fit shows the whole shed.",
            "Press Plan to come back to the plan.",
        ],
    },
    Page {
        title: "9. A change",
        lines: &[
            "The inside wall must move: its center is now 6'-6\" from the inside face of \
             the west wall.",
            "Press Esc until the line at the bottom begins with Select. Double-click the \
             6'-0\" dimension on the plan, type 6'-6\" and press Propose.",
            "The review shows what moves, and the plan shows it too. Press Confirm.",
        ],
    },
    Page {
        title: "10. Finished",
        lines: &[
            "Your work is already saved: each Confirm is saved as it is made.",
            "Required parameters, in the panel at the right, lists values the app assumed, \
             marked Proposed, such as wall finishes and heights. For this shed they can be \
             left Proposed. Type a value only if you know it.",
            "Tell us when you think you are finished. Walkthrough, at the top, opens these \
             pages again.",
        ],
    },
];

/// Whether the panel is shown, and which page.
#[derive(Debug, Default)]
pub(crate) struct Walkthrough {
    pub open: bool,
    pub page: usize,
    /// The marker written when the panel is closed; None in tests.
    pub seen: Option<PathBuf>,
}

/// The marker's place, beside the Recent list.
pub(crate) fn seen_file() -> Option<PathBuf> {
    crate::recent::settings_file().map(|f| f.with_file_name("walkthrough-seen"))
}

impl Walkthrough {
    /// The walkthrough as the app starts: open unless `seen` exists.
    pub(crate) fn at_start(seen: Option<PathBuf>) -> Walkthrough {
        Walkthrough {
            open: !seen.as_ref().is_some_and(|f| f.exists()),
            page: 0,
            seen,
        }
    }
}

impl App {
    /// Opens the walkthrough where it was left, or closes it.
    pub(crate) fn toggle_walkthrough(&mut self) {
        if self.walkthrough.open {
            self.close_walkthrough();
        } else {
            self.walkthrough.open = true;
        }
    }

    /// Closes the walkthrough and remembers that it has been seen. A marker
    /// that cannot be written costs only a second showing, so it is said,
    /// not fatal.
    fn close_walkthrough(&mut self) {
        self.walkthrough.open = false;
        if let Some(file) = &self.walkthrough.seen {
            let written = file
                .parent()
                .map_or(Ok(()), std::fs::create_dir_all)
                .and_then(|()| std::fs::write(file, b""));
            if let Err(e) = written {
                self.message = format!("The walkthrough will open again next time: {e}");
            }
        }
    }

    /// The walkthrough, a panel at the left while it is open: the buttons,
    /// then the page.
    pub(crate) fn walkthrough_panel(&mut self, ui: &mut egui::Ui) {
        if !self.walkthrough.open {
            return;
        }
        let mut close = false;
        egui::Panel::left("walkthrough")
            .resizable(true)
            .default_size(WIDTH)
            .show(ui, |ui| {
                let page = &mut self.walkthrough.page;
                ui.horizontal_wrapped(|ui| {
                    if ui
                        .add_enabled(*page > 0, egui::Button::new("Back"))
                        .clicked()
                    {
                        *page -= 1;
                    }
                    if ui
                        .add_enabled(*page + 1 < PAGES.len(), egui::Button::new("Next"))
                        .clicked()
                    {
                        *page += 1;
                    }
                    ui.label(format!("Page {} of {}", *page + 1, PAGES.len()));
                    close = ui.button("Close walkthrough").clicked();
                });
                ui.separator();
                // Each page starts at its top.
                egui::ScrollArea::vertical().id_salt(*page).show(ui, |ui| {
                    if let Some(p) = PAGES.get(*page) {
                        ui.heading(p.title);
                        for line in p.lines {
                            ui.add_space(6.0);
                            ui.label(*line);
                        }
                    }
                });
            });
        if close {
            self.close_walkthrough();
        }
    }
}

#[cfg(test)]
mod tests;
