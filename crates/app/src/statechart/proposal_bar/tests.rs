use super::*;

fn pending(queued: usize) -> Bar {
    Bar::Pending {
        violations: Violations::Clean,
        queued,
        changed: false,
    }
}

fn proposes() -> Event {
    Event::AgentProposes {
        auto_commit_allows: false,
    }
}

#[test]
fn c4_01_an_agent_proposal_shows_the_bar_with_the_echo_text() {
    let (b, a) = step(Bar::Idle, proposes());
    assert_eq!((b, a), (pending(0), Action::ShowBar));
}

#[test]
fn c4_02_a_second_proposal_waits_behind_the_first() {
    let (b, a) = step(pending(0), proposes());
    assert_eq!((b, a), (pending(1), Action::ShowMoreWaiting));
    let (b, _) = step(b, proposes());
    assert_eq!(b, pending(2));
}

#[test]
fn c4_03_ticking_an_alternative_regenerates_and_marks_it_changed() {
    let (b, a) = step(pending(1), Event::TickAlternative);
    let want = Bar::Pending {
        violations: Violations::Clean,
        queued: 1,
        changed: true,
    };
    assert_eq!((b, a), (want, Action::RegenerateEcho));
}

#[test]
fn c4_04_confirm_commits() {
    assert_eq!(
        step(pending(0), Event::Confirm),
        (Bar::Idle, Action::Commit)
    );
}

#[test]
fn c4_05_auto_commit_commits_without_the_bar() {
    let ev = Event::AgentProposes {
        auto_commit_allows: true,
    };
    assert_eq!(step(Bar::Idle, ev), (Bar::Idle, Action::CommitWithoutBar));
}

#[test]
fn c4_06_discard_drops_it_and_tells_the_assistant() {
    assert_eq!(
        step(pending(0), Event::Discard),
        (Bar::Idle, Action::DropAndTellAssistant)
    );
}

#[test]
fn c4_07_no_click_for_the_wait_time_tells_the_assistant() {
    assert_eq!(
        step(pending(0), Event::WaitExpired),
        (Bar::Idle, Action::TellAssistantNoAnswer)
    );
}

#[test]
fn c4_08_an_answer_returns_to_the_assistant() {
    let (b, a) = step(
        Bar::Question,
        Event::Answer {
            choice_picked: true,
        },
    );
    assert_eq!((b, a), (Bar::Idle, Action::ReturnAnswer));
    let (b, a) = step(
        Bar::Question,
        Event::Answer {
            choice_picked: false,
        },
    );
    assert_eq!((b, a), (Bar::Question, Action::None));
}

#[test]
fn c4_09_a_chat_message_appends_in_any_state() {
    for bar in [Bar::Idle, pending(2), Bar::Question] {
        assert_eq!(
            step(bar, Event::ChatMessage { empty: false }),
            (bar, Action::AppendMessage)
        );
        assert_eq!(
            step(bar, Event::ChatMessage { empty: true }),
            (bar, Action::None)
        );
    }
}

#[test]
fn violations_block_confirm_until_acknowledged() {
    let (b, _) = step(pending(0), Event::CoreReportsViolations);
    let has = Bar::Pending {
        violations: Violations::Has,
        queued: 0,
        changed: false,
    };
    assert_eq!(b, has);
    assert_eq!(step(b, Event::Confirm), (has, Action::SayAcknowledgeFirst));
    assert_eq!(step(b, Event::AllAcknowledged).0, pending(0));
}

#[test]
fn the_agent_asking_from_idle_opens_a_question() {
    assert_eq!(
        step(Bar::Idle, Event::AgentAsks),
        (Bar::Question, Action::ShowQuestion)
    );
}

#[test]
fn when_the_pending_one_ends_the_next_queued_one_becomes_pending() {
    for (ev, act) in [
        (Event::Confirm, Action::Commit),
        (Event::Discard, Action::DropAndTellAssistant),
        (Event::WaitExpired, Action::TellAssistantNoAnswer),
    ] {
        let changed = Bar::Pending {
            violations: Violations::Clean,
            queued: 2,
            changed: true,
        };
        assert_eq!(step(changed, ev), (pending(1), act), "{ev:?}");
    }
}
