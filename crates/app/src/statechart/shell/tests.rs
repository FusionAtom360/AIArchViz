use super::*;

const TABS: [Tab; 4] = [Tab::Inspect, Tab::Constraints, Tab::Assistant, Tab::Project];

fn open() -> Shell {
    let (s, _) = step(Shell::new(), Event::OpenProject { valid: true });
    s
}

fn with(proposal: Region) -> Shell {
    Shell { proposal, ..open() }
}

fn on_tab(tab: Tab) -> Shell {
    Shell { tab, ..open() }
}

#[test]
fn c1_01_open_a_valid_project() {
    let (s, a) = step(Shell::new(), Event::OpenProject { valid: true });
    assert_eq!(s.project, ProjectState::Open);
    assert_eq!(
        (s.view, s.tab, s.proposal),
        (View::Plan, Tab::Inspect, Region::NoProposal)
    );
    assert_eq!(a, Action::LoadProject);
}

#[test]
fn c1_02_create_a_project_proposes_the_first_storey_and_datums() {
    let ev = Event::CreateProject {
        name_given: true,
        folder_given: true,
    };
    let (s, a) = step(Shell::new(), ev);
    assert_eq!(s.project, ProjectState::Open);
    assert_eq!(a, Action::ProposeInitialDatums);
}

#[test]
fn c1_03_open_or_create_invalid_stays_with_the_reason() {
    for ev in [
        Event::OpenProject { valid: false },
        Event::CreateProject {
            name_given: false,
            folder_given: true,
        },
        Event::CreateProject {
            name_given: true,
            folder_given: false,
        },
    ] {
        let (s, a) = step(Shell::new(), ev);
        assert_eq!(s, Shell::new(), "{ev:?}");
        assert_eq!(a, Action::ShowReason, "{ev:?}");
    }
}

#[test]
fn c1_04_close_project_clears_the_session() {
    let (s, a) = step(open(), Event::CloseProject);
    assert_eq!(s, Shell::new());
    assert_eq!(a, Action::ClearSession);
}

#[test]
fn c1_05_close_with_a_pending_proposal_asks_first() {
    let before = with(Region::Pending);
    let (s, a) = step(before, Event::CloseProject);
    assert_eq!(s, before);
    assert_eq!(a, Action::AskDiscardAndClose);
}

#[test]
fn c1_06_switch_to_3d_keeps_the_tab_and_leaves_the_plan_tool() {
    for tab in TABS {
        let (s, a) = step(on_tab(tab), Event::SwitchView);
        assert_eq!((s.view, s.tab), (View::View3d, tab));
        assert_eq!(a, Action::LeavePlanTool);
    }
}

#[test]
fn c1_07_switch_back_to_plan_keeps_the_tab() {
    for tab in TABS {
        let (three, _) = step(on_tab(tab), Event::SwitchView);
        let (s, a) = step(three, Event::SwitchView);
        assert_eq!((s.view, s.tab), (View::Plan, tab));
        assert_eq!(a, Action::None);
    }
}

#[test]
fn c1_08_a_click_selects_that_tab() {
    for from in TABS {
        for to in TABS {
            let (s, a) = step(on_tab(from), Event::ClickTab(to));
            assert_eq!(s.tab, to);
            assert_eq!(a, Action::None);
        }
    }
}

#[test]
fn c1_09_a_proposal_becoming_pending_never_switches_the_tab() {
    for tab in TABS {
        let (s, a) = step(on_tab(tab), Event::Propose { accepted: true });
        assert_eq!(s.tab, tab);
        assert_eq!(s.proposal, Region::Pending);
        assert_eq!(a, Action::ShowBar);
    }
}

#[test]
fn c1_10_details_opens_the_assistant_tab() {
    for tab in TABS {
        let (s, a) = step(
            Shell {
                tab,
                ..with(Region::Pending)
            },
            Event::Details,
        );
        assert_eq!(s.tab, Tab::Assistant);
        assert_eq!(a, Action::None);
    }
}

#[test]
fn c1_11_send_goes_to_the_assistant_tab() {
    for tab in TABS {
        let (s, a) = step(on_tab(tab), Event::Send { empty: false });
        assert_eq!((s.tab, a), (Tab::Assistant, Action::AppendMessage));
        let (s, a) = step(on_tab(tab), Event::Send { empty: true });
        assert_eq!((s.tab, a), (tab, Action::None));
    }
}

#[test]
fn c1_12_enter_in_the_input_is_the_same_as_send() {
    for tab in TABS {
        let (s, a) = step(on_tab(tab), Event::EnterInInput { empty: false });
        assert_eq!((s.tab, a), (Tab::Assistant, Action::AppendMessage));
        let (s, a) = step(on_tab(tab), Event::EnterInInput { empty: true });
        assert_eq!((s.tab, a), (tab, Action::None));
    }
}

#[test]
fn c1_13_select_on_a_constraints_row_opens_inspect() {
    let (s, a) = step(
        on_tab(Tab::Constraints),
        Event::SelectOnRow { names_entity: true },
    );
    assert_eq!((s.tab, a), (Tab::Inspect, Action::SelectEntity));
    let (s, a) = step(
        on_tab(Tab::Constraints),
        Event::SelectOnRow {
            names_entity: false,
        },
    );
    assert_eq!((s.tab, a), (Tab::Constraints, Action::None));
}

#[test]
fn c1_14_an_accepted_proposal_shows_the_bar() {
    let (s, a) = step(open(), Event::Propose { accepted: true });
    assert_eq!(s.proposal, Region::Pending);
    assert_eq!(a, Action::ShowBar);
}

#[test]
fn c1_15_a_rejected_proposal_shows_core_message() {
    let (s, a) = step(open(), Event::Propose { accepted: false });
    assert_eq!(s.proposal, Region::NoProposal);
    assert_eq!(a, Action::ShowCoreMessage);
}

#[test]
fn c1_16_confirm_commits_when_no_violation_is_open() {
    let (s, a) = step(
        with(Region::Pending),
        Event::Confirm {
            unacknowledged: false,
        },
    );
    assert_eq!(s.proposal, Region::NoProposal);
    assert_eq!(a, Action::Commit);
}

#[test]
fn c1_17_confirm_with_an_unacknowledged_violation_says_why() {
    let before = with(Region::Pending);
    let (s, a) = step(
        before,
        Event::Confirm {
            unacknowledged: true,
        },
    );
    assert_eq!(s, before);
    assert_eq!(a, Action::SayAcknowledgeFirst);
}

#[test]
fn c1_18_discard_drops_the_proposal() {
    for p in [Region::Pending, Region::Stale] {
        let (s, a) = step(with(p), Event::Discard);
        assert_eq!(s.proposal, Region::NoProposal);
        assert_eq!(a, Action::DropProposal);
    }
}

#[test]
fn c1_19_esc_never_touches_a_proposal() {
    for p in [Region::NoProposal, Region::Pending, Region::Stale] {
        for view in [View::Plan, View::View3d] {
            for tab in TABS {
                let before = Shell {
                    proposal: p,
                    view,
                    tab,
                    ..open()
                };
                let (s, a) = step(before, Event::Esc);
                assert_eq!(s, before);
                assert_eq!(a, Action::None);
            }
        }
    }
}

#[test]
fn c1_20_a_changed_document_makes_a_pending_proposal_stale() {
    let (s, a) = step(with(Region::Pending), Event::DocumentChanged);
    assert_eq!(s.proposal, Region::Stale);
    assert_eq!(a, Action::ShowOutOfDate);
    // Confirm is disabled: the click does nothing.
    let (s2, a2) = step(
        s,
        Event::Confirm {
            unacknowledged: false,
        },
    );
    assert_eq!((s2, a2), (s, Action::None));
}

#[test]
fn c1_21_undo_and_redo_are_disabled_while_pending() {
    let before = with(Region::Pending);
    for ev in [Event::Undo, Event::Redo] {
        assert_eq!(step(before, ev), (before, Action::None), "{ev:?}");
    }
    assert_eq!(step(open(), Event::Undo).1, Action::Undo);
    assert_eq!(step(open(), Event::Redo).1, Action::Redo);
}

#[test]
fn closing_with_a_stale_proposal_closes() {
    let (s, a) = step(with(Region::Stale), Event::CloseProject);
    assert_eq!((s, a), (Shell::new(), Action::ClearSession));
}

#[test]
fn nothing_but_open_and_create_acts_with_no_project() {
    for ev in [
        Event::CloseProject,
        Event::SwitchView,
        Event::Undo,
        Event::Esc,
        Event::Propose { accepted: true },
    ] {
        assert_eq!(
            step(Shell::new(), ev),
            (Shell::new(), Action::None),
            "{ev:?}"
        );
    }
}

/// C1.08: a tab changes only by a click, Details, Select on a Constraints
/// row, or Send (Enter in the input is Send). Every state against every
/// event, so no row can change it on the side.
#[test]
fn the_tab_changes_only_on_a_listed_event() {
    let mut events = vec![
        Event::OpenProject { valid: true },
        Event::OpenProject { valid: false },
        Event::CreateProject {
            name_given: true,
            folder_given: true,
        },
        Event::CloseProject,
        Event::SwitchView,
        Event::Details,
        Event::Esc,
        Event::DocumentChanged,
        Event::Discard,
        Event::Undo,
        Event::Redo,
    ];
    for flag in [false, true] {
        events.push(Event::Send { empty: flag });
        events.push(Event::EnterInInput { empty: flag });
        events.push(Event::SelectOnRow { names_entity: flag });
        events.push(Event::Propose { accepted: flag });
        events.push(Event::Confirm {
            unacknowledged: flag,
        });
    }
    for tab in TABS {
        events.push(Event::ClickTab(tab));
    }
    for tab in TABS {
        for proposal in [Region::NoProposal, Region::Pending, Region::Stale] {
            for view in [View::Plan, View::View3d] {
                let before = Shell {
                    tab,
                    proposal,
                    view,
                    ..open()
                };
                for ev in &events {
                    let (after, _) = step(before, *ev);
                    if after.tab == before.tab {
                        continue;
                    }
                    let listed = match ev {
                        Event::ClickTab(t) => *t == after.tab,
                        Event::Details => proposal == Region::Pending,
                        Event::Send { empty: false } | Event::EnterInInput { empty: false } => {
                            after.tab == Tab::Assistant
                        }
                        Event::SelectOnRow { names_entity: true } => {
                            before.tab == Tab::Constraints && after.tab == Tab::Inspect
                        }
                        // Closing the project forgets the tab.
                        Event::CloseProject => after.tab == Tab::Inspect,
                        _ => false,
                    };
                    assert!(listed, "{ev:?} moved {before:?} to {after:?}");
                }
            }
        }
    }
}
