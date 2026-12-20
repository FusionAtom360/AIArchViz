//! The shed figure of the walkthrough (T-333n, docs/mockups/10 to 13): one
//! small plan of the finished shed, drawn the same on every page with the
//! part the page is about in the selection blue. It is drawn from the
//! constants below, never from the model (spec P2): the two lengths are
//! the literal strings the pages print.

use super::pages::Part;
use eframe::egui;
use egui::{Align2, Color32, FontId, Pos2, Rect, Shape, Stroke, vec2};

/// The two outside lengths, as the pages print them.
pub(super) const WIDTH_TEXT: &str = "16'-0\"";
pub(super) const DEPTH_TEXT: &str = "12'-0\"";

/// The selection blue of the plan.
pub(super) const HIGHLIGHT: Color32 = Color32::from_rgb(0, 140, 255);

const WALL: Color32 = Color32::from_rgb(90, 90, 90);
const LABEL: Color32 = Color32::from_rgb(128, 128, 128);
const ORIGIN: Color32 = Color32::from_rgb(190, 60, 190);
const PANEL: Color32 = Color32::from_rgb(27, 27, 27);

/// The drawing at full size: pixels per foot, its width and its height.
const PX_PER_FT: f32 = 10.0;
const FULL_WIDTH: f32 = 222.0;
const FULL_HEIGHT: f32 = 140.0;
/// Where the outside south-west corner is, from the figure's top left.
const ORIGIN_AT: Pos2 = Pos2::new(23.0, 120.0);
/// Walls are 0'-6" thick.
const THICK: f32 = 0.5;

/// A box in feet: west, south, east, north, from the outside south-west
/// corner.
type Feet = [f32; 4];

const INSIDE_X: f32 = 7.0;
const DOOR_A: Feet = [1.5, 0.0, 4.5, 0.7];
const DOOR_B: Feet = [6.75, 2.5, 7.25, 5.17];
const WINDOW: Feet = [10.5, 0.0, 13.5, 0.7];
const WORKBENCH: Feet = [9.0, 9.0, 15.0, 11.0];
const OFFICE: Feet = [0.5, 0.5, 6.75, 11.5];
const SHOP: Feet = [7.25, 0.5, 15.5, 11.5];

struct Frame {
    painter: egui::Painter,
    top_left: Pos2,
    scale: f32,
}

impl Frame {
    fn at(&self, x: f32, y: f32) -> Pos2 {
        self.top_left
            + vec2(
                ORIGIN_AT.x + x * PX_PER_FT * self.scale,
                ORIGIN_AT.y * self.scale - y * PX_PER_FT * self.scale,
            )
    }

    fn rect_path(&self, b: Feet) -> Vec<Pos2> {
        vec![
            self.at(b[0], b[1]),
            self.at(b[2], b[1]),
            self.at(b[2], b[3]),
            self.at(b[0], b[3]),
        ]
    }

    fn outline(&self, b: Feet, part: Part, mine: Part, width: f32, fill: bool) {
        let marked = part == mine;
        if fill {
            let r = Rect::from_points(&self.rect_path(b));
            self.painter.rect_filled(r, 0.0, PANEL);
        }
        let stroke = Stroke::new(
            if marked { width + 1.0 } else { width },
            if marked { HIGHLIGHT } else { WALL },
        );
        self.painter
            .add(Shape::closed_line(self.rect_path(b), stroke));
    }

    fn text(&self, at: Pos2, align: Align2, text: &str) {
        self.painter
            .text(at, align, text, FontId::proportional(11.0), LABEL);
    }
}

/// Draws the figure in the width the panel has, `part` in the blue.
pub(super) fn draw(ui: &mut egui::Ui, part: Part) {
    let scale = (ui.available_width() / FULL_WIDTH).clamp(0.6, 1.0);
    let (rect, _) = ui.allocate_exact_size(
        vec2(ui.available_width(), FULL_HEIGHT * scale),
        egui::Sense::hover(),
    );
    let f = Frame {
        painter: ui.painter_at(rect),
        top_left: rect.min,
        scale,
    };
    let wall = |marked| {
        Stroke::new(
            PX_PER_FT * THICK * scale,
            if marked { HIGHLIGHT } else { WALL },
        )
    };
    // North.
    let n = f.top_left + vec2(4.0, 10.0);
    f.text(n, Align2::LEFT_CENTER, "N");
    let (a, b) = (f.top_left + vec2(4.0, 17.0), f.top_left + vec2(4.0, 32.0));
    let arrow = Stroke::new(1.0, LABEL);
    f.painter.line_segment([a, b], arrow);
    f.painter.add(Shape::line(
        vec![a + vec2(-3.0, 4.0), a, a + vec2(3.0, 4.0)],
        arrow,
    ));
    // The outside walls, centerlines half a thickness in.
    let (lo, hi) = (THICK / 2.0, (16.0 - THICK / 2.0, 12.0 - THICK / 2.0));
    f.painter.add(Shape::closed_line(
        f.rect_path([lo, lo, hi.0, hi.1]),
        wall(part == Part::OutsideWalls),
    ));
    f.painter.line_segment(
        [f.at(INSIDE_X, THICK), f.at(INSIDE_X, 12.0 - THICK)],
        wall(part == Part::InsideWall),
    );
    f.outline(DOOR_A, part, Part::DoorA, 2.0, true);
    f.outline(WINDOW, part, Part::Window, 2.0, true);
    f.outline(DOOR_B, part, Part::DoorB, 2.0, true);
    f.outline(WORKBENCH, part, Part::Workbench, 2.0, false);
    if part == Part::Rooms {
        for room in [OFFICE, SHOP] {
            f.outline(room, part, Part::Rooms, 1.0, false);
        }
    }
    f.text(f.at(3.625, 4.5), Align2::CENTER_CENTER, "Office");
    f.text(f.at(11.375, 4.5), Align2::CENTER_CENTER, "Shop");
    f.painter.circle_filled(f.at(0.0, 0.0), 3.0 * scale, ORIGIN);
    f.text(f.at(8.0, -1.4), Align2::CENTER_CENTER, WIDTH_TEXT);
    f.text(f.at(16.6, 6.0), Align2::LEFT_CENTER, DEPTH_TEXT);
}
