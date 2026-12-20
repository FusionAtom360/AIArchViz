//! Chart 5 of docs/mockups/statecharts.md: the Constraints tab. Rows C5.01
//! to C5.06.
//!
//! Row C5.02 says Drive D-xxx ends in Summary with a proposal, "the user
//! decides, the app never picks"; the diagram draws a ConflictChoice state
//! between. Both hold here: Drive opens the choice, and the user's choice
//! ends in Summary with the proposal. Nothing proposes without the choice.

/// A section of the tab, in the fixed order of `SECTIONS`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Section {
    Conflicts,
    Violations,
    RequiredParameters,
    Underconstrained,
    Clearances,
    DiagonalsOutOfSquare,
    DimensionsByWall,
}

/// Most urgent first. A refresh keeps this order; an empty section collapses
/// to a count.
pub(crate) const SECTIONS: [Section; 7] = [
    Section::Conflicts,
    Section::Violations,
    Section::RequiredParameters,
    Section::Underconstrained,
    Section::Clearances,
    Section::DiagonalsOutOfSquare,
    Section::DimensionsByWall,
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum State {
    Summary,
    ConflictChoice,
    /// Select on a row moved the tab to Inspect (chart 1); the tab's own
    /// state waits for the user to return.
    Focused,
}

/// How the user resolves a conflict (spec 7.5).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Choice {
    SetValue,
    Remove,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Event {
    DocumentChanged,
    /// Drive D-xxx on a conflict.
    Drive,
    Choose(Choice),
    Acknowledge,
    SelectOnRow {
        names_entity: bool,
    },
    FilterChanged,
    /// A value typed into a required parameter.
    TypeValue {
        parses: bool,
    },
    ClickConstraintsTab,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Action {
    None,
    Refresh,
    ShowChoices,
    ProposeSetConstraintValue,
    ProposeRemoveConstraint,
    ProposeAcknowledge,
    SelectEntity,
    Refilter,
    /// Propose the value; its source becomes UserStated (spec 7.2).
    ProposeUserStated,
}

/// One transition of chart 5.
pub(crate) fn step(s: State, event: Event) -> (State, Action) {
    match (s, event) {
        (State::Summary, Event::DocumentChanged) => (s, Action::Refresh),
        (State::Summary, Event::Drive) => (State::ConflictChoice, Action::ShowChoices),
        (State::ConflictChoice, Event::Choose(Choice::SetValue)) => {
            (State::Summary, Action::ProposeSetConstraintValue)
        }
        (State::ConflictChoice, Event::Choose(Choice::Remove)) => {
            (State::Summary, Action::ProposeRemoveConstraint)
        }
        (State::Summary, Event::Acknowledge) => (s, Action::ProposeAcknowledge),
        (State::Summary, Event::SelectOnRow { names_entity: true }) => {
            (State::Focused, Action::SelectEntity)
        }
        (State::Summary, Event::FilterChanged) => (s, Action::Refilter),
        (State::Summary, Event::TypeValue { parses: true }) => (s, Action::ProposeUserStated),
        (State::Focused, Event::ClickConstraintsTab) => (State::Summary, Action::None),
        _ => (s, Action::None),
    }
}

#[cfg(test)]
mod tests;
