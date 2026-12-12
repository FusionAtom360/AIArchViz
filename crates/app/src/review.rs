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
    ViolationKey, describe_constraint, format_length,
};
use serde_json::Value;

use crate::dimension::{self, ConflictReport};
use crate::dimension_layout::from_origin;
use crate::preview;
use crate::session::Pending;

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

pub(crate) fn array(v: &Value) -> &[Value] {
    v.as_array().map_or(&[], Vec::as_slice)
}

pub(crate) fn uuid(v: &Value) -> Option<Uuid> {
    serde_json::from_value(v.clone()).ok()
}

/// A JSON value in words: strings as they are, anything else compact.
pub(crate) fn text(v: Option<&Value>) -> String {
    match v {
        None | Some(Value::Null) => "none".to_string(),
        Some(Value::String(s)) => s.clone(),
        Some(other) => other.to_string(),
    }
}

/// "layer_sets" reads as "layer set".
pub(crate) fn singular(collection: &str) -> String {
    collection
        .strip_suffix('s')
        .unwrap_or(collection)
        .replace('_', " ")
}

/// Names entities: a label ("wall W-001"), an opening by its host ("door in
/// W-005"), a node by its position, a constraint in the echo's words, and
/// anything else by its collection and the start of its id.
pub(crate) struct Names<'a> {
    doc: &'a Document,
    names: BTreeMap<Uuid, String>,
}

/// The name of `entity` of `collection`, from its JSON.
fn own_name(collection: &str, entity: &Value) -> Option<String> {
    if let Some(label) = entity["label"].as_str().or(entity["name"].as_str()) {
        return Some(format!("{} {label}", singular(collection)));
    }
    if collection == "nodes" {
        let at = |axis: &str| serde_json::from_value::<Length>(entity[axis].clone()).ok();
        return Some(format!(
            "node at ({}, {})",
            format_length(at("x")?),
            format_length(at("y")?)
        ));
    }
    None
}

impl<'a> Names<'a> {
    pub(crate) fn new(doc: &'a Document, diff: &[Value]) -> Names<'a> {
        let mut names = BTreeMap::new();
        let mut openings = Vec::new();
        if let Ok(Value::Object(fields)) = serde_json::to_value(doc) {
            for (collection, entities) in fields {
                let Value::Object(entities) = entities else {
                    continue;
                };
                for (id, entity) in entities {
                    let Some(id) = uuid(&Value::String(id)) else {
                        continue;
                    };
                    if collection == "openings" {
                        openings.push((id, entity));
                    } else if let Some(name) = own_name(&collection, &entity) {
                        names.insert(id, name);
                    }
                }
            }
        }
        // Entities the proposal adds are named as they are after it.
        for entry in diff {
            let collection = entry["collection"].as_str().unwrap_or_default();
            if let Some(id) = uuid(&entry["id"])
                && !names.contains_key(&id)
            {
                if collection == "openings" {
                    openings.push((id, entry["after"].clone()));
                } else if let Some(name) = own_name(collection, &entry["after"]) {
                    names.insert(id, name);
                }
            }
        }
        for (id, opening) in openings {
            let kind = opening["kind"].as_str().unwrap_or("opening");
            let host = uuid(&opening["host"])
                .and_then(|h| names.get(&h))
                .map_or_else(String::new, |h| {
                    format!(" in {}", h.trim_start_matches("wall "))
                });
            names.insert(id, format!("{}{host}", words(kind).to_lowercase()));
        }
        Names { doc, names }
    }

    /// An entity of `collection`, with `value` its before or after JSON.
    fn entity(&self, collection: &str, id: Option<Uuid>, value: Option<&Value>) -> String {
        let kind = singular(collection);
        let Some(id) = id else {
            return kind;
        };
        self.known(collection, id, value)
            .unwrap_or_else(|| format!("{kind} {}", short(id)))
    }

    /// The label, name or description of an entity, if it has one.
    pub(crate) fn known(
        &self,
        collection: &str,
        id: Uuid,
        value: Option<&Value>,
    ) -> Option<String> {
        if let Some(name) = self.names.get(&id) {
            return Some(name.clone());
        }
        if collection == "constraints"
            && let Some(c) = value
                .cloned()
                .and_then(|v| serde_json::from_value::<Constraint>(v).ok())
        {
            return Some(describe_constraint(self.doc, &c.kind));
        }
        None
    }

    /// Any id: a named entity, a constraint of the document, or the id.
    fn id(&self, id: Uuid) -> String {
        if let Some(name) = self.names.get(&id) {
            return name.clone();
        }
        if let Some(c) = self.doc.constraints.get(&id) {
            return describe_constraint(self.doc, &c.kind);
        }
        short(id)
    }

    /// A violation's detail in words, every length in feet-inches.
    fn detail(&self, key: Option<&str>, v: &Value) -> String {
        const LENGTHS: [&str; 9] = [
            "length",
            "offset",
            "dx",
            "dy",
            "required",
            "clearance",
            "by",
            "stated",
            "derived",
        ];
        match v {
            Value::Null => String::new(),
            Value::String(s) => match uuid(v) {
                Some(id) => self.id(id),
                None => s.replace('_', " "),
            },
            Value::Number(n) if key.is_some_and(|k| LENGTHS.contains(&k)) => n
                .as_i64()
                .map(|nm| format_length(Length::from_nanometers(nm)))
                .unwrap_or_else(|| n.to_string()),
            Value::Array(items) => items
                .iter()
                .map(|i| self.detail(key, i))
                .collect::<Vec<_>>()
                .join("; "),
            Value::Object(fields) => fields
                .iter()
                .map(|(k, v)| {
                    let inner = self.detail(Some(k), v);
                    let k = k.replace('_', " ");
                    if inner.is_empty() {
                        k
                    } else {
                        format!("{k} {inner}")
                    }
                })
                .collect::<Vec<_>>()
                .join(", "),
            other => other.to_string(),
        }
    }

    /// An ExistingConditionEdit flag in words: the element (a node by its
    /// position and the existing walls it ends), then each changed value as
    /// `<path>: <baseline> -> <after>` in display units (6.7).
    fn existing(&self, flag: &Value, diff: &[Value]) -> Vec<String> {
        let collection = flag["collection"].as_str().unwrap_or_default();
        let id = uuid(&flag["id"]);
        let mut name = self.entity(collection, id, None);
        if collection == "nodes" {
            let ends: Vec<String> = self
                .doc
                .walls
                .iter()
                .filter(|(_, w)| Some(w.node_a) == id || Some(w.node_b) == id)
                .map(|(_, w)| w.label.to_string())
                .collect();
            if !ends.is_empty() {
                name.push_str(&format!(", end of {}", ends.join(", ")));
            }
        }
        let entry = diff
            .iter()
            .find(|d| d["collection"].as_str() == Some(collection) && uuid(&d["id"]) == id);
        let mut lines = vec![name];
        for b in array(&flag["baseline"]) {
            let path = b["path"].as_str().unwrap_or_default();
            let after = entry.and_then(|d| d["after_display"].pointer(path));
            lines.push(format!(
                "  {path}: {} -> {}",
                text(b.get("display")),
                text(after)
            ));
        }
        lines
    }

    /// The dimension a move edit changes (`DimensionTarget`).
    fn target(&self, target: &Value) -> String {
        let of = |field: &str| uuid(&target[field]).map(|id| self.id(id));
        let axis = target["axis"].as_str().unwrap_or("?").to_uppercase();
        match target["kind"].as_str() {
            Some("constraint") => of("constraint").unwrap_or_default(),
            Some("opening_offset") => {
                format!("the offset of {}", of("opening").unwrap_or_default())
            }
            Some("occurrence_offset") => {
                format!("the offset of {}", of("occurrence").unwrap_or_default())
            }
            Some("node_coordinate") => format!("{} {axis}", of("node").unwrap_or_default()),
            Some("occurrence_coordinate") => {
                format!("{} {axis}", of("occurrence").unwrap_or_default())
            }
            _ => target.to_string(),
        }
    }

    /// One candidate of an ambiguity: the dimension, what it is set to and
    /// what moves.
    fn candidate(&self, c: &Value, default: Option<Uuid>) -> String {
        let choice = uuid(&c["choice"]).map(|id| (id, self.id(id)));
        let mut line = choice.as_ref().map_or_else(String::new, |(_, n)| n.clone());
        let edits: Vec<String> = array(&c["edits"])
            .iter()
            .map(|e| {
                let value = serde_json::from_value::<Length>(e["value"].clone())
                    .map(format_length)
                    .unwrap_or_else(|_| e["value"].to_string());
                format!("{} to {value}", self.target(&e["target"]))
            })
            .collect();
        if !edits.is_empty() {
            line.push_str(&format!(": set {}", edits.join(", ")));
        }
        let moved: Vec<String> = array(&c["moved"])
            .iter()
            .filter_map(uuid)
            .map(|id| self.id(id))
            .collect();
        if !moved.is_empty() {
            line.push_str(&format!("; moves {}", moved.join(", ")));
        }
        if choice.is_some_and(|(id, _)| Some(id) == default) {
            line.push_str(" (default)");
        }
        line
    }
}

/// One line per measurement `pending` demotes (7.5), sorted: both dimensions
/// as the echo names them, then the values and the residual as core reports
/// them. `doc` is the document the proposal was made against.
fn demotions(doc: &Document, pending: &Pending, names: &Names) -> Vec<String> {
    // A dimension the proposal adds, and what it stands on, is in the
    // document the proposal makes.
    let after = preview::document_after(doc, pending).unwrap_or_else(|_| doc.clone());
    let kind = |id: Uuid| after.constraints.get(&id).map(|c| &c.kind);
    // A dimension with its own value; anything else by its name.
    let dimension = |id: Uuid, value: Option<Length>| match kind(id) {
        Some(k) => {
            let value = value.map_or_else(String::new, |v| {
                let v = match k {
                    ConstraintKind::Fixed { axis, .. } => from_origin(&after, *axis, v),
                    _ => v,
                };
                format!(" ({})", format_length(v))
            });
            format!("{}{value}", describe_constraint(&after, k))
        }
        None => names.id(id),
    };
    let report = &pending.result["constraint_status"];
    let length = |id: Uuid, field: &str| {
        serde_json::from_value::<Length>(report[id.to_string()][field].clone()).ok()
    };
    let mut lines: Vec<String> = report
        .as_object()
        .into_iter()
        .flatten()
        .filter(|(_, r)| r["outcome"] == "demoted")
        .filter_map(|(id, r)| uuid(&Value::String(id.clone())).map(|id| (id, r)))
        .map(|(id, r)| {
            let with: Vec<String> = array(&r["with"])
                .iter()
                .filter_map(uuid)
                .map(|other| dimension(other, length(other, "value")))
                .collect();
            let with = if with.is_empty() {
                "what the walls' layers give".to_string()
            } else {
                with.join(" and ")
            };
            let values = kind(id)
                .and_then(|k| {
                    dimension::residual_text(
                        &after,
                        k,
                        length(id, "value"),
                        length(id, "computed"),
                        length(id, "residual"),
                    )
                })
                .map_or_else(String::new, |v| format!(": {v}"));
            let this = dimension(id, length(id, "value"));
            format!("{this} disagrees with {with}{values}. It becomes a reference.")
        })
        .collect();
    lines.sort();
    lines
}

fn short(id: Uuid) -> String {
    id.to_string().chars().take(8).collect()
}

/// "reference_semantics" reads as "Reference semantics".
pub(crate) fn words(snake: &str) -> String {
    let spaced = snake.replace('_', " ");
    let mut chars = spaced.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => spaced,
    }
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
                let line = format!("{kind}: {}{detail}{ack}", of.join(", "));
                if let Ok(key) = serde_json::from_value::<ViolationKey>(v["key"].clone()) {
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
        if array(&result["violations"])
            .iter()
            .any(|v| v["acknowledged"] != Value::Bool(true))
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

    /// The commands of this proposal with `choice` made, to propose again
    /// (Q-86 (2)). `ids` gives the command id and idempotency key of a
    /// command this adds. A pick or an absorb is set on every move of the
    /// proposal (the app's proposals hold one).
    pub fn rechosen(
        &self,
        choice: &Choice,
        mut ids: impl FnMut() -> (Uuid, Uuid),
    ) -> Result<Vec<Command>, String> {
        let mut commands = self.commands();
        match choice {
            Choice::Accept { key, on } => {
                let at = commands.iter().position(
                    |c| matches!(&c.action, Action::AcknowledgeViolations(a) if a.acknowledged),
                );
                match at {
                    Some(i) => {
                        if let Action::AcknowledgeViolations(a) = &mut commands[i].action {
                            a.keys.retain(|k| k != key);
                            if *on {
                                a.keys.push(key.clone());
                                a.keys.sort();
                            }
                            if a.keys.is_empty() {
                                commands.remove(i);
                            }
                        }
                    }
                    None if *on => {
                        let (id, idempotency_key) = ids();
                        commands.push(Command {
                            id,
                            idempotency_key,
                            action: Action::AcknowledgeViolations(AcknowledgeViolations {
                                keys: vec![key.clone()],
                                acknowledged: true,
                            }),
                        });
                    }
                    None => {}
                }
            }
            Choice::Pick { edit } => {
                for (e, _) in moves(&mut commands) {
                    *e = Some(*edit);
                }
            }
            Choice::Absorb { choice, on } => {
                for (_, a) in moves(&mut commands) {
                    a.retain(|c| c != choice);
                    if *on {
                        a.push(*choice);
                    }
                }
            }
            Choice::MakeReference { constraint } => {
                let s = self
                    .settle
                    .iter()
                    .find(|s| s.constraint == *constraint)
                    .ok_or("that constraint has no value to keep")?;
                let (id, idempotency_key) = ids();
                commands.push(Command {
                    id,
                    idempotency_key,
                    action: Action::SetConstraintValue(SetConstraintValue {
                        target: DimensionTarget::Constraint {
                            constraint: *constraint,
                        },
                        value: s.value,
                        status: Some(ConstraintStatus::Reference),
                        source: None,
                    }),
                });
            }
        }
        Ok(commands)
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

    /// Why auto_commit_unambiguous does not commit this proposal, each
    /// reason in a few words; empty when it may.
    pub fn asks(&self) -> Vec<String> {
        let result = &self.pending.result;
        let mut out = Vec::new();
        let mut count = |n: usize, one: &str, many: &str| {
            if n > 0 {
                out.push(format!("{n} {}", if n == 1 { one } else { many }));
            }
        };
        let (policy, other): (Vec<&Value>, Vec<&Value>) = array(&result["ambiguities"])
            .iter()
            .partition(|a| a["kind"] == "policy_choice");
        count(other.len(), "ambiguity", "ambiguities");
        count(
            policy.len(),
            "choice of alternatives",
            "choices of alternatives",
        );
        count(self.proposed.len(), "Proposed value", "Proposed values");
        let consequences = array(&result["consequences"]);
        let removed = consequences
            .iter()
            .filter(|id| {
                array(&result["diff"])
                    .iter()
                    .any(|d| d["id"] == **id && d["change"] == "removed")
            })
            .count();
        count(
            consequences.len() - removed,
            "other element moves",
            "other elements move",
        );
        count(
            removed,
            "other element is removed",
            "other elements are removed",
        );
        count(
            self.demoted.len(),
            "measurement made reference",
            "measurements made reference",
        );
        count(
            self.transcribed.len(),
            "transcribed dimension",
            "transcribed dimensions",
        );
        count(self.conflicts.lines.len(), "conflict", "conflicts");
        let violations = array(&result["violations"])
            .iter()
            .filter(|v| v["acknowledged"] != Value::Bool(true))
            .count();
        count(
            violations,
            "violation not accepted",
            "violations not accepted",
        );
        out
    }

    /// A commit without review, only when the user's level allows it: at
    /// `Unambiguous` for an unambiguous proposal, at `AllButBlocked` for any
    /// that is not blocked. A blocked proposal never (DEC-42).
    pub fn auto(&self, settings: &Settings) -> Option<Confirmed> {
        let allowed = match settings.auto_commit {
            AutoCommit::Off => false,
            AutoCommit::Unambiguous => self.unambiguous(),
            AutoCommit::AllButBlocked => self.blocked.is_empty(),
        };
        allowed.then(|| Confirmed(self.pending.clone()))
    }

    /// The entities behind `proposed` and `consequences`, sorted, so the
    /// plan can mark what a commit without review left as Proposed (DEC-42).
    pub fn auto_entities(&self) -> Vec<Uuid> {
        let result = &self.pending.result;
        let proposed = array(&result["flags"])
            .iter()
            .filter_map(|f| uuid(&f["proposed_value"]["id"]));
        let moved = array(&result["consequences"]).iter().filter_map(uuid);
        proposed
            .chain(moved)
            .collect::<std::collections::BTreeSet<_>>()
            .into_iter()
            .collect()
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
mod tests {
    use super::{AutoCommit, Review, Settings};
    use crate::session::Pending;
    use serde_json::json;

    fn review(result: serde_json::Value) -> Review {
        Review::new(
            &crate::draw::tests::empty_project("review").1,
            Pending {
                action: json!({"kind": "commands", "commands": []}),
                result,
            },
        )
    }

    #[test]
    fn auto_commit_unambiguous_is_off_by_default() {
        assert_eq!(Settings::default().auto_commit, AutoCommit::Off);
        let plain = review(json!({"echo": ["Create node"]}));
        assert!(plain.unambiguous());
        assert!(plain.auto(&Settings::default()).is_none());
        let on = Settings {
            auto_commit: AutoCommit::Unambiguous,
        };
        assert!(plain.auto(&on).is_some());
    }

    /// T-322 Done when: at each level a table covers an unambiguous, a
    /// Proposed, a consequence-move and a blocked proposal; no level lets a
    /// blocked one commit.
    #[test]
    fn each_level_commits_what_it_allows_and_never_a_blocked_proposal() {
        let a = "00000000-0000-4000-8000-00000000000a";
        let unambiguous = json!({"echo": ["Create node"]});
        let proposed = json!({"flags": [
            {"proposed_value": {"collection": "walls", "id": a, "path": "/x"}}]});
        let consequence = json!({"consequences": [a]});
        let blocked = json!({"ambiguities": [
            {"kind": "referent", "default": null, "candidates": []}]});
        let table = [
            (unambiguous, [false, true, true]),
            (proposed, [false, false, true]),
            (consequence, [false, false, true]),
            (blocked, [false, false, false]),
        ];
        for (case, expected) in table {
            let r = review(case.clone());
            for (level, expect) in AutoCommit::ALL.into_iter().zip(expected) {
                let got = r.auto(&Settings { auto_commit: level }).is_some();
                assert_eq!(got, expect, "{case} at {level:?}");
            }
        }
    }

    /// Each thing that blocks does so at the top level too.
    #[test]
    fn nothing_blocked_commits_even_at_all_but_blocked() {
        let a = "00000000-0000-4000-8000-00000000000a";
        let top = Settings {
            auto_commit: AutoCommit::AllButBlocked,
        };
        let cases = [
            json!({"ambiguities": [{"kind": "referent", "default": null, "candidates": []}]}),
            json!({"ambiguities": [{"kind": "direction", "default": null, "candidates": []}]}),
            json!({"ambiguities": [{"kind": "reference_semantics", "default": null, "candidates": []}]}),
            json!({"violations": [{"key": {"kind": "wall_length", "entities": [a]},
                                   "detail": null, "acknowledged": false}]}),
        ];
        for case in cases {
            let r = review(case.clone());
            assert!(!r.blocked.is_empty(), "{case}");
            assert!(r.auto(&top).is_none(), "{case}");
        }
        // A policy choice and a Magnitude are not blocks (9.2).
        for kind in ["policy_choice", "magnitude"] {
            let r =
                review(json!({"ambiguities": [{"kind": kind, "default": null, "candidates": []}]}));
            assert!(r.auto(&top).is_some(), "{kind}");
        }
    }

    #[test]
    fn every_section_is_shown() {
        let a = "00000000-0000-4000-8000-00000000000a";
        let b = "00000000-0000-4000-8000-00000000000b";
        let r = review(json!({
            "echo": ["Move W-001 left face 1'-0\" toward +X"],
            "diff": [
                {"collection": "walls", "id": a, "change": "changed",
                 "before": {"label": "W-001"}, "after": {"label": "W-001"},
                 "before_display": {"left_extent": {"value": "0'-3\""}},
                 "after_display": {"left_extent": {"value": "0'-4\""}},
                 "changed_paths": ["/left_extent/value"]},
                {"collection": "layer_sets", "id": b, "change": "added",
                 "after": {"layers": []}, "changed_paths": []}
            ],
            "violations": [{"key": {"kind": "wall_overlap", "entities": [a]},
                            "detail": "overlap", "acknowledged": false}],
            "ambiguities": [
                {"kind": "reference_semantics", "default": null,
                 "candidates": [{"choice": a, "edits": [
                     {"target": {"kind": "constraint", "constraint": b}, "value": 304_800_000}],
                     "moved": []}]},
                {"kind": "policy_choice", "default": a,
                 "candidates": [{"choice": a, "edits": [], "moved": [a]}]}
            ],
            "flags": [
                {"proposed_value": {"collection": "walls", "id": a, "path": "/left_extent"}},
                {"existing_condition_edit": {"collection": "walls", "id": a, "baseline": [
                    {"path": "/left_extent/value", "value": 50_800_000, "display": "0'-2\""}]}}
            ],
            "consequences": [a],
            "conflicts": [],
            "provisional": true
        }));
        assert_eq!(r.echo, ["Move W-001 left face 1'-0\" toward +X"]);
        assert_eq!(
            r.diff,
            [
                "Changed wall W-001",
                "  /left_extent/value: 0'-3\" -> 0'-4\"",
                "Added layer set 00000000",
            ]
        );
        assert_eq!(r.violations, ["Wall overlap: wall W-001 (overlap)"]);
        assert_eq!(
            r.ambiguities,
            [
                "Reference semantics: which one?",
                "  wall W-001: set 00000000 to 1'-0\""
            ]
        );
        assert_eq!(r.alternatives, ["wall W-001; moves wall W-001 (default)"]);
        assert_eq!(r.proposed, ["wall W-001 /left_extent"]);
        assert_eq!(
            r.existing,
            ["wall W-001", "  /left_extent/value: 0'-2\" -> 0'-4\""]
        );
        assert_eq!(r.consequences, ["wall W-001"]);
        assert!(r.provisional);
        assert_eq!(
            r.blocked,
            ["it leaves violations", "it has an ambiguity to resolve"]
        );
        assert!(!r.unambiguous());
        let on = Settings {
            auto_commit: AutoCommit::AllButBlocked,
        };
        assert!(r.auto(&on).is_none(), "blocked");
    }

    /// Each thing that rules out auto-commit does so on its own.
    #[test]
    fn auto_commit_needs_no_ambiguity_proposed_value_or_consequence() {
        let on = Settings {
            auto_commit: AutoCommit::Unambiguous,
        };
        let a = "00000000-0000-4000-8000-00000000000a";
        let cases = [
            json!({"ambiguities": [{"kind": "magnitude", "default": null, "candidates": []}]}),
            json!({"ambiguities": [{"kind": "policy_choice", "default": null, "candidates": []}]}),
            json!({"flags": [{"proposed_value": {"collection": "walls", "id": a, "path": "/x"}}]}),
            json!({"consequences": [a]}),
            json!({"violations": [{"key": {"kind": "wall_length", "entities": [a]},
                                   "detail": null, "acknowledged": false}]}),
        ];
        for case in cases {
            let r = review(case.clone());
            assert!(!r.unambiguous(), "{case}");
            assert!(r.auto(&on).is_none(), "{case}");
        }
        // An acknowledged violation and an existing-condition edit do not.
        let r = review(json!({
            "violations": [{"key": {"kind": "wall_length", "entities": [a]},
                            "detail": null, "acknowledged": true}],
            "flags": [{"existing_condition_edit": {"collection": "walls", "id": a, "baseline": []}}]
        }));
        assert!(r.unambiguous());
    }

    /// Done when: no commit path bypasses this panel except the explicit
    /// auto_commit_unambiguous setting, off by default, and Undo and Redo,
    /// which restore an exact earlier state without review (T-212, Q-86
    /// (3)(a)) and are requested in `Session::step` only. `Session::commit`
    /// takes a `Confirmed`, whose field is private to this module, so the
    /// compiler rejects any other path; this test checks the app's sources
    /// keep it that way.
    #[test]
    fn no_commit_path_bypasses_the_review_panel() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut sources = Vec::new();
        for entry in std::fs::read_dir(&dir).unwrap_or_else(|e| panic!("{e}")) {
            let path = entry.unwrap_or_else(|e| panic!("{e}")).path();
            let name = path
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_default();
            let code = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{e}"));
            // Only the part outside test modules ships.
            let code = code.split("#[cfg(test)]").next().unwrap_or("").to_string();
            sources.push((name, code));
        }
        assert!(sources.len() > 5, "read the app's sources");
        for (name, code) in &sources {
            // The command API's commit is requested in one place only.
            let requests = code.matches("request(\"commit\"").count();
            let expected = usize::from(name == "session.rs");
            assert_eq!(requests, expected, "{name} requests a commit");
            // Only this module makes a Confirmed.
            if name != "review.rs" {
                assert!(!code.contains("Confirmed("), "{name} makes a Confirmed");
            }
            // Nothing turns the setting on but the user's choice in the
            // selector (review_ui.rs), which stores it; nothing else
            // stores a level or names a level as a value to set.
            for level in ["Unambiguous", "AllButBlocked"] {
                for text in [
                    format!("auto_commit = AutoCommit::{level}"),
                    format!("auto_commit: AutoCommit::{level}"),
                    format!("set_auto_commit(AutoCommit::{level})"),
                ] {
                    assert!(!code.contains(&text), "{name} turns auto-commit on");
                }
            }
            let stores = code.matches(".set_auto_commit(").count();
            let may_store = usize::from(name == "session.rs" || name == "review_ui.rs");
            assert_eq!(stores, may_store, "{name} stores a level");
            // No other command API route that commits; undo and redo
            // only from `Session::step`.
            assert!(!code.contains("\"apply\""), "{name} sends apply");
            for sub in ["\"undo\"", "\"redo\""] {
                assert_eq!(code.matches(sub).count(), expected, "{name} names {sub}");
            }
        }
        let session = &sources
            .iter()
            .find(|(n, _)| n == "session.rs")
            .unwrap_or_else(|| panic!("session.rs"))
            .1;
        assert!(
            session.contains("pub fn commit(&self, confirmed: &Confirmed)"),
            "Session::commit takes a Confirmed"
        );
        let review = &sources
            .iter()
            .find(|(n, _)| n == "review.rs")
            .unwrap_or_else(|| panic!("review.rs"))
            .1;
        assert_eq!(
            review.matches("Confirmed(self.pending").count(),
            2,
            "made by confirm and by auto only"
        );
    }
}
