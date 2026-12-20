//! Chart 1 of docs/mockups/statecharts.md: project, view, right tab and the
//! proposal region of the shell. Rows C1.01 to C1.21.
//!
//! The screen builds the events of T-333b (open, create, close, view switch,
//! Undo, Redo); the rest are built when T-333c and T-333d wire the tabs and
//! the proposal bar, so the unused ones are allowed outside tests until then.
#![cfg_attr(not(test), allow(dead_code))]

/// Is a project open?
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ProjectState {
    NoProject,
    Open,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum View {
    Plan,
    View3d,
}

/// The right panel's tab.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Tab {
    Inspect,
    Constraints,
    Assistant,
    Project,
}

/// The proposal region. Chart 4 (proposal_bar.rs) holds the bar's own states.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Region {
    NoProposal,
    Pending,
    Stale,
}

/// The four regions of chart 1. They run at the same time; a row changes
/// another region only where it says so.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Shell {
    pub project: ProjectState,
    pub view: View,
    pub tab: Tab,
    pub proposal: Region,
}

impl Shell {
    /// No project open; the regions hold the values a project opens with.
    pub(crate) fn new() -> Self {
        Shell {
            project: ProjectState::NoProject,
            view: View::Plan,
            tab: Tab::Inspect,
            proposal: Region::NoProposal,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Event {
    OpenProject {
        valid: bool,
    },
    CreateProject {
        name_given: bool,
        folder_given: bool,
    },
    CloseProject,
    /// Key 3 or the Plan/3D switch.
    SwitchView,
    ClickTab(Tab),
    /// Details in the proposal bar.
    Details,
    /// Send in the docked input.
    Send {
        empty: bool,
    },
    EnterInInput {
        empty: bool,
    },
    /// Select on a Constraints row.
    SelectOnRow {
        names_entity: bool,
    },
    /// A tool, a form or the assistant proposes; `accepted` is core's answer.
    Propose {
        accepted: bool,
    },
    Confirm {
        unacknowledged: bool,
    },
    Discard,
    Esc,
    /// The document version changed.
    DocumentChanged,
    Undo,
    Redo,
}

/// What the screen does; the transition never does it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Action {
    None,
    LoadProject,
    ProposeInitialDatums,
    ShowReason,
    ClearSession,
    AskDiscardAndClose,
    LeavePlanTool,
    AppendMessage,
    SelectEntity,
    ShowBar,
    ShowCoreMessage,
    Commit,
    SayAcknowledgeFirst,
    DropProposal,
    ShowOutOfDate,
    Undo,
    Redo,
}

/// One transition of chart 1. With no project open only Open and Create act.
pub(crate) fn step(s: Shell, event: Event) -> (Shell, Action) {
    if s.project == ProjectState::NoProject {
        return match event {
            Event::OpenProject { valid: true } => (opened(), Action::LoadProject),
            Event::CreateProject {
                name_given: true,
                folder_given: true,
            } => (opened(), Action::ProposeInitialDatums),
            Event::OpenProject { .. } | Event::CreateProject { .. } => (s, Action::ShowReason),
            _ => (s, Action::None),
        };
    }
    let pending = s.proposal == Region::Pending;
    match event {
        Event::OpenProject { .. } | Event::CreateProject { .. } | Event::Esc => (s, Action::None),
        Event::CloseProject if pending => (s, Action::AskDiscardAndClose),
        Event::CloseProject => (Shell::new(), Action::ClearSession),
        Event::SwitchView if s.view == View::Plan => (
            Shell {
                view: View::View3d,
                ..s
            },
            Action::LeavePlanTool,
        ),
        Event::SwitchView => (
            Shell {
                view: View::Plan,
                ..s
            },
            Action::None,
        ),
        Event::ClickTab(tab) => (Shell { tab, ..s }, Action::None),
        Event::Details if pending => (
            Shell {
                tab: Tab::Assistant,
                ..s
            },
            Action::None,
        ),
        Event::Details => (s, Action::None),
        Event::Send { empty } | Event::EnterInInput { empty } => {
            if empty {
                (s, Action::None)
            } else {
                (
                    Shell {
                        tab: Tab::Assistant,
                        ..s
                    },
                    Action::AppendMessage,
                )
            }
        }
        Event::SelectOnRow { names_entity: true } if s.tab == Tab::Constraints => (
            Shell {
                tab: Tab::Inspect,
                ..s
            },
            Action::SelectEntity,
        ),
        Event::SelectOnRow { .. } => (s, Action::None),
        Event::Propose { accepted } if s.proposal == Region::NoProposal => {
            if accepted {
                (
                    Shell {
                        proposal: Region::Pending,
                        ..s
                    },
                    Action::ShowBar,
                )
            } else {
                (s, Action::ShowCoreMessage)
            }
        }
        Event::Propose { .. } => (s, Action::None),
        Event::Confirm {
            unacknowledged: true,
        } if pending => (s, Action::SayAcknowledgeFirst),
        Event::Confirm { .. } if pending => (
            Shell {
                proposal: Region::NoProposal,
                ..s
            },
            Action::Commit,
        ),
        Event::Confirm { .. } => (s, Action::None),
        Event::Discard if s.proposal != Region::NoProposal => (
            Shell {
                proposal: Region::NoProposal,
                ..s
            },
            Action::DropProposal,
        ),
        Event::Discard => (s, Action::None),
        Event::DocumentChanged if pending => (
            Shell {
                proposal: Region::Stale,
                ..s
            },
            Action::ShowOutOfDate,
        ),
        Event::DocumentChanged => (s, Action::None),
        Event::Undo if !pending => (s, Action::Undo),
        Event::Redo if !pending => (s, Action::Redo),
        Event::Undo | Event::Redo => (s, Action::None),
    }
}

fn opened() -> Shell {
    Shell {
        project: ProjectState::Open,
        ..Shell::new()
    }
}

#[cfg(test)]
mod tests;
