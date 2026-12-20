//! The start screen's layout (T-333g, DEC-58 finding 1; docs/mockups/05).

use super::tests::has;
use crate::App;
use crate::bar_ui::tests::rect_of;
use crate::bar_ui::tests::texts_in;
use crate::start_ui::COLUMN_WIDTH;
use crate::start_ui::MIN_MARGIN;
use crate::start_ui::column_rect;
use crate::test_support::*;
use eframe::egui::Pos2;
use eframe::egui::Rect;
use eframe::egui::vec2;

const UNDER_CREATE: &str =
    "The first storey and the origin datums are proposed for you to confirm.";

/// The column is centered, at most `COLUMN_WIDTH` wide, and never closer to
/// a window edge than `MIN_MARGIN`.
#[test]
fn the_column_is_centered_in_windows_of_800_and_2000_px() {
    for width in [800.0_f32, 2000.0] {
        let avail = Rect::from_min_size(Pos2::new(0.0, 31.0), vec2(width, 700.0));
        let col = column_rect(avail);
        let left = col.min.x - avail.min.x;
        let right = avail.max.x - col.max.x;
        assert!((left - right).abs() < 0.5, "{width}: {left} vs {right}");
        assert!(left >= MIN_MARGIN, "{width}: margin {left}");
        assert!(col.width() <= COLUMN_WIDTH, "{width}: {}", col.width());
    }
    let wide = column_rect(Rect::from_min_size(Pos2::ZERO, vec2(2000.0, 700.0)));
    assert_eq!(wide.width(), COLUMN_WIDTH);
    let narrow = column_rect(Rect::from_min_size(Pos2::ZERO, vec2(800.0, 700.0)));
    assert_eq!(narrow.width(), 800.0 - 2.0 * MIN_MARGIN);
    // A window narrower than the margins gives an empty column, not a panic.
    let tiny = column_rect(Rect::from_min_size(Pos2::ZERO, vec2(20.0, 700.0)));
    assert!(tiny.width() >= 0.0);
}

/// What is drawn between the top bar and the status line stays inside the
/// centered column, in windows of 800 and 2000 px.
#[test]
fn the_start_screen_content_is_centered_and_never_touches_the_edge() {
    for width in [800.0_f32, 2000.0] {
        let ctx = context();
        let mut app = App::new();
        let size = vec2(width, 900.0);
        let drawn = texts_in(&ctx, &mut app, size);
        let body: Vec<&(String, Rect)> = drawn
            .iter()
            .filter(|(_, r)| r.min.y > 40.0 && r.max.y < 860.0)
            .collect();
        assert!(!body.is_empty(), "{width}: nothing drawn");
        // The column starts where the first heading does; the central panel
        // has its own inner margin, so the margin is read from the drawing.
        let heading = rect_of(&drawn, "Open a project");
        let margin = heading.min.x;
        assert!(margin >= MIN_MARGIN, "{width}: margin {margin}");
        assert!(width - 2.0 * margin <= COLUMN_WIDTH + 0.5, "{width}");
        if width > COLUMN_WIDTH + 2.0 * MIN_MARGIN + 20.0 {
            assert!(
                (margin - (width - COLUMN_WIDTH) / 2.0).abs() < 0.5,
                "{width}: margin {margin}"
            );
        }
        for (text, r) in &body {
            assert!(
                r.max.x <= width - margin + 0.5,
                "{width}: {text} {r:?} is past the right edge of the column"
            );
        }
        let new = rect_of(&drawn, "New project");
        assert!(
            new.min.x > width / 2.0,
            "{width}: {new:?} is not the right panel"
        );
        assert!(
            (new.min.y - heading.min.y).abs() < 1.0,
            "{width}: the panels are not side by side"
        );
    }
}

/// The line under Create project is drawn below the button.
#[test]
fn the_line_under_create_project_is_drawn() {
    let ctx = context();
    let mut app = App::new();
    let drawn = texts_in(&ctx, &mut app, vec2(1280.0, 800.0));
    assert!(has(&drawn, UNDER_CREATE), "{drawn:?}");
    let button = rect_of(&drawn, "Create project");
    let line = rect_of(&drawn, UNDER_CREATE);
    assert!(line.min.y > button.max.y, "{line:?} {button:?}");
}

/// A recent row is the folder's name at the left and its path at the right
/// of the Open panel; a folder that is gone is not clickable and says why.
#[test]
fn a_recent_row_is_name_left_and_path_right_and_a_missing_one_says_why() {
    let ctx = context();
    let mut app = App::new();
    let base =
        std::env::temp_dir().join(format!("archviz-app-start-recent-{}", std::process::id()));
    let here = base.join("Shop");
    let gone = base.join("Garage");
    std::fs::create_dir_all(&here).unwrap();
    app.recent.opened(&gone);
    app.recent.opened(&here);
    let size = vec2(1280.0, 800.0);
    let drawn = texts_in(&ctx, &mut app, size);
    let name = rect_of(&drawn, "Shop");
    // A long path is cut at its front, so it is found by its end.
    let tail = format!(
        "start-recent-{}{}Shop",
        std::process::id(),
        std::path::MAIN_SEPARATOR
    );
    let path = drawn
        .iter()
        .find(|(t, _)| t.ends_with(&tail))
        .map(|(_, r)| *r)
        .unwrap_or_else(|| panic!("no path ending {tail}: {drawn:?}"));
    assert!(name.max.x < path.min.x, "{name:?} {path:?}");
    assert!(
        (name.center().y - path.center().y).abs() < 6.0,
        "{name:?} {path:?}"
    );
    let col = column_rect(Rect::from_min_size(Pos2::ZERO, size));
    let new = rect_of(&drawn, "New project");
    assert!(path.max.x < new.min.x, "{path:?} is not in the left panel");
    assert!((name.min.x - col.min.x).abs() < 1.0, "{name:?}");
    // The missing one is listed, with its reason.
    rect_of(&drawn, "Garage");
    assert!(has(&drawn, "folder not found"), "{drawn:?}");
    let _ = std::fs::remove_dir_all(&base);
}
