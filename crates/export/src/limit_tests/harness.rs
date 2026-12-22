//! The base history and the way one command is run through every export.

use super::*;

pub(crate) fn id(kind: u8, n: u8) -> String {
    uid(kind, n).to_string()
}

/// New entity ids of the base history's setup commands.
pub(super) fn made(n: u8, ordinal: u32) -> Uuid {
    Uuid::derive(uid(250, n), "command", &ordinal.to_string())
}

pub(crate) fn command(n: u8, kind: &str, args: Value) -> Command {
    let wire = json!({
        "id": uid(251, n),
        "idempotency_key": uid(250, n),
        "kind": kind,
        "args": args,
    });
    serde_json::from_value(wire.clone()).unwrap_or_else(|e| panic!("{kind}: {e}: {wire}"))
}

pub(super) fn commit_one(history: &mut History, c: Command) {
    let action = ProposedAction::Commands { commands: vec![c] };
    let p = propose(history, &action).unwrap_or_else(|e| panic!("{e}"));
    commit(history, &p, 0, "test").unwrap_or_else(|e| panic!("{e}: {:?}", p.violations));
}

/// The L-room with a wall-mounted item (made(1, 0)) and an underlay
/// (made(2, 0)), and a material the layers name.
pub(crate) fn base(mut doc: Document) -> History {
    doc.materials.insert(
        uid(6, 0),
        Material {
            name: "Stud".into(),
            asset: None,
            tile_size: None,
            fidelity: archviz_core::Fidelity::Proxy,
            proxy: Default::default(),
            transparency: None,
            properties: Properties::new(),
        },
    );
    let mut history = History::new(doc);
    let sourced = |v: i64| json!({ "source": "derived", "value": v });
    commit_one(
        &mut history,
        command(
            1,
            "place_occurrence",
            json!({
                "storey": id(8, 0),
                "element_type": id(13, 0),
                "placement": {
                    "kind": "wall_mounted", "wall": id(2, 4), "side": "left",
                    "reference": { "kind": "node", "node": id(1, 4) },
                    "offset": sourced(24 * IN), "elevation": sourced(0),
                },
            }),
        ),
    );
    let pixel = |x: i64| json!({ "x": x, "y": 0 });
    commit_one(
        &mut history,
        command(
            2,
            "create_underlay",
            json!({
                "name": "Plan",
                "storey": id(8, 0),
                "image": format!("sha256:{}", "ab".repeat(32)),
                "calibration": {
                    "pixel_a": pixel(0), "pixel_b": pixel(100), "distance": user(100 * IN),
                },
                "origin": { "x": 0, "y": 0 },
                "heading": "pos_x",
            }),
        ),
    );
    history
}

/// Runs every export and read of `doc`. Errors are fine; panics are not.
pub(super) fn exercise(history: &History) {
    let doc = history.document();
    let _ = write_dxf(doc);
    let _ = write_glb(doc);
    let _ = write_ifc(doc);
    let _ = write_scene_package(doc);
    let _ = solids(doc);
    let _ = scene(doc);
    let _ = validate(doc, MIN_JAMB_DISTANCE);
    let _ = get_scene_summary(doc, None);
    let _ = list_violations(doc, None);
    let _ = required_parameters(doc, None);
    let ids = (doc.walls.keys())
        .chain(doc.openings.keys())
        .chain(doc.slabs.keys())
        .chain(doc.spaces.keys())
        .chain(doc.roofs.keys())
        .chain(doc.occurrences.keys())
        .chain(doc.constraints.keys());
    for entity in ids {
        let request = json!({ "id": entity });
        if let Ok(request) = serde_json::from_value::<EntityRequest>(request) {
            let _ = get_entity(doc, &request);
        }
    }
}

pub(crate) fn commands(c: Command) -> ProposedAction {
    ProposedAction::Commands { commands: vec![c] }
}

/// Proposes a few ordinary edits, and undo, over `history`.
pub(super) fn follow_ups(history: &History) {
    let _ = propose(history, &ProposedAction::Undo);
    let wall = id(2, 1);
    for c in [
        command(60, "set_project_units", json!({ "default_unit": "inches" })),
        command(
            61,
            "move_wall",
            json!({
                "wall": wall, "reference": { "kind": "wall_center", "wall": wall },
                "motion": { "kind": "delta", "delta": 16 * IN }, "edit": null, "absorb": [],
            }),
        ),
        command(
            62,
            "move_opening",
            json!({
                "opening": id(10, 0), "motion": { "kind": "delta", "delta": IN },
                "edit": null, "absorb": [],
            }),
        ),
        command(
            63,
            "move_occurrence",
            json!({
                "occurrence": id(14, 0), "axis": "x",
                "motion": { "kind": "delta", "delta": IN }, "edit": null, "absorb": [],
            }),
        ),
        command(
            64,
            "split_wall",
            json!({ "wall": wall, "from": "node_a", "offset": 12 * IN }),
        ),
        command(
            65,
            "rotate_occurrence",
            json!({ "occurrence": id(14, 0), "turns": 1 }),
        ),
    ] {
        let _ = propose(history, &commands(c));
    }
}

/// One command with arguments filled, through every way it reaches the core.
pub(super) fn probe(
    history: &History,
    kind: &str,
    args: Value,
    beyond: &[String],
) -> Result<(), TestCaseError> {
    let c = command(9, kind, args);

    // Proposing it: refused beyond the limit, and never a panic.
    let proposed = propose(history, &commands(c.clone()));
    if beyond.is_empty() {
        if let Ok(p) = &proposed
            && !p.blocked()
        {
            let mut next = history.clone();
            if commit(&mut next, p, 0, "test").is_ok() {
                exercise(&next);
                follow_ups(&next);
            }
        }
    } else {
        match &proposed {
            Err(ProposeError::Command {
                error: CommandError::InvalidArguments(text),
                ..
            }) => prop_assert!(
                beyond.iter().any(|at| text.starts_with(at.as_str())),
                "{kind}: {text} names none of {beyond:?}"
            ),
            other => prop_assert!(false, "{kind} beyond the limit gave {other:?}"),
        }
    }

    // A log written before the limit replays without the check.
    let mut old = history.clone();
    let entry = LogEntry {
        sequence: old.version() + 1,
        timestamp_ms: 0,
        actor: "test".into(),
        event: Event::Commit {
            commands: vec![c],
            demoted: Vec::new(),
            group: None,
        },
    };
    if old.apply_entry(&entry).is_ok() {
        exercise(&old);
        follow_ups(&old);
    }
    Ok(())
}
