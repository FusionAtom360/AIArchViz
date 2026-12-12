//! The hold of T-387 (spec 9.2, 9.3, P4; DEC-35). An ambiguous
//! resolve_reference or resolve_direction opens a question. A proposal made
//! while it is open that uses one of its candidates cannot be confirmed or
//! committed. Only the user settles a question: no tool call does.

use std::collections::BTreeSet;

use serde_json::Value;

use super::{EditSession, EditToolError};
use crate::command::{Action, DimensionTarget};
use crate::document::Document;
use crate::identity::Uuid;
use crate::log::History;
use crate::proposal::{AmbiguityKind, ProposedAction};
use crate::query::{AxisSign, moved, spoken_name};

/// Questions a session holds at once.
pub const MAX_QUESTIONS: usize = 64;

/// Who asked the tool that was ambiguous.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Client {
    /// A client of the MCP server.
    Mcp,
    /// The built-in agent: the user's next chat message answers it.
    Agent,
}

/// What an ambiguous result could have meant.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Choices {
    Referent(Vec<Uuid>),
    Direction(Vec<AxisSign>),
}

impl Choices {
    pub fn kind(&self) -> AmbiguityKind {
        match self {
            Choices::Referent(_) => AmbiguityKind::Referent,
            Choices::Direction(_) => AmbiguityKind::Direction,
        }
    }
}

/// A question that holds a pending proposal, for the app's review.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HeldQuestion {
    pub question: u32,
    pub kind: AmbiguityKind,
    /// The candidates in the user's words; an index into it is the pick.
    pub names: Vec<String>,
    /// The user can still pick or dismiss it.
    pub open: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum State {
    Open,
    /// The pick stands while the history stays at `version`.
    Picked {
        pick: usize,
        version: u64,
    },
    /// Answered in the chat, in words core does not read.
    Spoken,
}

#[derive(Debug, Clone)]
pub(super) struct Question {
    client: Client,
    choices: Choices,
    names: Vec<String>,
    state: State,
}

/// Why one proposal is held.
#[derive(Debug, Clone)]
pub(super) struct Hold {
    pub(super) question: u32,
    kind: AmbiguityKind,
    names: Vec<String>,
    /// The candidates the proposal uses, as indexes.
    used: BTreeSet<usize>,
}

impl EditSession {
    /// Opens a question, unless the same one is open or already answered.
    pub fn raise(
        &mut self,
        history: &History,
        client: Client,
        choices: Choices,
    ) -> Result<(), EditToolError> {
        let version = history.version();
        let known = self.questions.values().any(|q| {
            q.client == client
                && q.choices == choices
                && match q.state {
                    State::Open | State::Spoken => true,
                    State::Picked { version: at, .. } => at == version,
                }
        });
        if known {
            return Ok(());
        }
        if self.questions.len() >= MAX_QUESTIONS {
            return Err(EditToolError::TooManyQuestions);
        }
        let names = match &choices {
            Choices::Referent(ids) => ids
                .iter()
                .map(|id| spoken_name(history.document(), *id))
                .collect(),
            Choices::Direction(senses) => senses.iter().map(|s| s.compass().to_string()).collect(),
        };
        let id = self.next_question;
        self.next_question = self.next_question.saturating_add(1);
        self.questions.insert(
            id,
            Question {
                client,
                choices,
                names,
                state: State::Open,
            },
        );
        Ok(())
    }

    /// The user's pick of candidate `pick` of an open question, or `None` to
    /// dismiss it. Not a tool: only the app calls it. A pick releases the
    /// proposals that agree with it; a dismissal releases every proposal the
    /// question held.
    pub fn answer(
        &mut self,
        history: &History,
        question: u32,
        pick: Option<usize>,
    ) -> Result<(), EditToolError> {
        let q = self
            .questions
            .get_mut(&question)
            .filter(|q| q.state == State::Open && pick.is_none_or(|i| i < q.names.len()))
            .ok_or(EditToolError::UnknownQuestion)?;
        match pick {
            Some(pick) => {
                q.state = State::Picked {
                    pick,
                    version: history.version(),
                }
            }
            None => {
                self.questions.remove(&question);
            }
        }
        for holds in self.holds.values_mut() {
            holds.retain(|h| {
                h.question != question || pick.is_some_and(|pick| h.used != BTreeSet::from([pick]))
            });
        }
        self.holds.retain(|_, holds| !holds.is_empty());
        Ok(())
    }

    /// The user sent a chat message: it answers what the built-in agent's
    /// questions asked, so the agent proposes again. A proposal already held
    /// stays held.
    pub fn user_spoke(&mut self) {
        // A new exchange begins (T-323).
        self.exchange = None;
        self.questions
            .retain(|_, q| q.client != Client::Agent || q.state != State::Spoken);
        for q in self.questions.values_mut() {
            if q.client == Client::Agent {
                q.state = State::Spoken;
            }
        }
    }

    /// Whether a question holds the proposal `id`.
    pub(super) fn held(&self, id: Uuid) -> bool {
        self.holds.contains_key(&id)
    }

    /// The questions that hold the proposal `id`.
    pub(super) fn held_questions(&self, id: Uuid) -> Vec<HeldQuestion> {
        self.holds
            .get(&id)
            .into_iter()
            .flatten()
            .map(|h| HeldQuestion {
                question: h.question,
                kind: h.kind,
                names: h.names.clone(),
                open: self
                    .questions
                    .get(&h.question)
                    .is_some_and(|q| q.state == State::Open),
            })
            .collect()
    }

    /// What holds a proposal of `action`, made now: it takes `base` to
    /// `after`. `also` is what an operator moves, which its commands may not
    /// name.
    pub(super) fn holds_on(
        &self,
        history: &History,
        action: &ProposedAction,
        after: &Document,
        also: &[Uuid],
    ) -> Vec<Hold> {
        let base = history.document();
        let mut acted = acted_on(base, action);
        acted.extend(also.iter().copied());
        let senses: Vec<AxisSign> = acted
            .iter()
            .flat_map(|id| moved(base, after, *id))
            .collect();
        self.questions
            .iter()
            .filter_map(|(question, q)| {
                let used: BTreeSet<usize> = match &q.choices {
                    Choices::Referent(ids) => ids
                        .iter()
                        .enumerate()
                        .filter(|(_, id)| acted.contains(id))
                        .map(|(i, _)| i)
                        .collect(),
                    Choices::Direction(of) => of
                        .iter()
                        .enumerate()
                        .filter(|(_, sense)| senses.contains(sense))
                        .map(|(i, _)| i)
                        .collect(),
                };
                let holds = match q.state {
                    State::Open => !used.is_empty(),
                    State::Picked { pick, version } => {
                        version == history.version()
                            && !used.is_empty()
                            && used != BTreeSet::from([pick])
                    }
                    State::Spoken => false,
                };
                holds.then(|| Hold {
                    question: *question,
                    kind: q.choices.kind(),
                    names: q.names.clone(),
                    used,
                })
            })
            .collect()
    }
}

/// The ids the commands of `action` name in their arguments, and what a
/// dimension set directly belongs to.
fn acted_on(base: &Document, action: &ProposedAction) -> BTreeSet<Uuid> {
    let mut out = BTreeSet::new();
    let ProposedAction::Commands { commands } = action else {
        return out;
    };
    for command in commands {
        if let Ok(value) = serde_json::to_value(&command.action) {
            ids_in(&value, &mut out);
        }
        // A constraint's id says nothing about what it moves.
        if let Action::SetConstraintValue(set) = &command.action
            && let DimensionTarget::Constraint { constraint } = set.target
            && let Some(c) = base.constraints.get(&constraint)
            && let Ok(value) = serde_json::to_value(c)
        {
            ids_in(&value, &mut out);
        }
    }
    out
}

fn ids_in(value: &Value, out: &mut BTreeSet<Uuid>) {
    match value {
        Value::String(_) => {
            if let Ok(id) = serde_json::from_value(value.clone()) {
                out.insert(id);
            }
        }
        Value::Array(items) => items.iter().for_each(|v| ids_in(v, out)),
        Value::Object(fields) => fields.values().for_each(|v| ids_in(v, out)),
        _ => {}
    }
}
