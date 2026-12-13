//! T-382: approximate values are flagged Proposed (9.2, 7.4, P6; DEC-34).
//!
//! Commands are built from their wire form, which is what a tool call, the
//! agent and the log hold.

use serde_json::{Value, json};

use crate::canonical::to_canonical_json;
use crate::command::{Command, apply};
use crate::document::*;
use crate::edit::tests::{IN, WEST, base, center, chain, datum, dist, len, uid, wall_at};
use crate::identity::Uuid;
use crate::inverse::inverse;
use crate::log::History;
use crate::params::required_parameters;
use crate::proposal::{AmbiguityKind, Proposal, ProposedAction, commit, derive, propose};

fn bytes(doc: &Document) -> String {
    to_canonical_json(doc).unwrap_or_else(|e| e.to_string())
}

fn command(n: u8, kind: &str, args: Value) -> Result<Command, String> {
    serde_json::from_value(json!({
        "id": uid(40, n), "idempotency_key": uid(41, n), "kind": kind, "args": args
    }))
    .map_err(|e| e.to_string())
}

fn delta(inches: i64, source: Option<&str>) -> Value {
    let mut m = json!({"kind": "delta", "delta": inches * IN});
    if let (Some(s), Some(o)) = (source, m.as_object_mut()) {
        o.insert("source".into(), s.into());
    }
    m
}

fn move_wall(n: u8, wall: Uuid, inches: i64, source: Option<&str>) -> Result<Command, String> {
    command(
        n,
        "move_wall",
        json!({
            "wall": wall, "reference": {"kind": "wall_center", "wall": wall},
            "motion": delta(inches, source), "edit": null, "absorb": []
        }),
    )
}

fn move_opening(n: u8, id: Uuid, inches: i64, source: Option<&str>) -> Result<Command, String> {
    command(
        n,
        "move_opening",
        json!({"opening": id, "motion": delta(inches, source), "edit": null, "absorb": []}),
    )
}

fn move_item(n: u8, id: Uuid, inches: i64, source: Option<&str>) -> Result<Command, String> {
    command(
        n,
        "move_occurrence",
        json!({
            "occurrence": id, "axis": "x", "motion": delta(inches, source),
            "edit": null, "absorb": []
        }),
    )
}

fn history(doc: Document) -> Result<History, String> {
    Ok(History::new(
        derive(doc).map_err(|e| e.to_string())?.document,
    ))
}

fn run(h: &mut History, c: Command) -> Result<Proposal, String> {
    let action = ProposedAction::Commands { commands: vec![c] };
    let p = propose(h, &action).map_err(|e| e.to_string())?;
    if p.blocked() {
        return Err(format!("blocked: {:?} {:?}", p.violations, p.conflicts));
    }
    commit(h, &p, 0, "user").map_err(|e| e.to_string())?;
    Ok(p)
}

/// The `(collection, entity, field)` of every required parameter.
fn listed(doc: &Document) -> Result<Vec<(String, Uuid, String)>, String> {
    Ok(required_parameters(doc)
        .map_err(|e| e.to_string())?
        .into_iter()
        .map(|p| (p.collection, p.entity, p.field))
        .collect())
}

fn kinds(p: &Proposal) -> Vec<AmbiguityKind> {
    p.ambiguities.iter().map(|a| a.kind).collect()
}

fn item(collection: &str, id: Uuid, field: &str) -> (String, Uuid, String) {
    (collection.to_string(), id, field.to_string())
}

/// The echo says the amount is Proposed, and a Magnitude ambiguity asks the
/// user to look; it does not block.
fn assert_asks(p: &Proposal) {
    assert!(
        p.echo.iter().all(|l| l.contains("(Proposed)")),
        "{:?}",
        p.echo
    );
    assert!(
        kinds(p).contains(&AmbiguityKind::Magnitude),
        "{:?}",
        p.ambiguities
    );
    assert!(p.provisional);
    assert!(!p.blocked());
}

fn floor_item(doc: &mut Document) -> Uuid {
    let id = crate::items::tests::put(doc, 1, crate::items::tests::floor(100, 40, 0), (100, 40));
    if let (Some(o), Ok(label)) = (
        doc.occurrences.get_mut(&id),
        crate::identity::Label::try_from("EQ-001".to_string()),
    ) {
        o.label = label;
    }
    id
}

#[test]
fn an_approximate_move_of_a_free_wall_is_proposed() -> Result<(), String> {
    let mut doc = base();
    let wall = wall_at(&mut doc, 1, 100);
    let mut h = history(doc)?;
    let p = run(&mut h, move_wall(1, wall, 6, Some("proposed"))?)?;
    assert_asks(&p);
    let doc = h.document();
    for node in [uid(1, 2), uid(1, 3)] {
        let n = doc.nodes.get(&node).ok_or("node")?;
        assert_eq!(n.x, len(106 * IN));
        let v = serde_json::to_value(n).map_err(|e| e.to_string())?;
        assert_eq!(v["x_source"], "proposed");
        assert!(listed(doc)?.contains(&item("nodes", node, "/x")));
    }
    // An exact move afterwards states the value.
    let p = run(&mut h, move_wall(2, wall, 6, None)?)?;
    assert!(!p.provisional, "{:?}", p.echo);
    assert!(
        !p.echo.iter().any(|l| l.contains("(Proposed)")),
        "{:?}",
        p.echo
    );
    assert!(listed(h.document())?.is_empty());
    assert!(!bytes(h.document()).contains("x_source"));
    Ok(())
}

#[test]
fn an_approximate_move_of_a_dimensioned_wall_is_proposed() -> Result<(), String> {
    let mut doc = base();
    let wall = wall_at(&mut doc, 1, 100);
    let dim = dist(&mut doc, 1, datum(WEST), center(wall), 100);
    // A measured dimension keeps its source until a move states or proposes it.
    if let Some(c) = doc.constraints.get_mut(&dim) {
        c.source = Source::Measured;
    }
    let mut h = history(doc)?;
    let p = run(&mut h, move_wall(1, wall, 6, Some("proposed"))?)?;
    assert_asks(&p);
    let c = h.document().constraints.get(&dim).ok_or("constraint")?;
    assert_eq!(c.source, Source::Proposed);
    assert!(listed(h.document())?.contains(&item("constraints", dim, "/kind/value")));
    let p = run(&mut h, move_wall(2, wall, 6, None)?)?;
    assert!(!p.provisional);
    let c = h.document().constraints.get(&dim).ok_or("constraint")?;
    assert_eq!(c.source, Source::UserStated);
    Ok(())
}

#[test]
fn an_approximate_move_of_an_opening_is_proposed() -> Result<(), String> {
    let (mut doc, _, _, window) = chain();
    // Without this nothing holds the wall along Y, and the whole wall moves.
    doc.constraints.insert(
        uid(3, 10),
        Constraint {
            kind: ConstraintKind::Fixed {
                reference: Reference::Node { node: uid(1, 6) },
                axis: Axis::Y,
                value: len(0),
            },
            status: ConstraintStatus::Driving,
            source: Source::UserStated,
            provenance: None,
        },
    );
    let mut h = history(doc)?;
    let p = run(&mut h, move_opening(1, window, 6, Some("proposed"))?)?;
    assert_asks(&p);
    let o = h.document().openings.get(&window).ok_or("opening")?;
    assert_eq!(o.offset.source, Source::Proposed);
    Ok(())
}

#[test]
fn an_approximate_move_of_an_occurrence_is_proposed() -> Result<(), String> {
    let mut doc = crate::items::tests::base();
    let id = floor_item(&mut doc);
    let mut h = history(doc)?;
    let p = run(&mut h, move_item(1, id, 6, Some("proposed"))?)?;
    assert_asks(&p);
    let o = h.document().occurrences.get(&id).ok_or("item")?;
    let Placement::Floor { x, .. } = &o.placement else {
        return Err("floor".into());
    };
    assert_eq!(x.source, Source::Proposed);
    Ok(())
}

/// T-334, spec 5.3, 7.2: the value a move works out from the delta the user
/// stated was not itself stated, so it is Derived. The rule applies to a
/// dimension, an opening's offset and an item's coordinate.
#[test]
fn the_value_a_stated_move_works_out_is_derived() -> Result<(), String> {
    let mut doc = base();
    let wall = wall_at(&mut doc, 1, 100);
    let dim = dist(&mut doc, 1, datum(WEST), center(wall), 100);
    let mut h = history(doc)?;
    let p = run(&mut h, move_wall(1, wall, 6, None)?)?;
    assert!(!p.provisional, "{:?}", p.echo);
    let c = h.document().constraints.get(&dim).ok_or("constraint")?;
    assert_eq!(c.source, Source::Derived);
    let wall_source = c.source;
    // Derived is not Proposed: nothing is listed for the user to look at.
    assert!(listed(h.document())?.is_empty());

    let (mut doc, _, _, window) = chain();
    doc.constraints.insert(
        uid(3, 10),
        Constraint {
            kind: ConstraintKind::Fixed {
                reference: Reference::Node { node: uid(1, 6) },
                axis: Axis::Y,
                value: len(0),
            },
            status: ConstraintStatus::Driving,
            source: Source::UserStated,
            provenance: None,
        },
    );
    let mut h = history(doc)?;
    run(&mut h, move_opening(1, window, 6, None)?)?;
    let opening = h.document().openings.get(&window).ok_or("opening")?;
    assert_eq!(opening.offset.source, Source::Derived);
    let opening_source = opening.offset.source;

    let mut doc = crate::items::tests::base();
    let id = floor_item(&mut doc);
    let mut h = history(doc)?;
    run(&mut h, move_item(1, id, 6, None)?)?;
    let o = h.document().occurrences.get(&id).ok_or("item")?;
    let Placement::Floor { x, y, .. } = &o.placement else {
        return Err("floor".into());
    };
    assert_eq!((x.source, y.source), (Source::Derived, Source::UserStated));
    insta::assert_snapshot!(format!(
        "wall move, its distance: {:?}\nopening move, its offset: {:?}\nitem move, x {:?}, y {:?}\n",
        wall_source, opening_source, x.source, y.source
    ));
    Ok(())
}

/// A move that overwrites a Proposed value still states it (DEC-34 (2)), and
/// an approximate move stays Proposed: Derived only fills the case where the
/// move says nothing and nothing Proposed is overwritten.
#[test]
fn derived_does_not_replace_a_proposed_value_or_an_approximate_move() -> Result<(), String> {
    let mut doc = base();
    let wall = wall_at(&mut doc, 1, 100);
    let dim = dist(&mut doc, 1, datum(WEST), center(wall), 100);
    let mut h = history(doc)?;
    run(&mut h, move_wall(1, wall, 6, Some("proposed"))?)?;
    assert_eq!(
        h.document().constraints.get(&dim).map(|c| c.source),
        Some(Source::Proposed)
    );
    run(&mut h, move_wall(2, wall, 6, None)?)?;
    assert_eq!(
        h.document().constraints.get(&dim).map(|c| c.source),
        Some(Source::UserStated)
    );
    Ok(())
}

/// A dimension that later fixes the node takes its coordinate over.
#[test]
fn a_fixed_node_drops_its_proposed_source() -> Result<(), String> {
    let mut doc = base();
    let wall = wall_at(&mut doc, 1, 100);
    let mut h = history(doc)?;
    run(&mut h, move_wall(1, wall, 6, Some("proposed"))?)?;
    let fix = command(
        2,
        "add_constraint",
        json!({
            "kind": {
                "kind": "distance", "a": {"kind": "datum", "datum": WEST},
                "b": {"kind": "wall_center", "wall": wall}, "axis": "x",
                "value": 106 * IN, "tolerance": null
            },
            "status": null, "source": "user_stated", "provenance": null
        }),
    )?;
    let p = run(&mut h, fix)?;
    assert!(!p.provisional, "{:?}", listed(h.document())?);
    assert!(!bytes(h.document()).contains("x_source"));
    Ok(())
}

/// A chain move whose PolicyChoice is not taken commits as Proposed (9.2).
#[test]
fn an_untaken_policy_choice_commits_as_proposed() -> Result<(), String> {
    let (doc, [_, b, _], [_, c2, c3], _) = chain();
    let mut h = history(doc)?;
    let p = run(&mut h, move_wall(1, b, 12, None)?)?;
    assert_eq!(kinds(&p), vec![AmbiguityKind::PolicyChoice]);
    assert!(p.provisional);
    assert!(
        p.echo.iter().all(|l| l.contains("(Proposed)")),
        "{:?}",
        p.echo
    );
    let constraints = &h.document().constraints;
    assert_eq!(
        constraints.get(&c2).map(|c| c.source),
        Some(Source::Proposed)
    );
    assert_eq!(
        constraints.get(&c3).map(|c| c.source),
        Some(Source::UserStated)
    );
    Ok(())
}

#[test]
fn set_constraint_value_takes_a_source() -> Result<(), String> {
    let (doc, _, [_, c2, _], _) = chain();
    let mut h = history(doc)?;
    let set = command(
        1,
        "set_constraint_value",
        json!({
            "target": {"kind": "constraint", "constraint": c2},
            "value": 100 * IN, "source": "proposed"
        }),
    )?;
    let p = run(&mut h, set)?;
    assert_asks(&p);
    assert_eq!(
        h.document().constraints.get(&c2).map(|c| c.source),
        Some(Source::Proposed)
    );
    Ok(())
}

/// Old logs: a command with no source applies as it did (DEC-34 (2)).
#[test]
fn a_command_without_a_source_keeps_the_stored_source() -> Result<(), String> {
    let (mut doc, _, [_, c2, _], _) = chain();
    if let Some(c) = doc.constraints.get_mut(&c2) {
        c.source = Source::Measured;
    }
    let text = json!({
        "target": {"kind": "constraint", "constraint": c2}, "value": 100 * IN
    });
    let set = command(1, "set_constraint_value", text.clone())?;
    let after = apply(&doc, &set).map_err(|e| e.to_string())?;
    assert_eq!(
        after.constraints.get(&c2).map(|c| c.source),
        Some(Source::Measured)
    );
    let written = serde_json::to_value(&set).map_err(|e| e.to_string())?;
    assert_eq!(written["args"], text);
    let moved = move_wall(2, uid(2, 1), 6, None)?;
    let written = serde_json::to_value(&moved).map_err(|e| e.to_string())?;
    assert_eq!(written["args"]["motion"], delta(6, None));
    Ok(())
}

/// The inverse of an approximate move restores value and source (DEC-34 (3)).
#[test]
fn the_inverse_of_an_approximate_move_is_exact() -> Result<(), String> {
    let mut doc = base();
    let free = wall_at(&mut doc, 1, 100);
    let tied = wall_at(&mut doc, 2, 150);
    let dim = dist(&mut doc, 1, datum(WEST), center(tied), 150);
    if let Some(c) = doc.constraints.get_mut(&dim) {
        c.source = Source::Measured;
    }
    for wall in [free, tied] {
        let mut h = history(doc.clone())?;
        let before = h.document().clone();
        let forward = move_wall(1, wall, 6, Some("proposed"))?;
        run(&mut h, forward.clone())?;
        let undo = inverse(&before, &[forward]).map_err(|e| e.to_string())?;
        let action = ProposedAction::Commands { commands: undo };
        let p = propose(&h, &action).map_err(|e| e.to_string())?;
        commit(&mut h, &p, 0, "user").map_err(|e| e.to_string())?;
        assert_eq!(bytes(h.document()), bytes(&before));
    }
    Ok(())
}

/// T-339 (a), spec 5.3: a model writes `source: user_stated` on the delta of
/// a move because the user said the amount. The amount is stated; the value
/// the move works out from it is not, so it is Derived all the same.
#[test]
fn a_delta_marked_user_stated_still_derives_the_value_it_works_out() -> Result<(), String> {
    let mut doc = base();
    let wall = wall_at(&mut doc, 1, 100);
    let dim = dist(&mut doc, 1, datum(WEST), center(wall), 100);
    let mut h = history(doc)?;
    run(&mut h, move_wall(1, wall, 6, Some("user_stated"))?)?;
    assert_eq!(
        h.document().constraints.get(&dim).map(|c| c.source),
        Some(Source::Derived)
    );

    let (mut doc, _, _, window) = chain();
    doc.constraints.insert(
        uid(3, 10),
        Constraint {
            kind: ConstraintKind::Fixed {
                reference: Reference::Node { node: uid(1, 6) },
                axis: Axis::Y,
                value: len(0),
            },
            status: ConstraintStatus::Driving,
            source: Source::UserStated,
            provenance: None,
        },
    );
    let mut h = history(doc)?;
    run(&mut h, move_opening(1, window, 6, Some("user_stated"))?)?;
    assert_eq!(
        h.document().openings.get(&window).map(|o| o.offset.source),
        Some(Source::Derived)
    );

    // A target the user typed is still stated.
    let mut doc = base();
    let wall = wall_at(&mut doc, 1, 100);
    let dim = dist(&mut doc, 1, datum(WEST), center(wall), 100);
    let mut h = history(doc)?;
    let target = command(
        3,
        "move_wall",
        json!({"wall": wall, "reference": {"kind": "wall_center", "wall": wall},
            "motion": {"kind": "target", "target": 106 * IN, "source": "user_stated"},
            "edit": null, "absorb": []}),
    )?;
    run(&mut h, target)?;
    assert_eq!(
        h.document().constraints.get(&dim).map(|c| c.source),
        Some(Source::UserStated)
    );
    Ok(())
}
