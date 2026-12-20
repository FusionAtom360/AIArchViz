use super::*;

fn fresh() -> Controls {
    Controls::entering(false)
}

#[test]
fn c2_11_the_3d_rail_starts_at_orbit() {
    let c = Controls::entering(true);
    assert_eq!(
        (c.camera, c.measure, c.section),
        (Camera::Orbit, Measure::Off, false)
    );
    assert!(c.selected, "the selection is kept");
}

#[test]
fn c3_01_w_in_orbit_starts_walk_at_eye_height() {
    let (c, a) = step(fresh(), Event::KeyW);
    assert_eq!((c.camera, a), (Camera::Walk, Action::CameraToEyeHeight));
}

#[test]
fn c3_02_o_or_esc_leaves_walk_and_keeps_the_pose() {
    let walk = Controls {
        camera: Camera::Walk,
        ..fresh()
    };
    for ev in [Event::KeyO, Event::Esc] {
        let (c, a) = step(walk, ev);
        assert_eq!((c.camera, a), (Camera::Orbit, Action::LeaveWalk), "{ev:?}");
    }
}

#[test]
fn c3_03_w_again_in_walk_does_nothing() {
    let walk = Controls {
        camera: Camera::Walk,
        ..fresh()
    };
    assert_eq!(step(walk, Event::KeyW), (walk, Action::None));
}

#[test]
fn c3_04_m_arms_the_measure_and_says_what_to_click() {
    let (c, a) = step(fresh(), Event::KeyM);
    assert_eq!((c.measure, a), (Measure::Armed, Action::PromptMeasure));
}

#[test]
fn c3_05_the_second_click_on_the_model_shows_the_length() {
    let first = Controls {
        measure: Measure::First,
        ..fresh()
    };
    let (c, a) = step(first, Event::Click { hit_on_model: true });
    assert_eq!((c.measure, a), (Measure::Off, Action::ShowLength));
    assert_eq!(
        step(
            first,
            Event::Click {
                hit_on_model: false
            }
        ),
        (first, Action::None)
    );
}

#[test]
fn c3_06_editing_the_section_redraws_when_the_value_parses() {
    let on = Controls {
        section: true,
        ..fresh()
    };
    assert_eq!(
        step(on, Event::EditSection { parses: true }),
        (on, Action::Redraw)
    );
    assert_eq!(
        step(on, Event::EditSection { parses: false }),
        (on, Action::None)
    );
}

#[test]
fn c3_07_clicking_an_entity_selects_it_in_orbit_and_walk() {
    for camera in [Camera::Orbit, Camera::Walk] {
        let (c, a) = step(Controls { camera, ..fresh() }, Event::ClickEntity);
        assert_eq!((c.camera, c.selected, a), (camera, true, Action::Select));
    }
}

#[test]
fn c3_08_esc_goes_measure_in_progress_measure_section_walk_selection() {
    let mut c = Controls {
        camera: Camera::Walk,
        measure: Measure::First,
        section: true,
        selected: true,
    };
    let mut seen = Vec::new();
    for _ in 0..6 {
        let (next, a) = step(c, Event::Esc);
        seen.push(a);
        c = next;
    }
    assert_eq!(
        seen,
        [
            Action::DropMeasurePoint,
            Action::LeaveMeasure,
            Action::CloseSection,
            Action::LeaveWalk,
            Action::ClearSelection,
            Action::None,
        ]
    );
    assert_eq!(c, fresh());
}

#[test]
fn x_toggles_the_section() {
    let (c, a) = step(fresh(), Event::KeyX);
    assert_eq!((c.section, a), (true, Action::Redraw));
    let (c, _) = step(c, Event::KeyX);
    assert!(!c.section);
}

#[test]
fn an_armed_measure_takes_a_first_point() {
    let armed = Controls {
        measure: Measure::Armed,
        ..fresh()
    };
    let (c, a) = step(armed, Event::Click { hit_on_model: true });
    assert_eq!((c.measure, a), (Measure::First, Action::None));
    assert_eq!(
        step(
            armed,
            Event::Click {
                hit_on_model: false
            }
        ),
        (armed, Action::None)
    );
}
