//! T-650: the most lights one grid may have (REVIEW-5 H-5).

use serde_json::{Value, json};

use super::*;
use crate::document::{Building, Project};
use crate::log::{Event, LogEntry};
use crate::operator::{MAX_GRID_LIGHTS, check_new_grid, light_grid_warning};
use crate::proposal::commit;
use crate::query::{EntityRequest, MAX_RESULT_BYTES, get_entity};
use crate::units::ProjectUnit;

const FT: i64 = 304_800_000;
/// The smallest value on the grid, 1/16 in.
const SIXTEENTH: i64 = IN / 16;

fn command(n: u32, kind: &str, args: Value) -> Result<Command, serde_json::Error> {
    serde_json::from_value(json!({
        "id": format!("00000000-0000-4000-8000-{n:012}"),
        "idempotency_key": format!("00000000-0000-4000-9000-{n:012}"),
        "kind": kind, "args": args
    }))
}

fn run(history: &mut History, commands: Vec<Command>) -> Res {
    let p = propose(history, &ProposedAction::Commands { commands })?;
    commit(history, &p, 0, "test")?;
    Ok(())
}

/// A 12 by 14 ft room, dimensioned and anchored, with a light type.
struct Lit {
    history: History,
    space: Uuid,
    fixture: Uuid,
    /// The constraint that says how long the room is along Y.
    length_y: Uuid,
}

fn lit_room() -> Result<Lit, Box<dyn Error>> {
    let mut history = History::new(Document::new(
        Project {
            id: Uuid::from_bytes([1; 16]),
            name: "T".into(),
            default_unit: ProjectUnit::Feet,
        },
        Building {
            id: Uuid::from_bytes([2; 16]),
            name: "B".into(),
        },
    ));
    let s = |v: i64| json!({"value": v, "source": "user_stated"});
    run(
        &mut history,
        vec![command(
            1,
            "set_storey",
            json!({"storey": null, "name": "Ground", "elevation": s(0),
                "floor_to_floor": s(10 * FT), "default_ceiling_height": s(9 * FT)}),
        )?],
    )?;
    let storey = *history.document().storeys.keys().next().ok_or("storey")?;
    let corners = [(0, 0), (12 * FT, 0), (12 * FT, 14 * FT), (0, 14 * FT)];
    let nodes = corners
        .iter()
        .enumerate()
        .map(|(i, (x, y))| command(2 + i as u32, "create_node", json!({"x": x, "y": y})))
        .collect::<Result<Vec<_>, _>>()?;
    run(&mut history, nodes)?;
    let node_at = |x: i64, y: i64| {
        history
            .document()
            .nodes
            .iter()
            .find(|(_, n)| (n.x.nanometers(), n.y.nanometers()) == (x, y))
            .map(|(id, _)| *id)
            .ok_or("no node")
    };
    let n = corners
        .iter()
        .map(|(x, y)| node_at(*x, *y))
        .collect::<Result<Vec<_>, _>>()?;
    let walls = ["pos_x", "pos_y", "neg_x", "neg_y"]
        .iter()
        .enumerate()
        .map(|(i, direction)| {
            command(
                6 + i as u32,
                "create_wall",
                json!({"storey": storey, "node_a": n[i], "node_b": n[(i + 1) % 4],
                    "direction": direction, "function": "new"}),
            )
        })
        .collect::<Result<Vec<_>, _>>()?;
    run(&mut history, walls)?;
    let node = |id: Uuid| json!({"kind": "node", "node": id});
    let distance = |number, a, b, axis, value: i64| {
        command(
            number,
            "add_constraint",
            json!({"kind": {"kind": "distance", "a": node(a), "b": node(b), "axis": axis,
                "value": value, "tolerance": null}, "source": "user_stated"}),
        )
    };
    let length_y = distance(11, n[0], n[3], "y", 14 * FT)?;
    let dimensions = vec![
        distance(10, n[3], n[2], "x", 12 * FT)?,
        length_y,
        command(
            12,
            "add_constraint",
            json!({"kind": {"kind": "fixed", "reference": node(n[0]), "axis": "y",
                "value": 0}, "source": "user_stated"}),
        )?,
    ];
    run(&mut history, dimensions)?;
    let make = vec![
        command(
            13,
            "create_space",
            json!({"storey": storey, "name": "Shop", "seed": {"x": 6 * FT, "y": 7 * FT},
                "finishes": null}),
        )?,
        command(
            14,
            "create_element_type",
            json!({"name": "Can", "source": "x", "license": "n/a", "fidelity": null,
                "properties": {}, "declared_dimensions": {"width": IN, "depth": IN,
                "height": IN, "authority": "user_stated_exact"}}),
        )?,
    ];
    run(&mut history, make)?;
    let doc = history.document();
    let space = *doc.spaces.keys().next().ok_or("space")?;
    let fixture = *doc.element_types.keys().next().ok_or("type")?;
    let length_y = doc
        .constraints
        .iter()
        .find(|(_, c)| {
            matches!(&c.kind, ConstraintKind::Distance { value, .. }
                if value.nanometers() == 14 * FT)
        })
        .map(|(id, _)| *id)
        .ok_or("no y dimension")?;
    Ok(Lit {
        history,
        space,
        fixture,
        length_y,
    })
}

fn grid(number: u8, room: &Lit, spacing: i64) -> Command {
    let spacing = PropertyValue::Length(l(spacing));
    cmd(
        number,
        apply_op(
            "ceiling_light_grid",
            params(&[
                ("fixture", text(&room.fixture.to_string())),
                ("spacing_x", spacing.clone()),
                ("spacing_y", spacing),
            ]),
            &[room.space],
        ),
    )
}

fn proposed(history: &History, commands: Vec<Command>) -> Result<(), ProposeError> {
    propose(history, &ProposedAction::Commands { commands }).map(|_| ())
}

fn refusal(history: &History, commands: Vec<Command>) -> Result<String, Box<dyn Error>> {
    match proposed(history, commands) {
        Ok(()) => Err("proposed".into()),
        Err(e) => Ok(e.to_string()),
    }
}

fn resize(number: u32, room: &Lit, length: i64) -> Result<Command, serde_json::Error> {
    command(
        number,
        "set_constraint_value",
        json!({"target": {"kind": "constraint", "constraint": room.length_y},
            "value": length}),
    )
}

/// The check alone, on a room of exactly `width` by 1 in.
fn check(width: i64, spacing: i64) -> Result<(), Box<dyn Error>> {
    let (mut doc, _, space, _, kind) = room_doc()?;
    // A fixture 1 in across, so the count is the width in spacings.
    let size = &mut doc
        .element_types
        .get_mut(&kind)
        .ok_or("type")?
        .declared_dimensions;
    (size.width, size.depth) = (l(IN), l(IN));
    let room = doc.spaces.get_mut(&space).ok_or("space")?;
    room.boundary = [(0, 0), (width, 0), (width, IN), (0, IN)]
        .iter()
        .map(|&(x, y)| Point { x: l(x), y: l(y) })
        .collect();
    let spacing = PropertyValue::Length(l(spacing));
    let Action::ApplyOperator(args) = apply_op(
        "ceiling_light_grid",
        params(&[
            ("fixture", text(&kind.to_string())),
            ("spacing_x", spacing.clone()),
            ("spacing_y", spacing),
        ]),
        &[space],
    ) else {
        return Err("not an operator".into());
    };
    Ok(check_new_grid(&doc, &args)?)
}

#[test]
fn a_grid_at_the_limit_is_made_and_one_over_is_refused() -> Res {
    assert_eq!(MAX_GRID_LIGHTS, 1_000);
    check(1_000 * IN, IN)?;
    let why = check(1_001 * IN, IN).err().ok_or("made")?.to_string();
    assert!(why.contains("1001 lights"), "{why}");
    assert!(why.contains("the limit is 1000"), "{why}");
    // The smallest spacing on the grid that fits: 1001 in / 1001 = 1 in is
    // too small by one light.
    assert!(why.contains("is 0'-1 1/16\""), "{why}");
    check(1_001 * IN, IN + SIXTEENTH)?;
    Ok(())
}

#[test]
fn a_sixteenth_of_an_inch_is_refused_with_a_spacing_that_fits() -> Res {
    let room = lit_room()?;
    let why = refusal(&room.history, vec![grid(100, &room, SIXTEENTH)])?;
    assert!(why.contains("lights; the limit is 1000"), "{why}");
    assert!(why.len() < MAX_RESULT_BYTES);
    // The spacing it names fits, and the next smaller one does not.
    let fits = (1..1_000)
        .map(|k| k * SIXTEENTH)
        .find(|s| proposed(&room.history, vec![grid(100, &room, *s)]).is_ok())
        .ok_or("nothing fits")?;
    let named = format!("is {}", crate::units::format_length(l(fits)));
    assert!(why.ends_with(&named), "{why} / {named}");
    Ok(())
}

#[test]
fn a_room_that_grows_past_the_limit_is_refused() -> Res {
    let mut room = lit_room()?;
    let c = grid(100, &room, 6 * IN);
    let feature = feature_id(&c);
    run(&mut room.history, vec![c])?;
    let lights = |h: &History| {
        h.document()
            .features
            .get(&feature)
            .map(|f| f.children.len())
    };
    let before = lights(&room.history).ok_or("no grid")?;
    assert!(before > 500 && before <= 1_000, "{before}");
    proposed(&room.history, vec![resize(101, &room, 16 * FT)?])?;
    let why = refusal(&room.history, vec![resize(102, &room, 30 * FT)?])?;
    assert!(why.contains("the limit is 1000"), "{why}");
    assert_eq!(light_grid_warning(room.history.document(), feature), None);
    Ok(())
}

/// The app's Edit removes the grid and applies it again in one proposal.
#[test]
fn a_grid_edited_past_the_limit_is_refused() -> Res {
    let mut room = lit_room()?;
    let c = grid(100, &room, 12 * IN);
    let feature = feature_id(&c);
    run(&mut room.history, vec![c])?;
    let edit = vec![
        cmd(101, Action::RemoveOperator(RemoveOperator { feature })),
        grid(102, &room, IN),
    ];
    let why = refusal(&room.history, edit)?;
    assert!(why.contains("the limit is 1000"), "{why}");
    Ok(())
}

/// A log written before the limit still replays and says so; its room can be
/// made smaller and cannot grow.
#[test]
fn a_stored_grid_over_the_limit_loads_and_says_so() -> Res {
    let mut room = lit_room()?;
    let c = grid(100, &room, 4 * IN);
    let feature = feature_id(&c);
    room.history.apply_entry(&LogEntry {
        sequence: room.history.version() + 1,
        timestamp_ms: 0,
        actor: "test".into(),
        event: Event::Commit {
            commands: vec![c],
            demoted: Vec::new(),
            group: None,
        },
    })?;
    let doc = room.history.document();
    let stored = doc.features.get(&feature).ok_or("no grid")?.children.len();
    assert!(stored > 1_000, "{stored}");
    let warning = light_grid_warning(doc, feature).ok_or("silent")?;
    assert!(warning.contains("limit of 1000"), "{warning}");
    let entity = serde_json::to_string(&get_entity(
        doc,
        &EntityRequest {
            id: Some(feature),
            label: None,
            cursor: None,
        },
    )?)?;
    assert!(entity.contains(&warning), "{entity}");
    proposed(&room.history, vec![resize(101, &room, 13 * FT)?])?;
    refusal(&room.history, vec![resize(102, &room, 15 * FT)?])?;
    Ok(())
}
