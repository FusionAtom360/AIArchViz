//! Proposal review (T-204, spec 8.3, 8.4, 9.4).
//!
//! Every proposal the app makes is shown in the review panel before it can
//! be committed: the echo text the user confirms, the diff (before and after
//! in display units), violations, ambiguities, Proposed flags, consequences
//! and alternatives, then Confirm or Discard.
//!
//! The panel is the only way to commit: `Session::commit` takes a
//! [`Confirmed`], which only this module can make, from the panel's Confirm
//! ([`Review::confirm`]) or, when the user has turned on
//! `auto_commit_unambiguous` (off by default), from [`Review::auto`] for a
//! proposal with no ambiguities, no Proposed values, no consequence moves and
//! no measurement made reference (7.5) and no dimension transcribed from the
//! underlay (6.6, Q-107).

use std::collections::BTreeMap;

use archviz_core::{
    AcknowledgeViolations, Action, AutoCommit, Command, Constraint, ConstraintKind,
    ConstraintStatus, DimensionTarget, Document, Length, ProposedAction, SetConstraintValue, Uuid,
    ViolationKey, ViolationKind, describe_constraint, format_length,
};
use serde_json::Value;

use crate::dimension::{self, ConflictReport};
use crate::dimension_layout::from_origin;
use crate::preview;
use crate::session::Pending;

mod auto;
mod names;
mod rechosen;
use names::demotions;
pub(crate) use names::{Names, array, singular, text, uuid, words};

/// Review settings (9.4, DEC-42).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Settings {
    /// Which proposals commit without review: none (the default), those
    /// with no ambiguities, no Proposed values, no consequence moves and no
    /// measurement made reference, or all that are not blocked. The project
    /// keeps it; the user chooses it here and nowhere else.
    pub auto_commit: AutoCommit,
}

/// A proposal the user has confirmed: what `Session::commit` takes. Only
/// this module makes one.
#[derive(Debug)]
pub struct Confirmed(Pending);

impl Confirmed {
    /// The proposal to commit.
    pub fn pending(&self) -> &Pending {
        &self.0
    }
}

/// A violation the user can accept (7.7, Q-86 (2)): "Accept" appends
/// AcknowledgeViolations for its key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mark {
    pub key: ViolationKey,
    /// The violation in words, with "(accepted)" when it is.
    pub line: String,
    pub accepted: bool,
    /// Accepted by an earlier commit, so not this proposal's to withdraw.
    pub locked: bool,
}

/// One option of a choice in the panel: a ReferenceSemantics candidate (a
/// radio button) or a PolicyChoice alternative (a checkbox).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pick {
    /// The dimension the option is about: a move's `edit` or `absorb` entry.
    pub choice: Uuid,
    pub label: String,
    pub chosen: bool,
}

/// What the user can choose in the panel. Each choice re-proposes the
/// commands with the choice made (`Review::rechosen`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Choice {
    /// Accept or withdraw the acceptance of a violation.
    Accept { key: ViolationKey, on: bool },
    /// Pick a ReferenceSemantics candidate: the move's `edit`.
    Pick { edit: Uuid },
    /// Take or drop a PolicyChoice: a dimension in the move's `absorb`.
    Absorb { choice: Uuid, on: bool },
    /// Make a conflicting constraint a reference (7.5).
    MakeReference { constraint: Uuid },
}

/// The `edit` and `absorb` of each move command.
fn moves(commands: &mut [Command]) -> Vec<(&mut Option<Uuid>, &mut Vec<Uuid>)> {
    commands
        .iter_mut()
        .filter_map(|c| match &mut c.action {
            Action::MoveWall(m) => Some((&mut m.edit, &mut m.absorb)),
            Action::MoveOpening(m) => Some((&mut m.edit, &mut m.absorb)),
            Action::MoveOccurrence(m) => Some((&mut m.edit, &mut m.absorb)),
            _ => None,
        })
        .collect()
}

/// A proposal as the review panel shows it, every value named and every
/// length in feet-inches.
#[derive(Debug, Clone, PartialEq)]
pub struct Review {
    pending: Pending,
    /// The resolved commands in canonical plain language (9.4).
    pub echo: Vec<String>,
    /// One line per changed entity, then one per changed value.
    pub diff: Vec<String>,
    pub violations: Vec<String>,
    /// Unresolved Referent, Direction, Magnitude and ReferenceSemantics
    /// choices, each with its candidates.
    pub ambiguities: Vec<String>,
    /// PolicyChoice candidates: other dimensions that could absorb a move
    /// (8.7 (b)).
    pub alternatives: Vec<String>,
    /// Values the proposal adds or changes with source Proposed.
    pub proposed: Vec<String>,
    /// Existing elements the proposal changes (6.7): one line per element,
    /// then one per changed value, from its baseline value to the new one.
    pub existing: Vec<String>,
    /// Entities that move as a consequence (8.7).
    pub consequences: Vec<String>,
    /// Measurements the proposal makes reference (7.5): each with what it
    /// disagrees with, its typed and computed values and the residual.
    pub demoted: Vec<String>,
    /// Dimensions the proposal adds or changes with provenance Transcribed,
    /// each in the echo's words (6.6): read off the underlay, so the user
    /// confirms them, never auto_commit_unambiguous.
    pub transcribed: Vec<String>,
    /// Solver conflicts, each naming its constraints (7.5).
    pub conflicts: ConflictReport,
    /// Whether the proposal rests on Proposed values already in the model.
    pub provisional: bool,
    /// Whether something stops the commit, and what.
    pub blocked: Vec<String>,
    /// Ambiguities other than ReferenceSemantics, worded as `ambiguities`
    /// words them; those are `candidates`.
    pub other_ambiguities: Vec<String>,
    /// The violations, each with its Accept checkbox.
    pub marks: Vec<Mark>,
    /// ReferenceSemantics candidates, radio buttons; kept once one is picked.
    pub candidates: Vec<Pick>,
    /// PolicyChoice alternatives, checkboxes; kept once one is taken.
    pub policies: Vec<Pick>,
    /// The constraints of the conflicts that can be made reference.
    pub settle: Vec<dimension::Settle>,
}

impl Review {
    /// The review of `pending`, proposed against `doc`.
    pub fn new(doc: &Document, pending: Pending) -> Review {
        let result = &pending.result;
        let diff_json = array(&result["diff"]);
        let names = Names::new(doc, diff_json);

        let mut diff = Vec::new();
        for entry in diff_json {
            let collection = entry["collection"].as_str().unwrap_or_default();
            let after = entry.get("after").filter(|v| !v.is_null());
            let before = entry.get("before").filter(|v| !v.is_null());
            let name = names.entity(collection, uuid(&entry["id"]), after.or(before));
            let change = entry["change"].as_str().unwrap_or_default();
            diff.push(format!("{} {name}", words(change)));
            if change == "changed" {
                for path in array(&entry["changed_paths"])
                    .iter()
                    .filter_map(Value::as_str)
                {
                    let at = |field: &str| entry[field].pointer(path);
                    diff.push(format!(
                        "  {path}: {} -> {}",
                        text(at("before_display")),
                        text(at("after_display"))
                    ));
                }
            }
        }

        let mut marks = Vec::new();
        let violations = array(&result["violations"])
            .iter()
            .map(|v| {
                let kind = words(v["key"]["kind"].as_str().unwrap_or_default());
                let of: Vec<String> = array(&v["key"]["entities"])
                    .iter()
                    .filter_map(uuid)
                    .map(|id| names.id(id))
                    .collect();
                let accepted = v["acknowledged"] == Value::Bool(true);
                let ack = if accepted { " (accepted)" } else { "" };
                let detail = names.detail(None, &v["detail"]);
                let detail = if detail.is_empty() {
                    String::new()
                } else {
                    format!(" ({detail})")
                };
                let key = serde_json::from_value::<ViolationKey>(v["key"].clone()).ok();
                let note = if !accepted && key.as_ref().is_some_and(|k| !k.kind.blocks_commit()) {
                    " (does not block)"
                } else {
                    ""
                };
                let line = format!("{kind}: {}{detail}{ack}{note}", of.join(", "));
                if let Some(key) = key {
                    marks.push(Mark {
                        locked: doc.acknowledged.contains(&key),
                        key,
                        line: line.clone(),
                        accepted,
                    });
                }
                line
            })
            .collect();

        let mut ambiguities = Vec::new();
        let mut other_ambiguities = Vec::new();
        let mut alternatives = Vec::new();
        let mut candidates = Vec::new();
        let mut policies = Vec::new();
        for a in array(&result["ambiguities"]) {
            let kind = a["kind"].as_str().unwrap_or_default();
            let default = uuid(&a["default"]);
            let lines: Vec<(Option<Uuid>, String)> = array(&a["candidates"])
                .iter()
                .map(|c| (uuid(&c["choice"]), names.candidate(c, default)))
                .collect();
            let picks: Vec<Pick> = lines
                .iter()
                .filter_map(|(choice, label)| {
                    choice.map(|choice| Pick {
                        choice,
                        label: label.clone(),
                        chosen: false,
                    })
                })
                .collect();
            if kind == "policy_choice" {
                policies.extend(picks);
                alternatives.extend(lines.into_iter().map(|(_, l)| l));
            } else {
                let mut block = vec![format!("{}: which one?", words(kind))];
                block.extend(lines.into_iter().map(|(_, l)| format!("  {l}")));
                if kind == "reference_semantics" {
                    candidates.extend(picks);
                } else {
                    other_ambiguities.extend(block.iter().cloned());
                }
                ambiguities.extend(block);
            }
        }

        let mut proposed = Vec::new();
        let mut existing = Vec::new();
        for flag in array(&result["flags"]) {
            if let Some(f) = flag.get("proposed_value") {
                let collection = f["collection"].as_str().unwrap_or_default();
                let name = names.entity(collection, uuid(&f["id"]), None);
                proposed.push(format!("{name} {}", text(f.get("path"))));
            } else if let Some(f) = flag.get("existing_condition_edit") {
                existing.extend(names.existing(f, diff_json));
            }
        }

        let consequences = array(&result["consequences"])
            .iter()
            .filter_map(uuid)
            .map(|id| names.id(id))
            .collect();
        let demoted = demotions(doc, &pending, &names);
        let mut transcribed: Vec<String> = diff_json
            .iter()
            .filter(|d| {
                d["collection"].as_str() == Some("constraints")
                    && matches!(d["change"].as_str(), Some("added" | "changed"))
                    && d["after"]["provenance"].as_str() == Some("transcribed")
            })
            .map(|d| names.entity("constraints", uuid(&d["id"]), Some(&d["after"])))
            .collect();
        transcribed.sort();
        let conflicts = dimension::conflicts(doc, &pending);
        // A conflicting constraint's value as the proposal leaves it, so
        // "Make reference" keeps what the proposal set.
        let settle: Vec<dimension::Settle> = conflicts
            .settle
            .iter()
            .map(|s| {
                let after = diff_json
                    .iter()
                    .find(|d| {
                        d["collection"].as_str() == Some("constraints")
                            && uuid(&d["id"]) == Some(s.constraint)
                    })
                    .and_then(|d| {
                        serde_json::from_value::<Length>(d["after"]["kind"]["value"].clone()).ok()
                    });
                dimension::Settle {
                    value: after.unwrap_or(s.value),
                    ..s.clone()
                }
            })
            .collect();

        let mut blocked = Vec::new();
        if !conflicts.lines.is_empty() {
            blocked.push("it conflicts with constraints in the model".to_string());
        }
        if marks
            .iter()
            .any(|m| !m.accepted && m.key.kind.blocks_commit())
        {
            blocked.push("it leaves violations".to_string());
        }
        if !ambiguities.is_empty()
            && array(&result["ambiguities"]).iter().any(|a| {
                matches!(
                    a["kind"].as_str(),
                    Some("referent" | "direction" | "reference_semantics")
                )
            })
        {
            blocked.push("it has an ambiguity to resolve".to_string());
        }

        let mut review = Review {
            echo: pending.echo(),
            diff,
            violations,
            ambiguities,
            alternatives,
            proposed,
            existing,
            consequences,
            demoted,
            transcribed,
            conflicts,
            provisional: result["provisional"] == Value::Bool(true),
            blocked,
            other_ambiguities,
            marks,
            candidates,
            policies,
            settle,
            pending,
        };
        review.mark_chosen();
        review
    }

    /// The commands of the proposal as sent.
    fn commands(&self) -> Vec<Command> {
        match serde_json::from_value::<ProposedAction>(self.pending.action.clone()) {
            Ok(ProposedAction::Commands { commands }) => commands,
            _ => Vec::new(),
        }
    }

    /// Marks the options the proposal's moves already choose.
    fn mark_chosen(&mut self) {
        let mut commands = self.commands();
        let (mut edit, mut absorb) = (None, Vec::new());
        for (e, a) in moves(&mut commands) {
            edit = edit.or(*e);
            absorb.extend(a.iter().copied());
        }
        for c in &mut self.candidates {
            c.chosen = Some(c.choice) == edit;
        }
        for p in &mut self.policies {
            p.chosen = absorb.contains(&p.choice);
        }
    }

    /// This review, the proposal `previous` was proposed again as, with the
    /// options `previous` offered that core no longer lists once one is
    /// chosen: the candidates after a pick, the alternatives after one is
    /// taken. They stay, so the choice can be changed or withdrawn.
    pub fn after(mut self, previous: &Review) -> Review {
        for (mine, old) in [
            (&mut self.candidates, &previous.candidates),
            (&mut self.policies, &previous.policies),
        ] {
            for o in old {
                if !mine.iter().any(|m| m.choice == o.choice) {
                    mine.push(o.clone());
                }
            }
            mine.sort_by_key(|o| o.choice);
        }
        self.mark_chosen();
        self
    }

    /// The user confirmed the echo in the panel.
    pub fn confirm(self) -> Confirmed {
        Confirmed(self.pending)
    }

    /// No ambiguities, no Proposed values, no consequence moves, no
    /// measurement made reference, no transcribed dimension (6.6), and
    /// nothing blocking: what
    /// auto_commit_unambiguous may commit (9.4).
    pub fn unambiguous(&self) -> bool {
        self.asks().is_empty() && self.blocked.is_empty()
    }

    /// The proposal under review, to draw on the plan (T-245). It cannot be
    /// committed from here: only `confirm` and `auto` make a `Confirmed`.
    pub fn proposal(&self) -> &Pending {
        &self.pending
    }

    /// Drops the resolved commands, so the proposal cannot be drawn.
    #[cfg(test)]
    pub fn break_resolved_for_test(&mut self) {
        self.pending.result["resolved"] = Value::Null;
    }

    /// The proposal as the command API returned it.
    #[cfg(test)]
    pub fn result(&self) -> &Value {
        &self.pending.result
    }
}

#[cfg(test)]
mod tests;
