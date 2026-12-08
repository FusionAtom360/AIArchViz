//! The Measure tool of the plan (T-288, spec 5.3, 6.2, 13.1; REVIEW-2 M-4).
//!
//! Two picks, each snapped as the Equipment tool snaps a center (each
//! coordinate to a reference within the snap tolerance, else to the visible
//! grid), show the distance along X, along Y and straight. The straight
//! distance is core's `straight_distance`, integer arithmetic. Nothing is
//! proposed or stored.

use crate::viewport::World;
use archviz_core::{Length, format_length, straight_distance};

/// The plan's Measure tool: the points picked.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Tool {
    first: Option<World>,
    done: Option<(World, World)>,
}

impl Tool {
    /// A pick: the first point, then the second (which measures), then a
    /// new first point.
    pub fn click(&mut self, at: World) {
        match (self.first, self.done) {
            (Some(a), _) => {
                self.done = Some((a, at));
                self.first = None;
            }
            (None, _) => {
                self.first = Some(at);
                self.done = None;
            }
        }
    }

    /// A first point is held or a measurement is shown.
    pub fn in_progress(&self) -> bool {
        self.first.is_some() || self.done.is_some()
    }

    /// The two points of the measurement shown, if any.
    pub fn measured(&self) -> Option<(World, World)> {
        self.done
    }

    /// The first point, while the second is awaited.
    pub fn first(&self) -> Option<World> {
        self.first
    }

    /// Drops the points; the tool stays on.
    pub fn cancel(&mut self) {
        *self = Tool::default();
    }

    /// What the tool asks of the user, or shows, first in the status line.
    pub fn instruction(&self) -> String {
        match (self.first, self.done) {
            (Some(a), _) => format!(
                "Measure from x {} y {}: click the second point, Esc starts over",
                format_length(Length::from_nanometers(a.0)),
                format_length(Length::from_nanometers(a.1)),
            ),
            (None, Some((a, b))) => match readout(a, b) {
                Ok(text) => format!("Measured {text}; click to measure again, Esc to clear"),
                Err(why) => format!("Measure: {why}; click to measure again, Esc to clear"),
            },
            (None, None) => "Measure: click the first point (wall faces and datums snap); \
                             Esc to cancel"
                .to_string(),
        }
    }
}

/// The distances in X and Y and straight between two points.
fn distances(a: World, b: World) -> Result<[Length; 3], String> {
    let far = || "the points are too far apart".to_string();
    let leg = |p: i64, q: i64| {
        i64::try_from((i128::from(p) - i128::from(q)).abs())
            .map(Length::from_nanometers)
            .map_err(|_| far())
    };
    let (dx, dy) = (leg(a.0, b.0)?, leg(a.1, b.1)?);
    let straight = straight_distance(dx, dy).map_err(|_| far())?;
    Ok([dx, dy, straight])
}

/// The distance in X, in Y and straight between two points, in
/// feet-inches (`~` when off the 1/16 in grid).
pub fn readout(a: World, b: World) -> Result<String, String> {
    let [dx, dy, straight] = distances(a, b)?;
    Ok(format!(
        "X {}  Y {}  straight {}",
        format_length(dx),
        format_length(dy),
        format_length(straight)
    ))
}

/// Only the straight distance, for the label on the plan.
pub fn straight_text(a: World, b: World) -> Result<String, String> {
    distances(a, b).map(|[_, _, s]| format_length(s))
}

impl crate::App {
    /// Turns the plan's Measure tool on or off (T-288), leaving the others.
    pub(crate) fn toggle_plan_measure(&mut self) {
        if self.plan.measure.take().is_some() {
            return;
        }
        self.plan.walls = None;
        self.plan.dimensions = None;
        self.dimension = None;
        self.leave_opening();
        self.leave_equipment();
        self.leave_room();
        self.leave_split();
        self.plan.measure = Some(Tool::default());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::session::Session;
    use crate::test_support::*;
    use crate::viewport::World;
    use archviz_core::Length;

    const FT: i64 = 304_800_000;
    const INCH: i64 = 25_400_000;

    fn nm(feet: i64, inches: i64) -> i64 {
        feet * FT + inches * INCH
    }

    #[test]
    fn two_clicks_measure_a_third_starts_again() {
        let mut tool = Tool::default();
        assert!(!tool.in_progress());
        tool.click((0, 0));
        assert!(tool.in_progress() && tool.measured().is_none());
        tool.click((3 * INCH, 4 * INCH));
        assert_eq!(tool.measured(), Some(((0, 0), (3 * INCH, 4 * INCH))));
        tool.click((INCH, INCH));
        assert!(tool.measured().is_none() && tool.in_progress());
        tool.cancel();
        assert!(!tool.in_progress());
    }

    #[test]
    fn the_readout_gives_x_y_and_straight_in_feet_and_inches() {
        // 3-4-5 inches: exact, no tilde.
        let text = readout((0, 0), (3 * INCH, 4 * INCH)).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(text, "X 0'-3\"  Y 0'-4\"  straight 0'-5\"");
        // Either order, any sign.
        let back = readout((3 * INCH, 4 * INCH), (0, 0)).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(back, text);
        // 1 in by 1 in: 1.414 in is off the 1/16 in grid.
        let text = readout((0, 0), (INCH, INCH)).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(text, "X 0'-1\"  Y 0'-1\"  straight ~0'-1 7/16\"");
    }

    #[test]
    fn points_too_far_apart_say_so() {
        assert!(readout((i64::MIN + 1, 0), (i64::MAX, i64::MAX)).is_err());
    }

    /// Opens the T-203 room with Measure on; the outer corners of its walls.
    fn room_measuring(tag: &str) -> (eframe::egui::Context, crate::App, [i64; 4]) {
        let ctx = context();
        let mut app = crate::App::new();
        let (dir, doc) = crate::session::dimension_tests::t203_room(tag);
        app.opened(Session::open(&dir, Box::new(|| {})));
        let _ = texts(&ctx, &mut app);
        click_on(&ctx, &mut app, "Measure");
        assert!(app.plan.measure.is_some(), "{}", app.message);
        (ctx, app, wall_box(&doc))
    }

    fn click_world(ctx: &eframe::egui::Context, app: &mut crate::App, p: World) {
        let at = app
            .plan
            .screen_of(p)
            .unwrap_or_else(|| panic!("the plan is not drawn"));
        click_at(ctx, app, at);
    }

    /// T-288 done when: a known wall length and a known diagonal of the
    /// T-203 room read exactly, through the app; the project is unchanged.
    #[test]
    fn a_wall_length_and_a_diagonal_of_the_t203_room_read_exactly() {
        let (ctx, mut app, [x0, y0, x1, y1]) = room_measuring("measure-t203");
        // The outer faces are 14'-6 1/2" by 11'-3" apart (T-203).
        assert_eq!((x1 - x0, y1 - y0), (nm(14, 6) + INCH / 2, nm(11, 3)));
        let before = canonical(&app);
        let version_before = version(&app);

        // The length of the east wall's outer face.
        click_world(&ctx, &mut app, (x1, y0));
        assert!(
            app.status().contains("click the second point"),
            "{}",
            app.status()
        );
        click_world(&ctx, &mut app, (x1, y1));
        let status = app.status();
        assert!(
            status.contains("X 0'-0\"  Y 11'-3\"  straight 11'-3\""),
            "{status}"
        );

        // The diagonal, corner to corner: sqrt(174.5^2 + 135^2) = 220.6247 in.
        click_world(&ctx, &mut app, (x0, y0));
        click_world(&ctx, &mut app, (x1, y1));
        let status = app.status();
        assert!(
            status.contains("X 14'-6 1/2\"  Y 11'-3\"  straight ~18'-4 5/8\""),
            "{status}"
        );
        let exact = archviz_core::straight_distance(
            Length::from_nanometers(x1 - x0),
            Length::from_nanometers(y1 - y0),
        )
        .unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(archviz_core::format_length(exact), "~18'-4 5/8\"");

        // Nothing was proposed or stored.
        assert_eq!(canonical(&app), before);
        assert_eq!(version(&app), version_before);
        assert!(app.pending.is_none());
    }

    #[test]
    fn a_click_off_every_reference_snaps_to_the_grid() {
        let (ctx, mut app, [x0, y0, _, _]) = room_measuring("measure-grid");
        // Well inside the room, away from any wall: 3 ft 5 in is on the
        // visible grid at any zoom this window gives.
        click_world(&ctx, &mut app, (x0 + nm(3, 5), y0 + nm(3, 5)));
        click_world(&ctx, &mut app, (x0 + nm(7, 5), y0 + nm(6, 5)));
        let status = app.status();
        let Some((a, b)) = app.plan.measure.as_ref().and_then(Tool::measured) else {
            panic!("measured: {status}");
        };
        for p in [a, b] {
            assert_eq!(p.0 % archviz_core::GRID_NM, 0, "{p:?}");
            assert_eq!(p.1 % archviz_core::GRID_NM, 0, "{p:?}");
        }
        assert!(status.contains("straight"), "{status}");
    }
}
