//! Auto-commit levels (spec 9.4, DEC-42, T-322).
//!
//! The level is a per-project setting the user chooses in the app. Nothing
//! here is a tool: an agent can neither read it as a command nor change it.
//! A blocked proposal (unresolved Referent, Direction or ReferenceSemantics,
//! a held question, a Conflict, a violation not accepted) never commits at
//! any level.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use super::details::{DetailItem, Note};
use crate::identity::Uuid;
use crate::proposal::{Flag, Proposal};
use crate::query::Untrusted;

/// Which proposals commit without the user's confirmation.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AutoCommit {
    /// Every commit needs the user's confirmation (9.4). The default.
    #[default]
    Off,
    /// A proposal with no ambiguities, no Proposed values and no
    /// consequence moves (9.4's auto_commit_unambiguous).
    Unambiguous,
    /// Every proposal that is not blocked, including Proposed values and
    /// consequence moves (DEC-42).
    AllButBlocked,
}

impl AutoCommit {
    /// The levels in the order the app lists them.
    pub const ALL: [AutoCommit; 3] = [
        AutoCommit::Off,
        AutoCommit::Unambiguous,
        AutoCommit::AllButBlocked,
    ];

    /// The name stored in the project and shown in the app.
    pub fn name(self) -> &'static str {
        match self {
            AutoCommit::Off => "off",
            AutoCommit::Unambiguous => "unambiguous",
            AutoCommit::AllButBlocked => "all_but_blocked",
        }
    }

    /// The level named `name`, if any.
    pub fn parse(name: &str) -> Option<AutoCommit> {
        AutoCommit::ALL.into_iter().find(|l| l.name() == name)
    }

    /// Whether this level lets `proposal` commit unconfirmed. `held` is
    /// whether an unanswered question holds it.
    pub(super) fn allows(self, proposal: &Proposal, held: bool) -> bool {
        if proposal.blocked() || held {
            return false;
        }
        match self {
            AutoCommit::Off => false,
            AutoCommit::Unambiguous => {
                proposal.ambiguities.is_empty()
                    && proposal.consequences.is_empty()
                    && !proposal
                        .flags
                        .iter()
                        .any(|f| matches!(f, Flag::ProposedValue { .. }))
            }
            AutoCommit::AllButBlocked => true,
        }
    }
}

/// What a commit made without the user's confirmation did beyond what its
/// echo says: its Proposed values and the entities that moved (DEC-42). The
/// app shows both as Proposed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct AutoCommitted {
    pub level: AutoCommit,
    /// Each Proposed value, as `collection name /path`.
    pub proposed: Vec<Untrusted>,
    /// Each entity that moved or was removed as a consequence.
    pub consequences: Vec<Untrusted>,
    /// The entities behind both lists, sorted, for the plan to mark.
    pub entities: Vec<Uuid>,
}

impl AutoCommitted {
    pub(super) fn new(level: AutoCommit, details: &[DetailItem]) -> Self {
        let mut proposed = Vec::new();
        let mut consequences = Vec::new();
        let mut entities = BTreeSet::new();
        for item in details {
            let DetailItem::Note(note) = item else {
                continue;
            };
            match note {
                Note::ProposedValue {
                    collection,
                    entity,
                    path,
                } => {
                    entities.extend(entity.as_ref().map(|e| e.id));
                    let name = entity
                        .as_ref()
                        .map(|e| e.label.clone().unwrap_or_else(|| short(&e.id.to_string())))
                        .unwrap_or_default();
                    proposed.push(Untrusted::new(
                        format!("{collection} {name} {}", path.untrusted).trim(),
                    ));
                }
                Note::Consequence { entity, name } => {
                    entities.insert(entity.id);
                    let text = entity
                        .label
                        .clone()
                        .or_else(|| name.as_ref().map(|n| n.untrusted.clone()))
                        .unwrap_or_else(|| short(&entity.id.to_string()));
                    consequences.push(Untrusted::new(&text));
                }
                _ => {}
            }
        }
        AutoCommitted {
            level,
            proposed,
            consequences,
            entities: entities.into_iter().collect(),
        }
    }
}

fn short(id: &str) -> String {
    id.chars().take(8).collect()
}
