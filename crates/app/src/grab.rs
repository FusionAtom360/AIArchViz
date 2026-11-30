//! Unlimited 3D drag (T-232, 13.1): while the primary button drags to orbit
//! or look, the cursor is grabbed and hidden and the camera turns by the raw
//! mouse motion, so a drag never stops at the window edge. Release (or
//! losing focus) gives the cursor back where the drag started.
//!
//! `Grab::step` is pure: it takes what the frame saw and returns the
//! viewport commands to send and the turn to apply, so it is tested without
//! a window.

use eframe::egui::{CursorGrab, Pos2, Vec2, ViewportCommand};

/// What the grab asks of this frame.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Step {
    pub commands: Vec<ViewportCommand>,
    /// The (dx, dy) to hand to the camera, if it should turn.
    pub turn: Option<[f64; 2]>,
}

#[derive(Debug, Clone, Default)]
pub struct Grab {
    /// Where the pointer was when the grab began; Some while grabbed.
    origin: Option<Pos2>,
}

/// Windows cannot lock a cursor, only confine it; elsewhere it is locked.
/// Either way raw motion keeps arriving and the cursor is hidden.
fn mode() -> CursorGrab {
    if cfg!(windows) {
        CursorGrab::Confined
    } else {
        CursorGrab::Locked
    }
}

fn turn(d: Vec2) -> Option<[f64; 2]> {
    Some([f64::from(d.x), f64::from(d.y)])
}

impl Grab {
    /// One frame. `dragging`: the primary button is dragging the view.
    /// `pointer`: the pointer in points. `raw`: this frame's summed raw
    /// motion. `drag_delta`: egui's pointer delta, used on the press frame
    /// only, before raw motion governs.
    pub fn step(
        &mut self,
        dragging: bool,
        focused: bool,
        pointer: Option<Pos2>,
        raw: Vec2,
        drag_delta: Vec2,
    ) -> Step {
        match self.origin {
            None if dragging && focused => {
                self.origin = pointer;
                let commands = if pointer.is_some() {
                    vec![
                        ViewportCommand::CursorGrab(mode()),
                        ViewportCommand::CursorVisible(false),
                    ]
                } else {
                    Vec::new()
                };
                Step {
                    commands,
                    turn: turn(drag_delta),
                }
            }
            None => Step::default(),
            Some(_) if dragging && focused => Step {
                commands: Vec::new(),
                turn: turn(raw),
            },
            Some(origin) => {
                self.origin = None;
                Step {
                    commands: vec![
                        ViewportCommand::CursorGrab(CursorGrab::None),
                        ViewportCommand::CursorVisible(true),
                        ViewportCommand::CursorPosition(origin),
                    ],
                    turn: None,
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::camera::Camera;

    const AT: Pos2 = Pos2::new(300.0, 200.0);
    const NONE: Vec2 = Vec2::ZERO;

    fn grabbing(c: &[ViewportCommand]) -> bool {
        c.iter()
            .any(|c| matches!(c, ViewportCommand::CursorGrab(g) if *g != CursorGrab::None))
            && c.contains(&ViewportCommand::CursorVisible(false))
    }

    #[test]
    fn press_grabs_and_hides_and_release_restores_where_it_began() {
        let mut g = Grab::default();
        assert_eq!(g.step(false, true, Some(AT), NONE, NONE), Step::default());
        let s = g.step(true, true, Some(AT), NONE, Vec2::new(1.0, 2.0));
        assert!(grabbing(&s.commands), "{:?}", s.commands);
        assert_eq!(s.turn, Some([1.0, 2.0]));
        // Mid-drag nothing more is sent, and the pointer position is ignored.
        let far = Pos2::new(900.0, 5.0);
        let s = g.step(true, true, Some(far), Vec2::new(4.0, -3.0), NONE);
        assert!(s.commands.is_empty());
        assert_eq!(s.turn, Some([4.0, -3.0]));
        let s = g.step(false, true, Some(far), NONE, NONE);
        assert_eq!(
            s.commands,
            vec![
                ViewportCommand::CursorGrab(CursorGrab::None),
                ViewportCommand::CursorVisible(true),
                ViewportCommand::CursorPosition(AT),
            ]
        );
        assert_eq!(s.turn, None);
        assert_eq!(g.step(false, true, Some(AT), NONE, NONE), Step::default());
    }

    #[test]
    fn losing_focus_mid_drag_undoes_the_grab_once() {
        let mut g = Grab::default();
        g.step(true, true, Some(AT), NONE, NONE);
        let s = g.step(true, false, Some(AT), Vec2::new(9.0, 9.0), NONE);
        assert_eq!(s.commands.len(), 3);
        assert_eq!(s.commands[1], ViewportCommand::CursorVisible(true));
        assert_eq!(s.turn, None);
        // Still "dragging" without focus: no second release, no regrab.
        assert_eq!(g.step(true, false, Some(AT), NONE, NONE), Step::default());
    }

    #[test]
    fn a_press_without_focus_grabs_nothing() {
        let mut g = Grab::default();
        assert_eq!(g.step(true, false, Some(AT), NONE, NONE), Step::default());
    }

    /// A drag delivering more raw motion than a 640 px window is wide keeps
    /// turning the camera, past where the pointer would have stopped.
    #[test]
    fn raw_motion_past_the_window_width_keeps_turning_the_camera() {
        let width = 640.0_f32;
        let mut g = Grab::default();
        let mut cam = Camera::default();
        let s = g.step(true, true, Some(AT), NONE, NONE);
        assert!(grabbing(&s.commands));
        let mut seen = vec![cam.forward()];
        let mut total = 0.0_f32;
        while total <= 2.0 * width {
            let at = Pos2::new(width, AT.y);
            let s = g.step(true, true, Some(at), Vec2::new(40.0, 0.0), NONE);
            let [dx, dy] = s.turn.unwrap_or_else(|| panic!("no turn at {total}"));
            cam.drag(dx, dy);
            total += 40.0;
            seen.push(cam.forward());
        }
        assert!(total > width);
        for pair in seen.windows(2) {
            assert_ne!(pair[0], pair[1]);
        }
    }
}
