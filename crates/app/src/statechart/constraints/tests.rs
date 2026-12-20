use super::*;

#[test]
fn c5_01_a_changed_document_refreshes_without_reordering() {
    assert_eq!(
        step(State::Summary, Event::DocumentChanged),
        (State::Summary, Action::Refresh)
    );
    assert_eq!(
        SECTIONS,
        [
            Section::Conflicts,
            Section::Violations,
            Section::RequiredParameters,
            Section::Underconstrained,
            Section::Clearances,
            Section::DiagonalsOutOfSquare,
            Section::DimensionsByWall,
        ]
    );
}

#[test]
fn c5_02_driving_a_conflict_proposes_what_the_user_chooses() {
    let (s, a) = step(State::Summary, Event::Drive);
    assert_eq!((s, a), (State::ConflictChoice, Action::ShowChoices));
    let (s1, a1) = step(s, Event::Choose(Choice::SetValue));
    assert_eq!(
        (s1, a1),
        (State::Summary, Action::ProposeSetConstraintValue)
    );
    let (s2, a2) = step(s, Event::Choose(Choice::Remove));
    assert_eq!((s2, a2), (State::Summary, Action::ProposeRemoveConstraint));
    // The app never picks: a choice with no Drive first does nothing.
    assert_eq!(
        step(State::Summary, Event::Choose(Choice::Remove)),
        (State::Summary, Action::None)
    );
}

#[test]
fn c5_03_acknowledging_a_violation_proposes_it() {
    assert_eq!(
        step(State::Summary, Event::Acknowledge),
        (State::Summary, Action::ProposeAcknowledge)
    );
}

#[test]
fn c5_04_select_on_a_row_focuses_it() {
    let (s, a) = step(State::Summary, Event::SelectOnRow { names_entity: true });
    assert_eq!((s, a), (State::Focused, Action::SelectEntity));
    let (s, a) = step(
        State::Summary,
        Event::SelectOnRow {
            names_entity: false,
        },
    );
    assert_eq!((s, a), (State::Summary, Action::None));
}

#[test]
fn c5_05_a_filter_change_refilters_the_list() {
    assert_eq!(
        step(State::Summary, Event::FilterChanged),
        (State::Summary, Action::Refilter)
    );
}

#[test]
fn c5_06_a_typed_required_parameter_proposes_user_stated() {
    let (s, a) = step(State::Summary, Event::TypeValue { parses: true });
    assert_eq!((s, a), (State::Summary, Action::ProposeUserStated));
    let (s, a) = step(State::Summary, Event::TypeValue { parses: false });
    assert_eq!((s, a), (State::Summary, Action::None));
}

#[test]
fn clicking_the_constraints_tab_leaves_focus() {
    assert_eq!(
        step(State::Focused, Event::ClickConstraintsTab),
        (State::Summary, Action::None)
    );
}
