//! Chart 3 of docs/mockups/statecharts.md: the 3D camera, measure and
//! section. Rows C3.01 to C3.08. The three regions run at the same time.
//!
//! The chart's diagram draws Esc in a measure going straight to MeasureOff;
//! its table row C3.08 orders it: the point in progress first, then the
//! measure. The table is the rule, so the first Esc drops the point and
//! leaves the measure armed.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Camera {
    Orbit,
    Walk,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Measure {
    Off,
    /// M pressed; no point yet.
    Armed,
    /// The first point is placed.
    First,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Controls {
    pub camera: Camera,
    pub measure: Measure,
    pub section: bool,
    /// Something is selected in the view (Esc clears it last).
    pub selected: bool,
}

impl Controls {
    /// The 3D rail on entering the view: Orbit, nothing else on (C2.11).
    /// The selection of the plan is kept (C1.06).
    pub(crate) fn entering(selected: bool) -> Self {
        Controls {
            camera: Camera::Orbit,
            measure: Measure::Off,
            section: false,
            selected,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Event {
    KeyW,
    KeyO,
    KeyM,
    KeyX,
    /// A click while a measure is armed; `hit_on_model` says it hit the model.
    Click {
        hit_on_model: bool,
    },
    /// An edit of the section's axis, At or Keep in Inspect.
    EditSection {
        parses: bool,
    },
    ClickEntity,
    Esc,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Action {
    None,
    CameraToEyeHeight,
    /// Back to Orbit with the pose kept.
    LeaveWalk,
    /// Status line: "Click two points on the model".
    PromptMeasure,
    ShowLength,
    Redraw,
    Select,
    DropMeasurePoint,
    LeaveMeasure,
    CloseSection,
    ClearSelection,
}

/// One transition of chart 3.
pub(crate) fn step(c: Controls, event: Event) -> (Controls, Action) {
    match event {
        Event::KeyW if c.camera == Camera::Orbit => (
            Controls {
                camera: Camera::Walk,
                ..c
            },
            Action::CameraToEyeHeight,
        ),
        Event::KeyO if c.camera == Camera::Walk => (
            Controls {
                camera: Camera::Orbit,
                ..c
            },
            Action::LeaveWalk,
        ),
        Event::KeyM if c.measure == Measure::Off => (
            Controls {
                measure: Measure::Armed,
                ..c
            },
            Action::PromptMeasure,
        ),
        Event::KeyX => (
            Controls {
                section: !c.section,
                ..c
            },
            Action::Redraw,
        ),
        Event::Click { hit_on_model: true } if c.measure == Measure::Armed => (
            Controls {
                measure: Measure::First,
                ..c
            },
            Action::None,
        ),
        Event::Click { hit_on_model: true } if c.measure == Measure::First => (
            Controls {
                measure: Measure::Off,
                ..c
            },
            Action::ShowLength,
        ),
        Event::EditSection { parses: true } if c.section => (c, Action::Redraw),
        Event::ClickEntity => (
            Controls {
                selected: true,
                ..c
            },
            Action::Select,
        ),
        Event::Esc => escape(c),
        _ => (c, Action::None),
    }
}

/// Esc order: measure in progress, then measure, then section, then walk,
/// then selection.
fn escape(c: Controls) -> (Controls, Action) {
    if c.measure == Measure::First {
        (
            Controls {
                measure: Measure::Armed,
                ..c
            },
            Action::DropMeasurePoint,
        )
    } else if c.measure == Measure::Armed {
        (
            Controls {
                measure: Measure::Off,
                ..c
            },
            Action::LeaveMeasure,
        )
    } else if c.section {
        (
            Controls {
                section: false,
                ..c
            },
            Action::CloseSection,
        )
    } else if c.camera == Camera::Walk {
        (
            Controls {
                camera: Camera::Orbit,
                ..c
            },
            Action::LeaveWalk,
        )
    } else if c.selected {
        (
            Controls {
                selected: false,
                ..c
            },
            Action::ClearSelection,
        )
    } else {
        (c, Action::None)
    }
}

#[cfg(test)]
mod tests;
