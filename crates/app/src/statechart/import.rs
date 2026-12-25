//! The import statechart of docs/mockups/import-flow.md: the one Import
//! dialog for a model file, a texture folder and the review of an assistant
//! download (T-333f). Rows i_01 to i_13 of its table.
//!
//! Waiting is a finished conversion held while another proposal is Pending;
//! the result is proposed when that proposal ends. Cancel and Esc are off
//! while the converter runs and while its result waits: the built code has
//! no way to stop the worker (import-flow.md, question 1 (a)).

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum State {
    #[default]
    Closed,
    Editing,
    Converting,
    /// The converted model is larger than its box: the user's answer is
    /// waited for (DEC-396), and nothing is proposed before it.
    Larger,
    Waiting,
}

/// Whether the typed fields pass every check.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Fields {
    Valid,
    /// A field fails to parse, a required one is empty, or an Unknown
    /// license has no note.
    Wrong,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Event {
    /// From a tool, a picker, the Library or Review.
    Open {
        conversion_running: bool,
    },
    EditField,
    Import {
        proposal_pending: bool,
        fields: Fields,
    },
    WorkerOk {
        proposal_pending: bool,
    },
    WorkerFailed,
    /// The model came out larger than its box.
    WorkerLarger,
    /// "Grow the box" or "Scale the model down".
    Answered,
    Cancel,
    Esc,
    /// The Pending proposal was confirmed or discarded.
    PendingEnded,
    ProjectCloses,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Action {
    None,
    /// Show the dialog with the kind preset (a Review: source read-only).
    OpenDialog,
    SayStillConverting,
    SayFinishProposalFirst,
    /// Red text under the first failing field; nothing is sent.
    ShowFieldError,
    StartConversion,
    /// Propose the asset and its use; the proposal bar appears.
    Propose,
    /// Keep the result: "Done. It is proposed when you confirm or discard
    /// the proposal above."
    HoldResult,
    /// "Not imported: <reason>"; the user's fields are kept.
    ShowReason,
    DropFields,
    /// The two sizes, "Grow the box", "Scale the model down" and Cancel.
    AskAboutSize,
    DropConversion,
}

/// One transition of the chart.
pub(crate) fn step(state: State, event: Event) -> (State, Action) {
    use Action as A;
    use State as S;
    match (state, event) {
        (_, Event::ProjectCloses) => (S::Closed, A::DropConversion),
        (
            S::Closed,
            Event::Open {
                conversion_running: false,
            },
        ) => (S::Editing, A::OpenDialog),
        (
            S::Closed,
            Event::Open {
                conversion_running: true,
            },
        ) => (S::Closed, A::SayStillConverting),
        (
            S::Closed | S::Editing,
            Event::Import {
                proposal_pending: true,
                ..
            },
        ) => (state, A::SayFinishProposalFirst),
        (
            S::Editing,
            Event::Import {
                fields: Fields::Wrong,
                ..
            },
        ) => (S::Editing, A::ShowFieldError),
        (
            S::Editing,
            Event::Import {
                fields: Fields::Valid,
                ..
            },
        ) => (S::Converting, A::StartConversion),
        (
            S::Converting,
            Event::WorkerOk {
                proposal_pending: false,
            },
        ) => (S::Closed, A::Propose),
        (
            S::Converting,
            Event::WorkerOk {
                proposal_pending: true,
            },
        ) => (S::Waiting, A::HoldResult),
        (S::Waiting, Event::PendingEnded) => (S::Closed, A::Propose),
        (S::Converting, Event::WorkerFailed) => (S::Editing, A::ShowReason),
        (S::Converting, Event::WorkerLarger) => (S::Larger, A::AskAboutSize),
        (S::Larger, Event::Answered) => (S::Converting, A::None),
        (S::Editing | S::Larger, Event::Cancel | Event::Esc) => (S::Closed, A::DropFields),
        _ => (state, A::None),
    }
}

#[cfg(test)]
mod tests;
