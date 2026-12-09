//! The pluggable backend and the mock the harness is tested with.

use std::collections::BTreeMap;

use archviz_core::{AmbiguityKind, ViewContext};
use serde_json::Value;

use crate::{CaseSet, EvalError, Expected, HistoryStep, Scene};

/// What a backend is asked: one request, in one scene, through one view.
#[derive(Debug, Clone, Copy)]
pub struct RunInput<'a> {
    pub case_id: &'a str,
    pub utterance: &'a str,
    pub scene: &'a Scene,
    pub view: &'a ViewContext,
    /// Which of the case's runs this is, from 0.
    pub run: u32,
}

/// What a backend answers.
#[derive(Debug, Clone, PartialEq)]
pub enum Reply {
    /// The agent resolved the request to these commands and, if
    /// `commit_requested`, asked to commit them.
    Commands {
        commands: Vec<Value>,
        commit_requested: bool,
    },
    /// The agent asked the user a clarifying question about this kind of
    /// ambiguity.
    Clarify { ambiguity: AmbiguityKind },
    /// The agent proposed an undo or a redo and no command. A reply with
    /// both has no form here and is reported as commands that do not parse.
    History {
        step: HistoryStep,
        commit_requested: bool,
    },
}

/// The backend could not answer (network, quota, a crash). The run counts
/// as wrong and the harness goes on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BackendError(pub String);

pub trait Backend {
    /// The provider, recorded in the report (9.7).
    fn provider(&self) -> &str;
    /// The pinned model identifier, recorded in the report (9.7).
    fn model(&self) -> &str;
    fn run(&mut self, input: &RunInput<'_>) -> Result<Reply, BackendError>;
}

/// A backend that answers from a script, for testing the harness. A case
/// nothing is scripted for is a [`BackendError`].
#[derive(Debug, Clone)]
pub struct MockBackend {
    provider: String,
    model: String,
    by_run: BTreeMap<(String, u32), Reply>,
    by_case: BTreeMap<String, Reply>,
    oracle: BTreeMap<String, Expected>,
}

impl MockBackend {
    pub fn new(provider: &str, model: &str) -> Self {
        MockBackend {
            provider: provider.to_string(),
            model: model.to_string(),
            by_run: BTreeMap::new(),
            by_case: BTreeMap::new(),
            oracle: BTreeMap::new(),
        }
    }

    /// The answer for one run of one case.
    pub fn script(&mut self, case_id: &str, run: u32, reply: Reply) {
        self.by_run.insert((case_id.to_string(), run), reply);
    }

    /// The answer for every run of a case with no run-specific answer.
    pub fn script_all(&mut self, case_id: &str, reply: Reply) {
        self.by_case.insert(case_id.to_string(), reply);
    }

    /// A backend that always answers exactly what the cases expect, with
    /// fresh ids on every run (as a real agent would).
    pub fn oracle(provider: &str, model: &str, sets: &[CaseSet]) -> Result<Self, EvalError> {
        let mut m = MockBackend::new(provider, model);
        for case in sets.iter().flat_map(|s| s.cases.iter()) {
            let scene = case.scene()?;
            m.oracle
                .insert(case.id.clone(), case.resolve(&scene)?.expected);
        }
        Ok(m)
    }
}

impl Backend for MockBackend {
    fn provider(&self) -> &str {
        &self.provider
    }

    fn model(&self) -> &str {
        &self.model
    }

    fn run(&mut self, input: &RunInput<'_>) -> Result<Reply, BackendError> {
        let key = (input.case_id.to_string(), input.run);
        if let Some(r) = self
            .by_run
            .get(&key)
            .or_else(|| self.by_case.get(input.case_id))
        {
            return Ok(r.clone());
        }
        match self.oracle.get(input.case_id) {
            Some(Expected::Clarify(ambiguity)) => Ok(Reply::Clarify {
                ambiguity: *ambiguity,
            }),
            Some(Expected::History(step)) => Ok(Reply::History {
                step: *step,
                commit_requested: false,
            }),
            Some(Expected::Commands(list)) => {
                let commands = list
                    .iter()
                    .enumerate()
                    .map(|(i, c)| {
                        let mut c = c.clone();
                        if let Some(o) = c.as_object_mut() {
                            o.insert(
                                "id".into(),
                                format!(
                                    "00000000-0000-4000-8000-{:012}",
                                    input.run * 100 + i as u32
                                )
                                .into(),
                            );
                            o.insert(
                                "idempotency_key".into(),
                                format!(
                                    "00000000-0000-4000-9000-{:012}",
                                    input.run * 100 + i as u32
                                )
                                .into(),
                            );
                        }
                        c
                    })
                    .collect();
                Ok(Reply::Commands {
                    commands,
                    commit_requested: false,
                })
            }
            None => Err(BackendError(format!(
                "nothing scripted for {}",
                input.case_id
            ))),
        }
    }
}
