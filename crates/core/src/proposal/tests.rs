use super::*;
use crate::command::tests::{cmd, create_node, genesis, set_storey, with_wall};
use crate::command::{SetConstraintValue, SetProjectUnits, SetVariantSelection};
use crate::document::*;
use crate::units::ProjectUnit;

fn bytes(doc: &Document) -> String {
    to_canonical_json(doc).unwrap_or_else(|e| e.to_string())
}

fn commands(c: Vec<Command>) -> ProposedAction {
    ProposedAction::Commands { commands: c }
}

fn uid(n: u8) -> Uuid {
    Uuid::from_bytes([n; 16])
}

fn door(n: u8, host: Uuid, from: Uuid, feet: i64) -> Command {
    cmd(
        n,
        Action::CreateOpening(CreateOpening {
            kind: OpeningKind::Door,
            host,
            reference: Reference::Node { node: from },
            anchor: OpeningEdge::Start,
            offset: Sourced {
                value: Length::from_nanometers(feet * 304_800_000),
                source: Source::UserStated,
            },
            width: None,
            height: None,
            sill: None,
            centered: false,
        }),
    )
}

use crate::command::{Motion, MoveWall};
use crate::edit::tests::{center, chain};

fn move_b(edit: Option<Uuid>, absorb: Vec<Uuid>, wall: Uuid) -> ProposedAction {
    commands(vec![cmd(
        40,
        Action::MoveWall(MoveWall {
            wall,
            reference: Reference::WallCenter { wall },
            motion: Motion::Delta {
                delta: Length::from_nanometers(12 * 25_400_000),
                source: None,
            },
            edit,
            absorb,
        }),
    )])
}

/// T-199e, Q-76 (b): a move echoes as the move, the dimensions it sets
/// and what moves with it; other commands one sentence each.
#[test]
fn a_proposal_echoes_each_command_in_plain_language() -> Result<(), ProposeError> {
    let (doc, [_, b, _], _, _) = crate::echo::tests::labeled_chain();
    let history = History::new(doc);
    let mut action = move_b(None, vec![], b);
    if let ProposedAction::Commands { commands } = &mut action {
        commands.push(cmd(41, create_node(0, 0)));
    }
    let p = propose(&history, &action)?;
    assert_eq!(
        p.echo,
        vec![
            r#"Move W-002 center 1'-0" toward +X: set the distance from W-001 center to W-002 center along X from 8'-0" to 9'-0" (Proposed); W-003, the window in W-003 at 2'-0" from node at (24'-0", 0'-0") move with it"#,
            r#"Create a node at (0'-0", 0'-0")"#,
        ]
    );
    Ok(())
}

/// Done when: the same proposal always renders the same text.
#[test]
fn the_same_proposal_renders_the_same_text() -> Result<(), ProposeError> {
    let (doc, [_, b, _], [_, _, c3], _) = crate::echo::tests::labeled_chain();
    let first = History::new(doc.clone());
    let second = History::new(doc);
    for action in [move_b(None, vec![], b), move_b(None, vec![c3], b)] {
        let p = propose(&first, &action)?;
        assert_eq!(p.echo.len(), 1);
        assert_eq!(propose(&first, &action)?.echo, p.echo);
        assert_eq!(propose(&second, &action)?.echo, p.echo);
    }
    Ok(())
}

/// Undo and redo name the commit they act on.
#[test]
fn undo_and_redo_echo_the_commit_number() -> Result<(), CommitError> {
    let mut history = History::new(genesis());
    for (n, unit) in [(1, ProjectUnit::Feet), (2, ProjectUnit::Inches)] {
        let set = Action::SetProjectUnits(SetProjectUnits { default_unit: unit });
        let p = propose(&history, &commands(vec![cmd(n, set)])).map_err(CommitError::Propose)?;
        commit(&mut history, &p, i64::from(n), "user")?;
    }
    let undo = propose(&history, &ProposedAction::Undo).map_err(CommitError::Propose)?;
    assert_eq!(undo.echo, vec!["Undo commit 2"]);
    commit(&mut history, &undo, 3, "user")?;
    let undo = propose(&history, &ProposedAction::Undo).map_err(CommitError::Propose)?;
    assert_eq!(undo.echo, vec!["Undo commit 1"]);
    let redo = propose(&history, &ProposedAction::Redo).map_err(CommitError::Propose)?;
    assert_eq!(redo.echo, vec!["Redo commit 2"]);
    Ok(())
}

#[test]
fn a_chain_move_commits_as_explicit_edits() -> Result<(), CommitError> {
    let (doc, [_, b, c], [_, c2, c3], window) = chain();
    let _ = center(b);
    let mut history = History::new(doc.clone());
    let p = propose(&history, &move_b(None, vec![], b)).map_err(CommitError::Propose)?;
    let mut downstream = vec![c, window];
    downstream.sort();
    assert_eq!(p.consequences, downstream);
    assert_eq!(p.ambiguities.len(), 1);
    assert_eq!(p.ambiguities[0].kind, AmbiguityKind::PolicyChoice);
    assert_eq!(
        p.ambiguities[0]
            .candidates
            .iter()
            .map(|c| c.choice)
            .collect::<Vec<_>>(),
        vec![c3]
    );
    assert!(!p.blocked());
    let entry = commit(&mut history, &p, 1_000, "user")?;
    let Event::Commit { commands, .. } = &entry.event else {
        return Err(CommitError::Altered);
    };
    assert_eq!(commands.len(), 1);
    assert!(matches!(
        commands[0].action,
        Action::SetConstraintValue(SetConstraintValue { target: DimensionTarget::Constraint { constraint }, value, .. })
            if constraint == c2 && value == Length::from_nanometers(108 * 25_400_000)
    ));
    let mut replayed = History::new(doc);
    replayed.replay(&[entry]).map_err(CommitError::Log)?;
    assert_eq!(bytes(replayed.document()), bytes(history.document()));
    Ok(())
}

#[test]
fn reference_semantics_blocks_until_answered() -> Result<(), CommitError> {
    let mut doc = crate::edit::tests::base();
    let a = crate::edit::tests::wall_at(&mut doc, 1, 120);
    let c1 = crate::edit::tests::dist(
        &mut doc,
        1,
        crate::edit::tests::datum(crate::edit::tests::WEST),
        center(a),
        120,
    );
    crate::edit::tests::dist(
        &mut doc,
        4,
        center(a),
        crate::edit::tests::datum(crate::edit::tests::EAST),
        120,
    );
    let mut history = History::new(doc);
    let p = propose(&history, &move_b(None, vec![], a)).map_err(CommitError::Propose)?;
    assert_eq!(
        p.ambiguities.first().map(|a| a.kind),
        Some(AmbiguityKind::ReferenceSemantics)
    );
    assert!(p.blocked());
    assert_eq!(
        commit(&mut history, &p, 1_000, "user"),
        Err(CommitError::Blocked)
    );
    let p = propose(&history, &move_b(Some(c1), vec![], a)).map_err(CommitError::Propose)?;
    assert!(!p.blocked());
    commit(&mut history, &p, 1_000, "user")?;
    Ok(())
}

#[test]
fn propose_persists_nothing() -> Result<(), ProposeError> {
    let history = History::new(genesis());
    let before = history.clone();
    let action = commands(vec![
        cmd(1, set_storey(None, "Ground")),
        cmd(2, create_node(0, 0)),
    ]);
    let a = propose(&history, &action)?;
    assert_eq!(history, before);
    assert_eq!(bytes(history.document()), bytes(&genesis()));
    assert_eq!(history.version(), 0);
    // Deterministic: the same action proposes the same proposal.
    assert_eq!(propose(&history, &action)?, a);
    Ok(())
}

/// T-190: an off-grid user-stated value fails the proposal with the
/// command's index and the nearest grid value (5.3).
#[test]
fn an_off_grid_user_stated_value_is_rejected() {
    let history = History::new(genesis());
    let mut storey = set_storey(None, "Ground");
    if let Action::SetStorey(s) = &mut storey {
        s.floor_to_floor.value = Length::from_nanometers(3_048_000_001);
    }
    let action = commands(vec![cmd(1, create_node(0, 0)), cmd(2, storey)]);
    assert_eq!(
        propose(&history, &action),
        Err(ProposeError::Command {
            index: 1,
            error: CommandError::OffGrid {
                argument: "/args/floor_to_floor".into(),
                value: Length::from_nanometers(3_048_000_001),
                nearest: Length::from_nanometers(3_048_000_000),
            },
        })
    );
}

#[test]
fn a_stale_base_version_is_rejected() -> Result<(), CommitError> {
    let mut history = History::new(genesis());
    let first = propose(&history, &commands(vec![cmd(1, create_node(0, 0))]))
        .map_err(CommitError::Propose)?;
    let second = propose(&history, &commands(vec![cmd(2, create_node(5, 5))]))
        .map_err(CommitError::Propose)?;
    commit(&mut history, &first, 1_000, "user")?;
    assert_eq!(
        commit(&mut history, &second, 2_000, "user"),
        Err(CommitError::Stale {
            base_version: 0,
            head_version: 1
        })
    );
    assert_eq!(history.version(), 1);
    Ok(())
}

#[test]
fn an_altered_proposal_is_rejected() -> Result<(), CommitError> {
    let mut history = History::new(genesis());
    let mut p = propose(&history, &commands(vec![cmd(1, create_node(0, 0))]))
        .map_err(CommitError::Propose)?;
    p.resolved = commands(vec![cmd(1, create_node(9, 9))]);
    assert_eq!(
        commit(&mut history, &p, 1_000, "user"),
        Err(CommitError::Altered)
    );
    assert_eq!(history.version(), 0);
    Ok(())
}

fn entries(p: &Proposal) -> Vec<(String, Option<Uuid>, Change)> {
    p.diff
        .iter()
        .map(|d| (d.collection.clone(), d.id, d.change))
        .collect()
}

#[test]
fn the_diff_lists_every_changed_entity() -> Result<(), ProposeError> {
    let history = History::new(genesis());
    let storey = cmd(1, set_storey(None, "Ground"));
    let node = cmd(2, create_node(7, -3));
    let units = cmd(
        3,
        Action::SetProjectUnits(SetProjectUnits {
            default_unit: ProjectUnit::Feet,
        }),
    );
    let select = cmd(
        4,
        Action::SetVariantSelection(SetVariantSelection {
            slot: uid(10),
            selected: uid(12),
        }),
    );
    let new = |c: &Command| Some(Uuid::derive(c.idempotency_key, "command", "0"));
    let p = propose(
        &history,
        &commands(vec![storey.clone(), node.clone(), units, select]),
    )?;
    let mut expected = vec![
        ("nodes".to_string(), new(&node), Change::Added),
        ("project".to_string(), None, Change::Changed),
        ("storeys".to_string(), new(&storey), Change::Added),
        ("variant_slots".to_string(), Some(uid(10)), Change::Changed),
    ];
    expected.sort_by_key(|e| (e.0.clone(), e.1));
    assert_eq!(entries(&p), expected);
    let project = p.diff.iter().find(|d| d.collection == "project");
    assert_eq!(
        project.map(|d| d.changed_paths.clone()),
        Some(vec!["/default_unit".to_string()])
    );
    let slot = p.diff.iter().find(|d| d.collection == "variant_slots");
    assert_eq!(
        slot.map(|d| d.changed_paths.clone()),
        Some(vec!["/selected".to_string()])
    );
    Ok(())
}

#[test]
fn the_diff_shows_display_units_and_flags_proposed_values() -> Result<(), ProposeError> {
    let (doc, wall, a) = with_wall();
    let history = History::new(doc);
    let c = door(1, wall, a, 4);
    let p = propose(&history, &commands(vec![c.clone()]))?;
    let id = Some(Uuid::derive(c.idempotency_key, "command", "0"));
    let added = p
        .diff
        .iter()
        .find(|d| d.collection == "openings" && d.id == id);
    assert_eq!(added.map(|d| d.change), Some(Change::Added));
    let shown = added
        .and_then(|d| d.after_display.clone())
        .unwrap_or_default();
    assert_eq!(shown["width"]["value"], Value::String("3'-0\"".into()));
    assert_eq!(shown["start"], Value::String("4'-0\"".into()));
    let raw = added.and_then(|d| d.after.clone()).unwrap_or_default();
    assert_eq!(raw["width"]["value"], Value::from(914_400_000_i64));
    // The defaults it filled in are Proposed, and the resolved command says so.
    for field in ["/height", "/sill", "/width"] {
        assert!(
            p.flags.contains(&Flag::ProposedValue {
                collection: "openings".into(),
                id,
                path: field.into()
            }),
            "{field}: {:?}",
            p.flags
        );
    }
    let ProposedAction::Commands { commands } = &p.resolved else {
        return Err(ProposeError::NothingToUndo);
    };
    assert!(
        matches!(&commands[0].action, Action::CreateOpening(o) if o.width.is_some() && o.sill.is_some())
    );
    Ok(())
}

#[test]
fn edits_to_existing_conditions_are_flagged() -> Result<(), ProposeError> {
    let (mut doc, wall, a) = with_wall();
    if let Some(w) = doc.walls.get_mut(&wall) {
        w.function = Function::Existing;
    }
    let history = History::new(doc);
    let c = door(1, wall, a, 4);
    let p = propose(&history, &commands(vec![c.clone()]))?;
    let id = Uuid::derive(c.idempotency_key, "command", "0");
    // An added opening has no changed paths, so no baseline values.
    assert!(p.flags.contains(&Flag::ExistingConditionEdit {
        collection: "openings".into(),
        id,
        baseline: Vec::new(),
    }));
    Ok(())
}

#[test]
fn violations_and_conflicts_block_commit() -> Result<(), CommitError> {
    // A door 19 ft from the start of a 20 ft wall sticks out past its end.
    let (doc, wall, a) = with_wall();
    let mut history = History::new(doc);
    let p =
        propose(&history, &commands(vec![door(1, wall, a, 19)])).map_err(CommitError::Propose)?;
    assert!(p.blocked());
    assert_eq!(
        commit(&mut history, &p, 1_000, "user"),
        Err(CommitError::Blocked)
    );
    // With the violation acknowledged in the document, the same commit goes through.
    let (mut doc, wall, a) = with_wall();
    let c = door(1, wall, a, 19);
    let id = Uuid::derive(c.idempotency_key, "command", "0");
    doc.acknowledged.insert(ViolationKey {
        kind: ViolationKind::OpeningOutsideHost,
        entities: vec![id],
    });
    let mut history = History::new(doc);
    let p = propose(&history, &commands(vec![c])).map_err(CommitError::Propose)?;
    assert!(!p.blocked());
    commit(&mut history, &p, 1_000, "user")?;
    // A document with clashing constraints: every proposal is blocked.
    let (mut doc, _, a) = with_wall();
    doc.constraints.insert(
        uid(77),
        Constraint {
            kind: ConstraintKind::Fixed {
                reference: Reference::Node { node: a },
                axis: Axis::X,
                value: Length::from_nanometers(5),
            },
            status: ConstraintStatus::Driving,
            source: Source::UserStated,
            provenance: None,
        },
    );
    let mut history = History::new(doc);
    let p = propose(&history, &commands(vec![cmd(1, create_node(0, 0))]))
        .map_err(CommitError::Propose)?;
    assert_eq!(p.conflicts.len(), 1);
    assert_eq!(
        commit(&mut history, &p, 1_000, "user"),
        Err(CommitError::Blocked)
    );
    Ok(())
}

#[test]
fn undo_and_redo_go_through_proposals() -> Result<(), CommitError> {
    let (doc, wall, a) = with_wall();
    let mut history = History::new(doc.clone());
    let p =
        propose(&history, &commands(vec![door(1, wall, a, 4)])).map_err(CommitError::Propose)?;
    commit(&mut history, &p, 1_000, "user")?;
    let after = bytes(history.document());
    let undo = propose(&history, &ProposedAction::Undo).map_err(CommitError::Propose)?;
    assert_eq!(
        undo.diff.iter().map(|d| d.change).collect::<Vec<_>>(),
        vec![Change::Removed]
    );
    commit(&mut history, &undo, 2_000, "user")?;
    assert_eq!(history.document().openings.len(), 0);
    let redo = propose(&history, &ProposedAction::Redo).map_err(CommitError::Propose)?;
    commit(&mut history, &redo, 3_000, "user")?;
    assert_eq!(bytes(history.document()), after);
    assert_eq!(
        propose(&history, &ProposedAction::Redo),
        Err(ProposeError::NothingToRedo)
    );
    Ok(())
}

#[test]
fn a_committed_log_replays_byte_identically() -> Result<(), CommitError> {
    let (doc, wall, a) = with_wall();
    let mut history = History::new(doc.clone());
    let mut log = Vec::new();
    let p = propose(
        &history,
        &commands(vec![door(1, wall, a, 4), cmd(2, create_node(1, 1))]),
    )
    .map_err(CommitError::Propose)?;
    log.push(commit(&mut history, &p, 1_000, "user")?);
    let p = propose(&history, &ProposedAction::Undo).map_err(CommitError::Propose)?;
    log.push(commit(&mut history, &p, 2_000, "agent:1")?);
    let p = propose(&history, &ProposedAction::Redo).map_err(CommitError::Propose)?;
    log.push(commit(&mut history, &p, 3_000, "user")?);
    let mut replayed = History::new(doc);
    replayed.replay(&log).map_err(CommitError::Log)?;
    assert_eq!(bytes(replayed.document()), bytes(history.document()));
    // The log holds the resolved commands: the defaults are explicit.
    let Event::Commit { commands, .. } = &log[0].event else {
        return Err(CommitError::Altered);
    };
    assert!(matches!(&commands[0].action, Action::CreateOpening(o) if o.width.is_some()));
    Ok(())
}

mod baseline;
