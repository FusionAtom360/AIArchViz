//! A pending proposal drawn on the plan (T-245, Q-97 (4), spec 3.1, 8.3).
//!
//! While a proposal waits in the review panel, the plan draws the document
//! the proposal would produce. The app computes no geometry (P2): the
//! document is core's own, made by applying the proposal's resolved commands
//! to a copy of the session's document through `History::apply_entry`, the
//! call a commit makes. [`Proposed`] only compares the plan built from that
//! document with the plan built from the committed one, element by element.

use std::collections::{BTreeMap, BTreeSet};

use archviz_core::{Document, Event, Function, History, LogEntry, ProposedAction, Uuid};

use crate::scene::Scene;
use crate::session::Pending;
use crate::viewport::World;

/// What the proposal does to the plan, by element id. Ids are unique across
/// walls, openings, equipment and slabs, so one set each is enough.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Proposed {
    /// The plan the proposal would produce.
    pub after: Scene,
    /// Elements the proposal adds.
    pub added: BTreeSet<Uuid>,
    /// Elements it changes: another place, shape or phase.
    pub changed: BTreeSet<Uuid>,
    /// Where each changed element is now, when that is not where it ends.
    pub before: BTreeMap<Uuid, Vec<World>>,
    /// The outlines of the elements it removes, as committed.
    pub removed: Vec<Vec<World>>,
    /// An agent's pending proposal (T-321): what it adds is drawn dashed
    /// and what it removes is struck through.
    pub agent: bool,
}

/// One element as the plan draws it: its outline, and for a wall its phase.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Element {
    outline: Vec<World>,
    phase: Option<Function>,
}

/// The corners of a rectangle given by its min and max corners.
pub fn corners(r: &(World, World)) -> Vec<World> {
    vec![r.0, (r.1.0, r.0.1), r.1, (r.0.0, r.1.1)]
}

/// Every wall, opening, item of equipment and slab of `scene`.
fn elements(scene: &Scene) -> BTreeMap<Uuid, Element> {
    let mut out = BTreeMap::new();
    for w in &scene.walls {
        let _ = out.insert(
            w.id,
            Element {
                outline: w.footprint.clone(),
                phase: Some(w.function),
            },
        );
    }
    for o in &scene.openings {
        let _ = out.insert(
            o.id,
            Element {
                outline: corners(&o.rect),
                phase: None,
            },
        );
    }
    for o in &scene.occurrences {
        let _ = out.insert(
            o.id,
            Element {
                outline: corners(&o.rect),
                phase: None,
            },
        );
    }
    for s in &scene.slabs {
        let _ = out.insert(
            s.id,
            Element {
                outline: s.outline.clone(),
                phase: None,
            },
        );
    }
    out
}

impl Proposed {
    /// What building `after` instead of `before` does to the plan.
    pub fn new(before: &Scene, after: Scene) -> Proposed {
        let (was, will) = (elements(before), elements(&after));
        let mut proposed = Proposed {
            after,
            added: BTreeSet::new(),
            changed: BTreeSet::new(),
            before: BTreeMap::new(),
            removed: Vec::new(),
            agent: false,
        };
        for (id, now) in &will {
            match was.get(id) {
                None => {
                    let _ = proposed.added.insert(*id);
                }
                Some(then) if then != now => {
                    let _ = proposed.changed.insert(*id);
                    if then.outline != now.outline {
                        let _ = proposed.before.insert(*id, then.outline.clone());
                    }
                }
                Some(_) => {}
            }
        }
        for (id, then) in &was {
            if !will.contains_key(id) {
                proposed.removed.push(then.outline.clone());
            }
        }
        proposed
    }
}

/// The document `pending` would produce on top of `document`, made by core:
/// the proposal's resolved commands and demotions, applied as a commit
/// applies them.
pub fn document_after(document: &Document, pending: &Pending) -> Result<Document, String> {
    let resolved = pending
        .result
        .get("resolved")
        .filter(|v| !v.is_null())
        .cloned()
        .ok_or_else(|| "the proposal lists no resolved commands".to_string())?;
    let action: ProposedAction = serde_json::from_value(resolved).map_err(|e| e.to_string())?;
    let ProposedAction::Commands { commands } = action else {
        return Err("an undo or redo is not drawn".to_string());
    };
    let demoted = pending
        .result
        .get("constraint_status")
        .and_then(serde_json::Value::as_object)
        .into_iter()
        .flatten()
        .filter(|(_, report)| report["outcome"] == "demoted")
        .map(|(id, _)| serde_json::from_value(serde_json::Value::String(id.clone())))
        .collect::<Result<_, _>>()
        .map_err(|e| e.to_string())?;
    let mut history = History::new(document.clone());
    let entry = LogEntry {
        sequence: history.version().saturating_add(1),
        timestamp_ms: 0,
        actor: "preview".to_string(),
        event: Event::Commit {
            commands,
            demoted,
            group: None,
        },
    };
    history.apply_entry(&entry).map_err(|e| e.to_string())?;
    Ok(history.document().clone())
}

/// The plan `pending` would produce, compared with the committed `before`.
/// `baseline` is the session's (6.7).
pub fn build(
    document: &Document,
    baseline: &Document,
    before: &Scene,
    pending: &Pending,
) -> Result<Proposed, String> {
    let after = document_after(document, pending)?;
    let scene = Scene::build(&after)?.with_baseline(baseline);
    Ok(Proposed::new(before, scene))
}

#[cfg(test)]
mod tests;
