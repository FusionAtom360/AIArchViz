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
            "The review of a proposal appears at the top of the panel at the right, in a \
             colored frame. Read the text there, then press Confirm or Discard. Undo takes \
             a confirmed change back.",
            "Esc leaves a tool. Do that before selecting things on the plan: Esc until the \
             line at the bottom begins with Select.",
            "The line at the bottom says what to do next. Scroll to zoom; drag with the \
             right button to move the view.",
        ],
    },
    Page {
        title: "Start a new project",
        lines: &[
            "At the top, press Browse… and choose an empty folder for the project.",
            "Type Shed in New project name and in Building name, then press Create in \
             project folder.",
            "Default unit, at the top, says how a number typed without a unit is read. The \
             lengths in these pages carry their units, so you can leave it.",
        ],
    },
    Page {
        title: "1. The outside walls",
        lines: &[
            "The shed is 16'-0\" wide (west to east) and 12'-0\" deep (south to north), \
             outside. North is up. All walls are new and 0'-6\" thick.",
            "Press Draw walls. The first time, this proposes the storey and origin datum: \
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
            "Press Draw walls. Click the middle of the south wall's thickness about where \
             the new wall goes, then the north wall, and press Enter. Confirm. The south \
             and north walls are each split in two, so that the walls join.",
            "Press Dimension. Click the inside face of the west wall, then the center of \
             the inside wall, type 6'-0\" and Propose.",
            "The review lists Conflicts, because the split kept the length of each piece. \
             Press Make reference on each of the two buttons that name the distance from \
             node. Then Confirm.",
        ],
    },
    Page {
        title: "3. Door A",
        lines: &[
            "In the south wall, 3'-0\" wide and 6'-8\" high, its near edge 1'-0\" from the \
             inside face of the west wall.",
            "Press Opening tool and, in the panel, Door. Click once on the south wall, in \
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
            "Press Room tool and click inside the west room. Type Office in Name, leave \
             Floor slab and Ceiling ticked, press Propose, then Confirm.",
            "Do the same inside the east room with the name Shop.",
        ],
    },
    Page {
        title: "7. The workbench",
        lines: &[
            "6'-0\" wide, 2'-0\" deep and 3'-0\" high, in the Shop, 0'-6\" from both the \
             north wall and the east wall.",
            "Press Equipment tool, then New type. Type Workbench, 6'-0\", 2'-0\" and 3'-0\" \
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
            "Press 3D view and drag to look around. Fit shows the whole shed.",
            "Press 3D view again to come back to the plan.",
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
mod tests {
    use super::*;
    use crate::dimension;
    use crate::info_ui::wall_label;
    use crate::opening;
    use crate::review::Choice;
    use crate::session::Session;
    use crate::test_support::*;
    use archviz_core::{OpeningKind, ProjectUnit, format_length, reference_coordinate};

    fn all_text() -> String {
        PAGES
            .iter()
            .flat_map(|p| std::iter::once(p.title).chain(p.lines.iter().copied()))
            .collect::<Vec<_>>()
            .join("\n")
    }

    fn temp(tag: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("archviz-walkthrough-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    /// Q-101 (5): what gate G-5 found unclear is said.
    #[test]
    fn it_says_what_gate_g5_found_unclear() {
        let text = all_text();
        for said in [
            "Nothing in the model changes until you press Confirm",
            "storey and origin datum",
            "default unit",
            "at the top of the panel at the right",
            "Esc leaves a tool",
            "orange",
            "tie them to each other and to the origin datum",
            "can be left Proposed",
        ] {
            assert!(text.contains(said), "{said:?} is not said");
        }
        // The G-5 card's ten steps, each a page, after the one that says
        // how the app works and the one that makes the project.
        for step in 1..=10 {
            let start = format!("{step}. ");
            assert!(
                PAGES.iter().any(|p| p.title.starts_with(&start)),
                "no page for step {step}"
            );
        }
        assert_eq!(PAGES.len(), 12);
        assert!(PAGES.iter().all(|p| !p.lines.is_empty()));
    }

    /// Every length in the text reads, and is written as the app writes it.
    #[test]
    fn every_length_is_in_feet_inches_as_the_app_shows_it() {
        let text = all_text();
        let mut found = 0;
        for word in text.split([' ', '\n', '(', ')', ',', ';']) {
            let word = word.trim_end_matches(['.', ':']);
            if !word.starts_with(|c: char| c.is_ascii_digit() || c == '-')
                || !word.contains(['\'', '"'])
            {
                continue;
            }
            found += 1;
            let value = dimension::parse_signed(word, ProjectUnit::Inches)
                .unwrap_or_else(|e| panic!("{word}: {e}"));
            assert_eq!(format_length(value), word);
        }
        assert!(found > 15, "only {found} lengths");
    }

    #[test]
    fn it_opens_on_first_run_and_stays_closed_after_close() {
        let dir = temp("first-run");
        let seen = dir.join("data").join("walkthrough-seen");
        let ctx = context();
        let mut app = App::new();
        assert!(!app.walkthrough.open, "tests and App::new start without it");
        app.walkthrough = Walkthrough::at_start(Some(seen.clone()));
        assert!(app.walkthrough.open);
        let drawn = texts(&ctx, &mut app);
        let has = |drawn: &[(String, egui::Rect)], s: &str| drawn.iter().any(|(t, _)| t == s);
        assert!(has(&drawn, PAGES[0].title), "{drawn:?}");
        assert!(has(&drawn, "Page 1 of 12"));

        click_on(&ctx, &mut app, "Next");
        assert_eq!(app.walkthrough.page, 1);
        assert!(has(&texts(&ctx, &mut app), PAGES[1].title));
        click_on(&ctx, &mut app, "Back");
        assert_eq!(app.walkthrough.page, 0);
        // Back does nothing on the first page, Next nothing on the last.
        click_on(&ctx, &mut app, "Back");
        assert_eq!(app.walkthrough.page, 0);
        app.walkthrough.page = PAGES.len() - 1;
        click_on(&ctx, &mut app, "Next");
        assert_eq!(app.walkthrough.page, PAGES.len() - 1);
        assert!(!seen.exists(), "written before Close");

        click_on(&ctx, &mut app, "Close walkthrough");
        assert!(!app.walkthrough.open);
        assert!(seen.exists(), "{}", app.message);
        assert!(!has(&texts(&ctx, &mut app), "Close walkthrough"));
        assert!(!Walkthrough::at_start(Some(seen)).open, "next run");

        // The top bar opens it again, with or without a project.
        click_on(&ctx, &mut app, "Walkthrough");
        assert!(app.walkthrough.open);
        click_on(&ctx, &mut app, "Walkthrough");
        assert!(!app.walkthrough.open);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn opening_a_project_leaves_the_walkthrough_where_it_is() {
        let mut app = App::new();
        app.walkthrough.open = true;
        app.walkthrough.page = 3;
        let _dir = fresh_project(&mut app, "walkthrough-reset");
        assert!(app.walkthrough.open);
        assert_eq!(app.walkthrough.page, 3);
    }

    #[test]
    fn the_marker_is_beside_the_recent_list() {
        let seen = seen_file().unwrap_or_else(|| panic!("no app data folder"));
        let recent = crate::recent::settings_file().unwrap_or_else(|| panic!("none"));
        assert_eq!(seen.parent(), recent.parent());
        assert_ne!(seen, recent);
    }

    // The shed, made as the pages say: every pick is a click on the plan and
    // every button is pressed by its name. Boxes are filled with the text the
    // pages give.

    const IN: i64 = INCH;

    struct Shed {
        ctx: egui::Context,
        app: App,
    }

    impl Shed {
        fn click(&mut self, label: &str) {
            click_on(&self.ctx, &mut self.app, label);
        }

        /// Clicks the plan at (x, y), nanometers.
        fn plan(&mut self, x: i64, y: i64) {
            let _ = texts(&self.ctx, &mut self.app);
            let at = self
                .app
                .plan
                .screen_of((x, y))
                .unwrap_or_else(|| panic!("not drawn"));
            click_at(&self.ctx, &mut self.app, at);
        }

        /// The review under way blocks nothing and breaks nothing.
        fn confirm(&mut self, step: &str) {
            let review = &self
                .app
                .pending
                .as_ref()
                .unwrap_or_else(|| panic!("{step}: no review: {}", self.app.message))
                .1;
            assert!(review.blocked.is_empty(), "{step}: {:?}", review.blocked);
            let marks: Vec<_> = review.marks.iter().map(|m| &m.line).collect();
            assert!(marks.is_empty(), "{step}: {marks:?}");
            confirm_offscreen(&mut self.app);
        }

        fn enter(&mut self) {
            let at = egui::Pos2::new(1200.0, 600.0);
            shapes_after(&self.ctx, &mut self.app, at, vec![key(egui::Key::Enter)]);
        }

        /// Picks two references and types `value`.
        fn dimension(&mut self, a: (i64, i64), b: (i64, i64), value: &str) {
            self.plan(a.0, a.1);
            self.plan(b.0, b.1);
            let Some((_, text)) = &mut self.app.dimension else {
                panic!("{value}: no pair: {}", self.app.status());
            };
            *text = value.to_string();
            self.click("Propose");
            self.confirm(value);
        }

        /// One click on a wall, then the boxes: offset, width, height, sill.
        fn opening(&mut self, kind: OpeningKind, at: (i64, i64), reference: i64, boxes: [&str; 4]) {
            self.click(opening::kind_name(kind));
            self.plan(at.0, at.1);
            let Some(d) = &mut self.app.opening else {
                panic!("no draft: {}", self.app.status());
            };
            let axis = d.reference.axis.unwrap_or_else(|| panic!("an axis"));
            let (name, r) = (d.reference.name.clone(), d.reference.reference);
            let doc = doc_of(&self.app);
            let from = reference_coordinate(&doc, &r, axis).unwrap_or_else(|e| panic!("{e:?}"));
            assert_eq!(from.nanometers(), reference, "measured from {name}");
            let Some(d) = &mut self.app.opening else {
                panic!("no draft");
            };
            assert_eq!(
                d.offset.starts_with('-'),
                boxes[0].starts_with('-'),
                "the box showed {}",
                d.offset
            );
            let [offset, width, height, sill] = boxes.map(str::to_string);
            (d.offset, d.width, d.height, d.sill) = (offset, width, height, sill);
            let _ = texts(&self.ctx, &mut self.app);
            self.click("Propose");
            self.confirm(opening::kind_name(kind));
        }

        fn room(&mut self, at: (i64, i64), name: &str) {
            self.plan(at.0, at.1);
            let Some(draft) = &mut self.app.room.draft else {
                panic!("no draft: {}", self.app.message);
            };
            assert!(draft.slab && draft.ceiling, "ticked as they open");
            draft.name = name.to_string();
            self.click("Propose");
            self.confirm(name);
        }

        /// The label of the wall whose centerline passes through `at`.
        fn wall_at(&mut self, at: (i64, i64)) -> String {
            let _ = texts(&self.ctx, &mut self.app);
            let wall = scene_of(&self.app)
                .wall_at(at, IN)
                .unwrap_or_else(|| panic!("no wall at {at:?}"));
            wall_label(&self.app.scene, wall.id)
        }

        fn orange(&mut self) -> usize {
            let _ = texts(&self.ctx, &mut self.app);
            self.app.plan.free.len()
        }
    }

    /// Following the pages gives the card's shed: its sizes, two rooms, three
    /// openings and a workbench 6" off two walls, before and after the
    /// change, with no violation on the way.
    #[test]
    fn following_the_pages_builds_the_shed() {
        let dir = temp("shed");
        let mut app = App::new();
        app.opened(Session::create(&dir, "Shed", "Shed", Box::new(|| {})));
        let mut s = Shed {
            ctx: context(),
            app,
        };
        let _ = texts(&s.ctx, &mut s.app);

        // Step 1: the storey and datum, then the outside walls and their sizes.
        s.click("Draw walls");
        s.confirm("storey and datum");
        s.app.wall_thickness = "0'-6\"".to_string();
        for (x, y) in [(0, 0), (16, 0), (16, 12), (0, 12), (0, 0)] {
            s.plan(x * FT, y * FT);
        }
        s.confirm("outside walls");
        assert_eq!(s.orange(), 4);
        s.click("Dimension");
        // The outside faces are 3" beyond the drawn lines until dimensioned.
        s.dimension((0, 0), (-3 * IN, 6 * FT), "0'-0\"");
        s.dimension((0, 0), (8 * FT, -3 * IN), "0'-0\"");
        s.dimension((0, 6 * FT), (16 * FT + 3 * IN, 6 * FT), "16'-0\"");
        s.dimension((8 * FT, 0), (8 * FT, 12 * FT + 3 * IN), "12'-0\"");
        assert_eq!(s.orange(), 0);
        assert_eq!(wall_box(&doc_of(&s.app)), [0, 0, 16 * FT, 12 * FT]);

        // Step 2: the inside wall, then where it is.
        s.click("Draw walls");
        s.plan(6 * FT, 3 * IN);
        s.plan(6 * FT, 12 * FT - 3 * IN);
        s.enter();
        s.confirm("inside wall");
        assert_eq!(doc_of(&s.app).walls.len(), 7);
        s.click("Dimension");
        let drawn_at = s.wall_at((6 * FT, 6 * FT));
        // The split kept each piece's length: the review offers to make those
        // dimensions references.
        s.plan(6 * IN, 6 * FT);
        s.plan(6 * FT, 6 * FT);
        let Some((_, text)) = &mut s.app.dimension else {
            panic!("no pair: {}", s.app.status());
        };
        *text = "6'-0\"".to_string();
        s.click("Propose");
        let mut pressed = 0;
        for _ in 0..4 {
            let r = review_of(&s.app);
            let offered: Vec<_> = r
                .settle
                .iter()
                .map(|x| (x.name.clone(), x.constraint))
                .collect();
            let Some((_, c)) = offered.iter().find(|(n, _)| n.contains("from node")) else {
                break;
            };
            let c = *c;
            s.app.choose(&Choice::MakeReference { constraint: c });
            pressed += 1;
        }
        assert_eq!(pressed, 2, "the page says two buttons");
        s.confirm("6'-0\"");
        let _ = texts(&s.ctx, &mut s.app);
        let inside = 6 * FT + 6 * IN;
        assert_eq!(s.wall_at((inside, 6 * FT)), drawn_at, "moved there");
        assert_eq!(s.orange(), 0);

        // Steps 3 to 5: the doors and the window.
        let south = 3 * IN;
        s.click("Opening tool");
        // Each is measured from the inside face the card names.
        s.opening(
            OpeningKind::Door,
            (2 * FT, south),
            6 * IN,
            ["1'-0\"", "3'-0\"", "6'-8\"", ""],
        );
        s.opening(
            OpeningKind::Door,
            (inside, 3 * FT),
            6 * IN,
            ["2'-0\"", "2'-8\"", "6'-8\"", ""],
        );
        s.opening(
            OpeningKind::Window,
            (12 * FT, south),
            16 * FT - 6 * IN,
            ["-2'-0\"", "3'-0\"", "3'-0\"", "3'-0\""],
        );
        assert_eq!(doc_of(&s.app).openings.len(), 3);

        // Step 6: the rooms.
        s.click("Room tool");
        s.room((3 * FT, 6 * FT), "Office");
        s.room((11 * FT, 6 * FT), "Shop");
        let doc = doc_of(&s.app);
        assert_eq!(doc.spaces.len(), 2);
        assert_eq!(doc.ceilings.len(), 2);
        assert!(!doc.slabs.is_empty());

        // Step 7: the workbench.
        s.click("Equipment tool");
        s.click("New type");
        let Some(t) = &mut s.app.equipment.new_type else {
            panic!("New type");
        };
        t.name = "Workbench".to_string();
        (t.width, t.depth, t.height) = (
            "6'-0\"".to_string(),
            "2'-0\"".to_string(),
            "3'-0\"".to_string(),
        );
        s.click("Create type");
        s.confirm("type");
        s.click("Workbench");
        s.plan(11 * FT, 9 * FT);
        s.click("Propose");
        s.confirm("workbench");
        s.click("Dimension");
        let bench = items(&doc_of(&s.app))[0].1;
        let [x0, y0, x1, y1] = bench;
        s.dimension(
            ((x0 + x1) / 2 + FT, y1),
            ((x0 + x1) / 2 + FT, 12 * FT - 6 * IN),
            "0'-6\"",
        );
        let bench = items(&doc_of(&s.app))[0].1;
        let [_, y0_now, x1, y1] = bench;
        assert_eq!(y1, 11 * FT, "6\" off the north wall, from {y0}");
        s.dimension(
            (x1, (y0_now + y1) / 2),
            (16 * FT - 6 * IN, (y0_now + y1) / 2),
            "0'-6\"",
        );
        assert_eq!(
            items(&doc_of(&s.app))[0].1,
            [9 * FT, 9 * FT, 15 * FT, 11 * FT]
        );
        assert_eq!(wall_box(&doc_of(&s.app)), [0, 0, 16 * FT, 12 * FT]);

        // Step 8: the 3D view and back, by its key.
        s.click("3D view");
        assert!(s.app.view3d);
        s.click("3D view");
        assert!(!s.app.view3d);

        // Step 9: the change, by retyping the dimension.
        shapes_after(
            &s.ctx,
            &mut s.app,
            egui::Pos2::new(1200.0, 600.0),
            escape_press(),
        );
        assert!(s.app.status().starts_with("Select"), "{}", s.app.status());
        // Let the earlier clicks age, so these two are one double-click.
        for _ in 0..30 {
            let _ = texts(&s.ctx, &mut s.app);
        }
        s.click("6'-0\"");
        s.click("6'-0\"");
        let Some((_, text)) = &mut s.app.editing else {
            panic!("{}", s.app.message);
        };
        *text = "6'-6\"".to_string();
        s.click("Propose");
        s.confirm("retype");
        let moved = inside + 6 * IN;
        assert_eq!(s.wall_at((moved, 6 * FT)), drawn_at);
        assert_eq!(wall_box(&doc_of(&s.app)), [0, 0, 16 * FT, 12 * FT]);
        assert_eq!(s.orange(), 0);
        // What is left is only Proposed values, as the last page says.
        let Some((_, params, _)) = &s.app.checked else {
            panic!("the interview ran");
        };
        let rows = crate::interview::items(&doc_of(&s.app), params);
        assert!(!rows.is_empty());
        assert!(
            rows.iter().all(|r| r.sentence.contains("proposed")),
            "{rows:?}"
        );
        drop(s);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
