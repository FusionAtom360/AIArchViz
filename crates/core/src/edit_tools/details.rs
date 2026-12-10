//! What is behind a proposal's counts (spec 8.3, 8.7, 9.8; T-380): one list
//! of candidates, violations, conflicts, flags and consequences, in that
//! order. Each item is small enough for a result by itself, so the list can
//! always be paged.

use std::collections::BTreeMap;

use serde::Serialize;
use serde_json::Value;

use crate::identity::Uuid;
use crate::length::Length;
use crate::proposal::{AmbiguityKind, Context, Flag, Proposal};
use crate::query::{
    EntityRef, MAX_TEXT_BYTES, QueryError, Untrusted, ViolationItem, entity_ref, size_of,
    violation_items,
};
use crate::units::format_length;

/// Dimensions one candidate lists; the rest are counted.
const MAX_DIMENSIONS: usize = 12;

/// Changed values one existing-condition flag lists; the rest are counted.
const MAX_BASELINE: usize = 8;

/// One dimension a choice would set.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct DimensionResult {
    /// The dimension in the echo's words. It quotes stored names (9.6).
    pub what: Untrusted,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub from: Option<String>,
    pub to: String,
}

/// One changed value of an existing condition, as it was in the baseline.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct BaselineResult {
    /// The JSON pointer within the entity; its keys can be stored text.
    pub path: Untrusted,
    /// Absent when the path did not exist or the value is too large.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub was: Option<Value>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Note {
    /// One way to answer an ambiguity: pass `id` as `edit`
    /// (reference_semantics) or in `absorb` (policy_choice).
    Candidate {
        /// Its index in the result's `ambiguities`.
        index: u32,
        ambiguity: AmbiguityKind,
        id: Uuid,
        name: Untrusted,
        #[serde(skip_serializing_if = "Vec::is_empty")]
        dimensions: Vec<DimensionResult>,
        #[serde(skip_serializing_if = "is_zero")]
        dimensions_omitted: u32,
    },
    ProposedValue {
        collection: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        entity: Option<EntityRef>,
        path: Untrusted,
    },
    ExistingConditionEdit {
        collection: String,
        entity: EntityRef,
        baseline: Vec<BaselineResult>,
        #[serde(skip_serializing_if = "is_zero")]
        baseline_omitted: u32,
    },
    /// An entity that changes because of the move or deletion (8.7).
    Consequence {
        entity: EntityRef,
        /// For an entity without a label.
        #[serde(skip_serializing_if = "Option::is_none")]
        name: Option<Untrusted>,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(untagged)]
pub enum DetailItem {
    /// A violation or conflict, as list_violations shows it.
    Problem(ViolationItem),
    Note(Note),
}

fn is_zero(n: &u32) -> bool {
    *n == 0
}

fn count(n: usize) -> u32 {
    u32::try_from(n).unwrap_or(u32::MAX)
}

/// A baseline value with its stored strings marked. `raw` is the same value
/// in nanometers: where it is a number and `shown` a string, that string is a
/// length the System wrote.
fn marked(raw: Option<&Value>, shown: &Value) -> Result<Value, QueryError> {
    Ok(match shown {
        Value::String(s) if raw.is_some_and(Value::is_number) => Value::String(s.clone()),
        Value::String(s) => {
            serde_json::to_value(Untrusted::new(s)).map_err(|e| QueryError::Json(e.to_string()))?
        }
        Value::Array(items) => Value::Array(
            items
                .iter()
                .enumerate()
                .map(|(i, v)| marked(raw.and_then(|r| r.get(i)), v))
                .collect::<Result<_, _>>()?,
        ),
        // A map's keys can be stored text too, so it is not carried.
        Value::Object(_) => Value::Null,
        other => other.clone(),
    })
}

/// The details of `proposal`, which was made with `context` on `base`.
pub(super) fn details(
    base: &crate::document::Document,
    proposal: &Proposal,
    context: &Context,
) -> Result<Vec<DetailItem>, QueryError> {
    let after = &context.after;
    // A removed entity has its label only in the document before.
    let named = |id: Uuid| {
        let mut r = entity_ref(after, id);
        if r.label.is_none() {
            r.label = entity_ref(base, id).label;
        }
        r
    };
    let mut out = Vec::new();

    for (index, (ambiguity, picks)) in proposal.ambiguities.iter().zip(&context.picks).enumerate() {
        for pick in picks {
            let dimensions = pick
                .dimensions
                .iter()
                .take(MAX_DIMENSIONS)
                .map(
                    |(what, from, to): &(String, Option<Length>, Length)| DimensionResult {
                        what: Untrusted::new(what),
                        from: from.map(format_length),
                        to: format_length(*to),
                    },
                )
                .collect();
            out.push(DetailItem::Note(Note::Candidate {
                index: count(index),
                ambiguity: ambiguity.kind,
                id: pick.choice,
                name: Untrusted::new(&pick.name),
                dimensions,
                dimensions_omitted: count(pick.dimensions.len().saturating_sub(MAX_DIMENSIONS)),
            }));
        }
    }

    out.extend(
        violation_items(after, &proposal.violations, &proposal.conflicts)?
            .into_iter()
            .map(DetailItem::Problem),
    );

    for flag in &proposal.flags {
        out.push(DetailItem::Note(match flag {
            Flag::ProposedValue {
                collection,
                id,
                path,
            } => Note::ProposedValue {
                collection: collection.clone(),
                entity: id.map(named),
                path: Untrusted::new(path),
            },
            Flag::ExistingConditionEdit {
                collection,
                id,
                baseline,
            } => {
                let mut values = Vec::new();
                for b in baseline.iter().take(MAX_BASELINE) {
                    let mut was = b
                        .display
                        .as_ref()
                        .map(|d| marked(b.value.as_ref(), d))
                        .transpose()?;
                    if let Some(v) = &was
                        && size_of(v)? > MAX_TEXT_BYTES * 2
                    {
                        was = None;
                    }
                    values.push(BaselineResult {
                        path: Untrusted::new(&b.path),
                        was,
                    });
                }
                Note::ExistingConditionEdit {
                    collection: collection.clone(),
                    entity: named(*id),
                    baseline: values,
                    baseline_omitted: count(baseline.len().saturating_sub(MAX_BASELINE)),
                }
            }
        }));
    }

    // Names are looked up once each; a lookup walks the document.
    let mut names = BTreeMap::new();
    for id in &proposal.consequences {
        let entity = named(*id);
        let name = entity.label.is_none().then(|| {
            names
                .entry(*id)
                .or_insert_with(|| Untrusted::new(&crate::echo::name(base, after, *id)))
                .clone()
        });
        out.push(DetailItem::Note(Note::Consequence { entity, name }));
    }
    Ok(out)
}
