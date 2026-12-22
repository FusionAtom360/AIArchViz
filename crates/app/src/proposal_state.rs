//! The words for the state of an agent's proposal (T-381, spec 8.7, 9.4), as
//! the "Agent proposals" panel shows them under the echo. Core decides
//! everything; this only says it. Stored names are shown as they are.

use archviz_cli::host::PendingProposal;
use archviz_core::{
    AmbiguityKind, DetailItem, Document, HeldQuestion, Note, Uuid, ViolationKind,
    describe_constraint,
    query::{EntityRef, ViolationItem},
};
use serde_json::Value;

/// Why `p` cannot be committed; `None` when it is not blocked.
pub(crate) fn refusal(p: &PendingProposal) -> Option<String> {
    if !p.blocked {
        return None;
    }
    let broken = p.details.iter().any(|d| {
        matches!(
            d,
            DetailItem::Problem(ViolationItem::Violation {
                kind,
                acknowledged: false,
                ..
            }) if kind.blocks_commit()
        )
    });
    let conflict = p
        .details
        .iter()
        .any(|d| matches!(d, DetailItem::Problem(ViolationItem::Conflict { .. })));
    let mut why = Vec::new();
    if broken {
        why.push("it breaks a validity rule");
    }
    if conflict {
        why.push("dimensions or fixed positions conflict");
    }
    // Held questions are among the ambiguities; they are said separately.
    if p.ambiguities.iter().filter(|a| a.blocks_commit).count() > p.holds.len() {
        why.push("a question is not answered");
    }
    if why.is_empty() && !p.holds.is_empty() {
        return Some(if p.holds.iter().any(|q| q.open) {
            "Cannot commit: answer the question in the Assistant tab first.".to_string()
        } else {
            "Cannot commit: it was proposed before your answer. Discard it and ask again."
                .to_string()
        });
    }
    Some(format!(
        "Cannot commit: {}. Discard it and ask for a different change.",
        why.join("; ")
    ))
}

/// The button that says a question does not apply.
pub(crate) const DISMISS: &str = "Not a question";

/// The question that holds a proposal, as asked of the user.
pub(crate) fn ask(q: &HeldQuestion) -> &'static str {
    match q.kind {
        AmbiguityKind::Direction => "Which direction did you mean?",
        _ => "Which one did you mean?",
    }
}

/// The lines under the echo: what is open, what is wrong, what is flagged and
/// what else changes. `doc` names the constraints of a conflict; it is called
/// only when there is one.
pub(crate) fn lines(p: &PendingProposal, doc: impl FnOnce() -> Document) -> Vec<String> {
    let mut out = Vec::new();
    if p.provisional {
        out.push("Provisional: the model would still hold Proposed values.".to_string());
    }
    for a in &p.ambiguities {
        out.push(question(a.kind).to_string());
    }
    let conflicts = p
        .details
        .iter()
        .any(|d| matches!(d, DetailItem::Problem(ViolationItem::Conflict { .. })));
    let doc = conflicts.then(doc);
    let constraint = |id: Uuid| {
        doc.as_ref()
            .and_then(|d| Some(describe_constraint(d, &d.constraints.get(&id)?.kind)))
            .unwrap_or_else(|| "a dimension this proposal adds".to_string())
    };
    let mut also = Vec::new();
    for item in p.details.iter() {
        match item {
            DetailItem::Problem(item) => out.push(problem_line(item, &constraint)),
            DetailItem::Note(Note::Candidate {
                ambiguity,
                name,
                dimensions,
                dimensions_omitted,
                ..
            }) => {
                let lead = if *ambiguity == AmbiguityKind::PolicyChoice {
                    "Alternative"
                } else {
                    "Choice"
                };
                out.push(format!("{lead}: {}", name.untrusted));
                for d in dimensions {
                    let from = d.from.as_ref().map(|f| format!("{f} to "));
                    out.push(format!(
                        "  {}: {}{}",
                        d.what.untrusted,
                        from.unwrap_or_default(),
                        d.to
                    ));
                }
                if *dimensions_omitted > 0 {
                    out.push(format!("  and {dimensions_omitted} more dimensions"));
                }
            }
            DetailItem::Note(Note::ProposedValue {
                collection,
                entity: of,
                path,
            }) => {
                let who = of.as_ref().map_or_else(|| collection.clone(), entity);
                out.push(format!("Proposed value: {who} {}", path.untrusted));
            }
            DetailItem::Note(Note::ExistingConditionEdit {
                entity: of,
                baseline,
                baseline_omitted,
                ..
            }) => {
                let values: Vec<String> = baseline
                    .iter()
                    .map(|b| match &b.was {
                        Some(was) => format!("{} was {}", b.path.untrusted, value(was)),
                        None => b.path.untrusted.clone(),
                    })
                    .collect();
                let mut line = format!(
                    "Changes an existing condition: {}: {}",
                    entity(of),
                    values.join(", ")
                );
                if *baseline_omitted > 0 {
                    line = format!("{line} and {baseline_omitted} more");
                }
                out.push(line);
            }
            DetailItem::Note(Note::Consequence { entity: of, name }) => {
                also.push(
                    name.as_ref()
                        .map_or_else(|| entity(of), |n| n.untrusted.clone()),
                );
            }
        }
    }
    if !also.is_empty() {
        out.push(format!("Also changes: {}", also.join(", ")));
    }
    out
}

/// One violation or conflict as a line; `constraint` names a constraint of a
/// conflict.
pub(crate) fn problem_line(item: &ViolationItem, constraint: &dyn Fn(Uuid) -> String) -> String {
    match item {
        ViolationItem::Violation {
            kind,
            entities,
            entities_omitted,
            problems,
            acknowledged,
        } => {
            let mut line = format!("Violation: {}", words(kind));
            let who: Vec<String> = entities.iter().map(entity).collect();
            if !who.is_empty() {
                line = format!("{line}: {}", who.join(", "));
            }
            if *entities_omitted > 0 {
                line = format!("{line} and {entities_omitted} more");
            }
            let what: Vec<String> = problems.iter().map(problem).collect();
            if !what.is_empty() {
                line = format!("{line} ({})", what.join("; "));
            }
            if *acknowledged {
                line.push_str(" (acknowledged)");
            }
            line
        }
        ViolationItem::Conflict {
            constraint: first,
            with,
            with_omitted,
            residual,
        } => {
            let mut named = vec![constraint(*first)];
            named.extend(with.iter().map(|id| constraint(*id)));
            let mut line = format!("Conflict: {}", named.join("; "));
            if *with_omitted > 0 {
                line = format!("{line} and {with_omitted} more");
            }
            if let Some(residual) = residual {
                line = format!("{line} (off by {residual})");
            }
            line
        }
    }
}

/// What an ambiguity of this kind asks.
fn question(kind: AmbiguityKind) -> &'static str {
    match kind {
        AmbiguityKind::Referent => "Open question: which object is meant.",
        AmbiguityKind::Direction => "Open question: which direction is meant.",
        AmbiguityKind::Magnitude => "The amount is a Proposed value.",
        AmbiguityKind::ReferenceSemantics => "Open question: which dimension changes.",
        AmbiguityKind::PolicyChoice => {
            "This can be done another way; confirming takes the echo above."
        }
    }
}

fn entity(r: &EntityRef) -> String {
    r.label.clone().unwrap_or_else(|| "unlabelled".to_string())
}

/// A serialized code such as `wall_overlap` as words.
fn words(code: &ViolationKind) -> String {
    serde_json::to_value(code)
        .ok()
        .as_ref()
        .map(value)
        .unwrap_or_default()
        .replace('_', " ")
}

/// A value without JSON punctuation; stored strings arrive as `untrusted`.
fn value(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Array(items) => items.iter().map(value).collect::<Vec<_>>().join(", "),
        Value::Object(fields) => match fields.get("untrusted") {
            Some(s) => value(s),
            None => v.to_string(),
        },
        other => other.to_string(),
    }
}

/// One problem of a violation: its code, then its measures.
fn problem(p: &Value) -> String {
    let Value::Object(fields) = p else {
        return value(p);
    };
    fields
        .iter()
        .map(|(key, v)| {
            let text = value(v).replace('_', " ");
            match key.as_str() {
                "problem" => text,
                _ => format!("{} {text}", key.replace('_', " ")),
            }
        })
        .collect::<Vec<_>>()
        .join(", ")
}
