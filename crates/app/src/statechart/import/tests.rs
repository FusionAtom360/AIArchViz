use super::*;
use proptest::prelude::*;

fn import(pending: bool, fields: Fields) -> Event {
    Event::Import {
        proposal_pending: pending,
        fields,
    }
}

fn open(running: bool) -> Event {
    Event::Open {
        conversion_running: running,
    }
}

fn ok(pending: bool) -> Event {
    Event::WorkerOk {
        proposal_pending: pending,
    }
}

#[test]
fn i_01_open_with_no_conversion_running_edits_with_the_kind_preset() {
    assert_eq!(
        step(State::Closed, open(false)),
        (State::Editing, Action::OpenDialog)
    );
}

#[test]
fn i_02_open_while_a_conversion_runs_says_so_and_stays_closed() {
    assert_eq!(
        step(State::Closed, open(true)),
        (State::Closed, Action::SayStillConverting)
    );
}

#[test]
fn i_03_import_while_a_proposal_is_pending_is_refused() {
    for fields in [Fields::Valid, Fields::Wrong] {
        assert_eq!(
            step(State::Editing, import(true, fields)),
            (State::Editing, Action::SayFinishProposalFirst)
        );
    }
}

#[test]
fn i_03b_import_from_closed_while_a_proposal_is_pending_stays_closed() {
    assert_eq!(
        step(State::Closed, import(true, Fields::Valid)),
        (State::Closed, Action::SayFinishProposalFirst)
    );
}

#[test]
fn i_04_import_with_a_wrong_field_shows_the_error_at_the_field() {
    assert_eq!(
        step(State::Editing, import(false, Fields::Wrong)),
        (State::Editing, Action::ShowFieldError)
    );
}

#[test]
fn i_05_import_with_every_field_valid_starts_the_conversion() {
    assert_eq!(
        step(State::Editing, import(false, Fields::Valid)),
        (State::Converting, Action::StartConversion)
    );
}

#[test]
fn i_06_a_finished_conversion_with_no_proposal_pending_is_proposed() {
    assert_eq!(
        step(State::Converting, ok(false)),
        (State::Closed, Action::Propose)
    );
}

#[test]
fn i_07_a_finished_conversion_waits_while_a_proposal_is_pending() {
    assert_eq!(
        step(State::Converting, ok(true)),
        (State::Waiting, Action::HoldResult)
    );
}

#[test]
fn i_08_the_held_result_is_proposed_when_the_pending_proposal_ends() {
    assert_eq!(
        step(State::Waiting, Event::PendingEnded),
        (State::Closed, Action::Propose)
    );
}

#[test]
fn i_09_a_failed_conversion_returns_to_the_fields_with_the_reason() {
    assert_eq!(
        step(State::Converting, Event::WorkerFailed),
        (State::Editing, Action::ShowReason)
    );
}

#[test]
fn i_10_cancel_and_esc_do_nothing_while_it_converts() {
    for event in [Event::Cancel, Event::Esc] {
        assert_eq!(
            step(State::Converting, event),
            (State::Converting, Action::None)
        );
    }
}

#[test]
fn i_10b_cancel_and_esc_do_nothing_while_the_result_waits() {
    for event in [Event::Cancel, Event::Esc] {
        assert_eq!(step(State::Waiting, event), (State::Waiting, Action::None));
    }
}

#[test]
fn i_11_esc_and_cancel_close_and_drop_the_typed_fields() {
    for event in [Event::Cancel, Event::Esc] {
        assert_eq!(
            step(State::Editing, event),
            (State::Closed, Action::DropFields)
        );
    }
}

#[test]
fn i_12_closing_the_project_closes_the_dialog_and_drops_a_conversion() {
    for state in [
        State::Closed,
        State::Editing,
        State::Converting,
        State::Waiting,
    ] {
        assert_eq!(
            step(state, Event::ProjectCloses),
            (State::Closed, Action::DropConversion)
        );
    }
}

#[test]
fn i_13_editing_a_field_changes_nothing() {
    assert_eq!(
        step(State::Editing, Event::EditField),
        (State::Editing, Action::None)
    );
}

#[test]
fn i_14_a_larger_model_is_asked_about_and_nothing_is_proposed() {
    assert_eq!(
        step(State::Converting, Event::WorkerLarger),
        (State::Larger, Action::AskAboutSize)
    );
}

#[test]
fn i_15_an_answer_goes_back_to_converting() {
    assert_eq!(
        step(State::Larger, Event::Answered),
        (State::Converting, Action::None)
    );
}

#[test]
fn i_16_cancel_and_esc_close_the_question() {
    for event in [Event::Cancel, Event::Esc] {
        assert_eq!(
            step(State::Larger, event),
            (State::Closed, Action::DropFields)
        );
    }
    assert_eq!(
        step(State::Larger, Event::ProjectCloses),
        (State::Closed, Action::DropConversion)
    );
}

fn any_state() -> impl Strategy<Value = State> {
    prop_oneof![
        Just(State::Closed),
        Just(State::Editing),
        Just(State::Converting),
        Just(State::Larger),
        Just(State::Waiting),
    ]
}

fn any_event() -> impl Strategy<Value = Event> {
    let flag = any::<bool>();
    let fields = prop_oneof![Just(Fields::Valid), Just(Fields::Wrong)];
    prop_oneof![
        flag.prop_map(open),
        Just(Event::EditField),
        (flag, fields).prop_map(|(p, f)| import(p, f)),
        flag.prop_map(ok),
        Just(Event::WorkerFailed),
        Just(Event::WorkerLarger),
        Just(Event::Answered),
        Just(Event::Cancel),
        Just(Event::Esc),
        Just(Event::PendingEnded),
        Just(Event::ProjectCloses),
    ]
}

proptest! {
    /// A conversion only starts from Editing with every field valid and no
    /// proposal pending, and nothing is proposed while one is Pending.
    #[test]
    fn a_conversion_starts_and_a_proposal_is_made_only_when_allowed(
        state in any_state(),
        event in any_event(),
    ) {
        let (next, action) = step(state, event);
        if action == Action::StartConversion {
            prop_assert_eq!(state, State::Editing);
            prop_assert_eq!(next, State::Converting);
            prop_assert_eq!(event, import(false, Fields::Valid));
        }
        if action == Action::Propose {
            let allowed = matches!(
                event,
                Event::WorkerOk {
                    proposal_pending: false
                } | Event::PendingEnded
            );
            prop_assert!(allowed);
            prop_assert_eq!(next, State::Closed);
        }
    }

    /// Cancel and Esc never leave a running or held conversion behind.
    #[test]
    fn cancel_never_drops_a_conversion(state in any_state()) {
        for event in [Event::Cancel, Event::Esc] {
            let (next, action) = step(state, event);
            if matches!(state, State::Converting | State::Waiting) {
                prop_assert_eq!(next, state);
            }
            prop_assert_ne!(action, Action::DropConversion);
        }
    }
}
