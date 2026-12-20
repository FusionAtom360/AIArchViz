//! Chart 4 of docs/mockups/statecharts.md: the proposal bar and the agent's
//! questions. Rows C4.01 to C4.09. Confirm and Discard exist only in the
//! bar. Chart 1 (shell.rs) holds the proposal region the whole window sees;
//! this chart is what the bar itself does.
//!
//! The chart draws "Queued" as a state; here it is the `queued` count of
//! Pending, so the next proposal becomes Pending as the first one ends.
//!
//! T-333d draws the bar; only the tick of an alternative goes through this
//! chart, so the rest is allowed to be unused outside tests.
#![cfg_attr(not(test), allow(dead_code))]

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Violations {
    Clean,
    Has,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Bar {
    Idle,
    Pending {
        violations: Violations,
        /// Proposals the agent sent while this one waits.
        queued: usize,
        /// A ticked alternative changed the echo text (the "Changed" label).
        changed: bool,
    },
    Question,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Event {
    AgentProposes {
        auto_commit_allows: bool,
    },
    CoreReportsViolations,
    AllAcknowledged,
    /// Tick or untick an alternative.
    TickAlternative,
    Confirm,
    Discard,
    /// No click for the wait time set in Project, Settings.
    WaitExpired,
    AgentAsks,
    Answer {
        choice_picked: bool,
    },
    ChatMessage {
        empty: bool,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Action {
    None,
    ShowBar,
    ShowMoreWaiting,
    RegenerateEcho,
    Commit,
    CommitWithoutBar,
    DropAndTellAssistant,
    TellAssistantNoAnswer,
    SayAcknowledgeFirst,
    ShowQuestion,
    ReturnAnswer,
    AppendMessage,
}

fn pending(queued: usize) -> Bar {
    Bar::Pending {
        violations: Violations::Clean,
        queued,
        changed: false,
    }
}

/// One transition of chart 4. A pending proposal ends with Confirm, Discard
/// or the wait running out; the next queued one then becomes Pending.
pub(crate) fn step(bar: Bar, event: Event) -> (Bar, Action) {
    if let Event::ChatMessage { empty } = event {
        let action = if empty {
            Action::None
        } else {
            Action::AppendMessage
        };
        return (bar, action);
    }
    match (bar, event) {
        (
            Bar::Idle,
            Event::AgentProposes {
                auto_commit_allows: true,
            },
        ) => (Bar::Idle, Action::CommitWithoutBar),
        (Bar::Idle, Event::AgentProposes { .. }) => (pending(0), Action::ShowBar),
        (Bar::Idle, Event::AgentAsks) => (Bar::Question, Action::ShowQuestion),
        (
            Bar::Question,
            Event::Answer {
                choice_picked: true,
            },
        ) => (Bar::Idle, Action::ReturnAnswer),
        (
            Bar::Pending {
                violations,
                queued,
                changed,
            },
            Event::AgentProposes { .. },
        ) => (
            Bar::Pending {
                violations,
                queued: queued + 1,
                changed,
            },
            Action::ShowMoreWaiting,
        ),
        (
            Bar::Pending {
                queued, changed, ..
            },
            Event::CoreReportsViolations,
        ) => (
            Bar::Pending {
                violations: Violations::Has,
                queued,
                changed,
            },
            Action::None,
        ),
        (
            Bar::Pending {
                queued, changed, ..
            },
            Event::AllAcknowledged,
        ) => (
            Bar::Pending {
                violations: Violations::Clean,
                queued,
                changed,
            },
            Action::None,
        ),
        (
            Bar::Pending {
                violations, queued, ..
            },
            Event::TickAlternative,
        ) => (
            Bar::Pending {
                violations,
                queued,
                changed: true,
            },
            Action::RegenerateEcho,
        ),
        (
            Bar::Pending {
                violations: Violations::Has,
                ..
            },
            Event::Confirm,
        ) => (bar, Action::SayAcknowledgeFirst),
        (Bar::Pending { queued, .. }, Event::Confirm) => (next(queued), Action::Commit),
        (Bar::Pending { queued, .. }, Event::Discard) => {
            (next(queued), Action::DropAndTellAssistant)
        }
        (Bar::Pending { queued, .. }, Event::WaitExpired) => {
            (next(queued), Action::TellAssistantNoAnswer)
        }
        _ => (bar, Action::None),
    }
}

/// The bar after a pending proposal ends.
fn next(queued: usize) -> Bar {
    if queued == 0 {
        Bar::Idle
    } else {
        pending(queued - 1)
    }
}

#[cfg(test)]
mod tests;
