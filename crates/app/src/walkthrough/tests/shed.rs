//! The shed, made as the pages say (T-208), kept through T-333n.

use super::*;
use crate::info_ui::wall_label;
use crate::opening;
use crate::session::Session;
use archviz_core::{OpeningKind, reference_coordinate};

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

/// The page of step `step` (1 to 10) says every word in `said`: what this
/// test types and presses is what the page tells the user to.
fn says(step: usize, said: &[&str]) {
    let page = &PAGES[step + 1];
    let text = [page.title, page.goal]
        .into_iter()
        .chain(page.actions.iter().copied())
        .chain(page.notes.iter().copied())
        .collect::<Vec<_>>()
        .join("\n");
    for s in said {
        assert!(text.contains(s), "step {step} ({}) lacks {s:?}", page.title);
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
    says(
        1,
        &[
            "Walls",
            "0'-6\"",
            "Origin",
            "Dimension",
            "16'-0\"",
            "12'-0\"",
        ],
    );
    s.click("Walls");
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
    says(2, &["Walls", "Enter", "Dimension", "6'-0\""]);
    s.click("Walls");
    s.plan(6 * FT, 3 * IN);
    s.plan(6 * FT, 12 * FT - 3 * IN);
    s.enter();
    let before = doc_of(&s.app).constraints.len();
    s.confirm("inside wall");
    assert_eq!(doc_of(&s.app).walls.len(), 7);
    assert_eq!(doc_of(&s.app).constraints.len(), before, "T-253");
    s.click("Dimension");
    let drawn_at = s.wall_at((6 * FT, 6 * FT));
    s.plan(6 * IN, 6 * FT);
    s.plan(6 * FT, 6 * FT);
    let Some((_, text)) = &mut s.app.dimension else {
        panic!("no pair: {}", s.app.status());
    };
    *text = "6'-0\"".to_string();
    s.click("Propose");
    s.confirm("6'-0\"");
    let _ = texts(&s.ctx, &mut s.app);
    let inside = 6 * FT + 6 * IN;
    assert_eq!(s.wall_at((inside, 6 * FT)), drawn_at, "moved there");
    assert_eq!(s.orange(), 0);

    // Steps 3 to 5: the doors and the window.
    says(3, &["Opening", "Door", "1'-0\"", "3'-0\"", "6'-8\""]);
    says(4, &["Door", "2'-0\"", "2'-8\"", "6'-8\""]);
    says(5, &["Window", "-2'-0\"", "3'-0\"", "Sill"]);
    let south = 3 * IN;
    s.click("Opening");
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
    says(6, &["Room", "Office", "Shop"]);
    s.click("Room");
    s.room((3 * FT, 6 * FT), "Office");
    s.room((11 * FT, 6 * FT), "Shop");
    let doc = doc_of(&s.app);
    assert_eq!(doc.spaces.len(), 2);
    assert_eq!(doc.ceilings.len(), 2);
    assert!(!doc.slabs.is_empty());

    // Step 7: the workbench.
    says(7, &["New type", "Workbench", "Create type", "0'-6\""]);
    s.click("Equipment");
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
    says(7, &["Type field", "pick Workbench"]);
    choose_type(&s.ctx, &mut s.app, "Workbench");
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

    // Step 8: the 3D view and back, by the switch in the top bar.
    says(8, &["3D", "Plan"]);
    s.click("3D");
    assert!(s.app.view3d);
    s.click("Plan");
    assert!(!s.app.view3d);

    // Step 9: the change, by retyping the dimension.
    says(9, &["Select", "6'-0\"", "6'-6\"", "Propose"]);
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
    // The panel's Value field shows the same text: the plan's is the leftmost.
    click_leftmost(&s.ctx, &mut s.app, "6'-0\"");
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
