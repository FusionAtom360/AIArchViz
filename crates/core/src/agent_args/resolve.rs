//! The commands one agent command stands for, with every position computed.

use super::*;

pub(super) fn resolve(
    doc: &Document,
    pending: &semantic::Pending,
    command: &Map<String, Value>,
    path: &str,
) -> Result<Vec<Resolved>> {
    let kind = command.get("kind").and_then(Value::as_str).unwrap_or("");
    let args = command.get("args").and_then(Value::as_object);
    let Some(mut args) = args.cloned() else {
        return refuse(path, "expected an object");
    };
    let args_path = format!("{path}.args");
    let mut notes: Vec<String> = Vec::new();
    match kind {
        "create_node" => return create_node(doc, command, args, &args_path),
        "create_wall" if args.contains_key("parallel_to") => {
            return parallel_wall(doc, command, &args, &args_path);
        }
        "create_datum" => {
            let at = format!("{args_path}.geometry");
            if let Some(g) = args.get_mut("geometry").and_then(Value::as_object_mut) {
                let p = take(doc, g, "position", &at)?;
                let at = format!("{at}.position");
                match g.get("kind").and_then(Value::as_str) {
                    Some("x_line") => {
                        let x = p.along("x", &at)?;
                        g.insert("x".into(), x.into());
                    }
                    Some("y_line") => {
                        let y = p.along("y", &at)?;
                        g.insert("y".into(), y.into());
                    }
                    _ => {
                        let (x, y) = p.both(&at)?;
                        g.insert("x".into(), x.into());
                        g.insert("y".into(), y.into());
                    }
                }
                notes.push(p.note);
            }
        }
        "create_space" => notes.push(point(doc, &mut args, "seed", &args_path)?),
        "set_space" if args.get("seed").is_some_and(|s| !s.is_null()) => {
            notes.push(point(doc, &mut args, "seed", &args_path)?);
        }
        "create_underlay" | "set_underlay_calibration" => {
            notes.push(point(doc, &mut args, "origin", &args_path)?);
        }
        "create_slab" | "create_ceiling" => {
            notes = boundary(doc, &mut args, "boundary", &args_path)?;
        }
        "create_roof" => notes = boundary(doc, &mut args, "footprint", &args_path)?,
        "place_occurrence" => place(doc, pending, &mut args, &args_path, &mut notes)?,
        "add_constraint" => fixed_value(doc, &mut args, &args_path, &mut notes)?,
        "set_constraint_value" => set_value(doc, &mut args, &args_path, &mut notes)?,
        _ => {}
    }
    let note = (!notes.is_empty()).then(|| notes.join("; "));
    Ok(vec![(envelope(command, kind, Value::Object(args)), note)])
}

fn create_node(
    doc: &Document,
    command: &Map<String, Value>,
    mut args: Map<String, Value>,
    path: &str,
) -> Result<Vec<Resolved>> {
    let p = take(doc, &mut args, "position", path)?;
    let (x, y) = p.both(&format!("{path}.position"))?;
    let node = envelope(command, "create_node", json!({"x": x, "y": y}));
    let mut out = vec![(node, Some(p.note.clone()))];
    if args.get("source").and_then(Value::as_str) == Some("proposed") {
        let key = command
            .get("idempotency_key")
            .and_then(|v| Uuid::deserialize(v).ok());
        let Some(key) = key else {
            return refuse(path, "idempotency_key is not a UUID");
        };
        let id = Uuid::derive(key, "command", "0");
        // Only what was estimated: both coordinates the user gave, or the
        // offsets from the anchor.
        let (east, north) = p.offset.map_or((true, true), |o| (o.0 != 0, o.1 != 0));
        if east {
            out.push(proposed_coordinate(command, "proposed_x", id, "x", x));
        }
        if north {
            out.push(proposed_coordinate(command, "proposed_y", id, "y", y));
        }
    }
    Ok(out)
}

fn place(
    doc: &Document,
    pending: &semantic::Pending,
    args: &mut Map<String, Value>,
    path: &str,
    notes: &mut Vec<String>,
) -> Result<()> {
    let uuid = |name: &str| args.get(name).and_then(|v| Uuid::deserialize(v).ok());
    let item = semantic::Item {
        storey: uuid("storey"),
        element_type: uuid("element_type"),
        overlap_allowed: args
            .get("overlap_allowed")
            .and_then(Value::as_bool)
            .unwrap_or(false),
    };
    let Some(placement) = args.get_mut("placement").and_then(Value::as_object_mut) else {
        return Ok(());
    };
    if placement.get("kind").and_then(Value::as_str) == Some("wall_mounted") {
        return Ok(());
    }
    let floor = placement.get("kind").and_then(Value::as_str) == Some("floor");
    if floor && semantic::uses(placement) {
        return semantic::floor(doc, pending, &item, placement, path, notes);
    }
    let path = format!("{path}.placement");
    let p = take(doc, placement, "position", &path)?;
    let (x, y) = p.both(&format!("{path}.position"))?;
    let source = placement
        .remove("source")
        .and_then(|v| Source::deserialize(&v).ok())
        .unwrap_or(Source::UserStated);
    for (name, v) in [("x", x), ("y", y)] {
        // A computed coordinate off the grid was not stated by anyone (5.3).
        let source = crate::grid::source_after_rewrite(source, Length::from_nanometers(v));
        placement.insert(name.into(), json!({"value": v, "source": source}));
    }
    notes.push(p.note);
    Ok(())
}

fn fixed_value(
    doc: &Document,
    args: &mut Map<String, Value>,
    path: &str,
    notes: &mut Vec<String>,
) -> Result<()> {
    let Some(kind) = args.get_mut("kind").and_then(Value::as_object_mut) else {
        return Ok(());
    };
    if kind.get("kind").and_then(Value::as_str) != Some("fixed") {
        return Ok(());
    }
    let path = format!("{path}.kind");
    let p = take(doc, kind, "value", &path)?;
    let path = format!("{path}.value");
    let axis = match kind.get("axis").and_then(Value::as_str) {
        Some("x") => "x",
        _ => "y",
    };
    kind.insert("value".into(), p.along(axis, &path)?.into());
    notes.push(format!("value from a position: {}", p.note));
    Ok(())
}

/// The axis whose coordinate `target` holds, when it holds a coordinate.
fn coordinate_axis(doc: &Document, target: &Value) -> Option<&'static str> {
    let named = |axis: Axis| match axis {
        Axis::X => "x",
        Axis::Y => "y",
    };
    match target.get("kind").and_then(Value::as_str)? {
        "node_coordinate" | "occurrence_coordinate" => {
            let axis = target.get("axis")?;
            Axis::deserialize(axis).ok().map(named)
        }
        "constraint" => {
            let id = target
                .get("constraint")
                .and_then(|v| Uuid::deserialize(v).ok())?;
            match doc.constraints.get(&id)?.kind {
                ConstraintKind::Fixed { axis, .. } => Some(named(axis)),
                _ => None,
            }
        }
        _ => None,
    }
}

fn set_value(
    doc: &Document,
    args: &mut Map<String, Value>,
    path: &str,
    notes: &mut Vec<String>,
) -> Result<()> {
    if let Some(delta) = args.remove("delta").filter(|d| !d.is_null()) {
        return resize(doc, args, &delta, path, notes);
    }
    let path = format!("{path}.value");
    if !args.contains_key("value") {
        return refuse(
            &path,
            "is required: give `value`, or `delta` for a distance",
        );
    }
    let axis = args.get("target").and_then(|t| coordinate_axis(doc, t));
    let is_position = args.get("value").is_some_and(Value::is_object);
    match (axis, is_position) {
        (None, false) => Ok(()),
        (None, true) => refuse(&path, "this dimension is a length, given as text"),
        (Some(_), false) => refuse(
            &path,
            "this dimension is a coordinate: give `at` or `from` a named thing",
        ),
        (Some(axis), true) => {
            let value = args.get("value").cloned().unwrap_or(Value::Null);
            let p = position(doc, &value, &path)?;
            args.insert("value".into(), p.along(axis, &path)?.into());
            notes.push(format!("value from a position: {}", p.note));
            Ok(())
        }
    }
}

/// A distance made longer by `delta` (shorter if negative): its sign is its
/// direction, so the length it stands for changes by the delta whichever way
/// it runs. Nothing is computed by the agent (P2; T-335).
fn resize(
    doc: &Document,
    args: &mut Map<String, Value>,
    delta: &Value,
    path: &str,
    notes: &mut Vec<String>,
) -> Result<()> {
    let at = format!("{path}.delta");
    if args.contains_key("value") {
        return refuse(&at, "give `value` or `delta`, not both");
    }
    let target = args.get("target");
    let id = (target.and_then(|t| t.get("kind")).and_then(Value::as_str) == Some("constraint"))
        .then(|| target.and_then(|t| t.get("constraint")))
        .flatten()
        .and_then(|v| Uuid::deserialize(v).ok());
    let current = id
        .and_then(|id| doc.constraints.get(&id))
        .and_then(|c| match c.kind {
            ConstraintKind::Distance { value, .. } => Some(value.nanometers()),
            _ => None,
        });
    let Some(current) = current else {
        return refuse(
            &at,
            "a delta resizes a distance between two things: name it as the target",
        );
    };
    let Some(delta) = delta.as_i64() else {
        return refuse(&at, "a length is given as text, for example \"2 ft\"");
    };
    let length = add(current.saturating_abs(), delta, &at)?;
    if length <= 0 {
        return refuse(&at, "the distance would be zero or reversed");
    }
    let value = if current < 0 { -length } else { length };
    args.insert("value".into(), value.into());
    // The user said the delta, not the length it works out to: a model's
    // `user_stated` is replaced; an approximate `proposed` is kept (T-339 a).
    if args.get("source").and_then(Value::as_str) != Some("proposed") {
        args.insert("source".into(), json!(Source::Derived));
    }
    notes.push(format!(
        "value from a delta of {} on {}",
        crate::units::format_length(Length::from_nanometers(delta)),
        crate::units::format_length(Length::from_nanometers(current.saturating_abs())),
    ));
    Ok(())
}

/// The offsets of a wall's faces from its reference line along the axis it is
/// offset on, lower first (6.1).
pub(super) fn faces(direction: Direction, left: i64, thickness: i64) -> (i64, i64) {
    // The left face is toward +y of a wall running +x, and toward -x of one
    // running +y.
    let sign = match direction {
        Direction::PosX | Direction::NegY => 1,
        Direction::NegX | Direction::PosY => -1,
    };
    let a = left.saturating_mul(sign);
    let b = thickness.saturating_sub(left).saturating_mul(-sign);
    (a.min(b), a.max(b))
}

pub(super) fn thickness_of(doc: &Document, wall: &Wall, path: &str) -> Result<i64> {
    let Some(set) = doc.layer_sets.get(&wall.layer_set) else {
        return refuse(path, "the named wall has no layers");
    };
    set.layers.iter().try_fold(0i64, |sum, l| {
        add(sum, l.thickness.value.nanometers(), path)
    })
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Beside {
    parallel_to: Uuid,
    side: String,
    distance: i64,
    measured: Option<String>,
    source: Option<Source>,
}

/// A new wall beside a named one, over the same span and in the same
/// direction, joined to nothing (Q-118 2 (a), 4 (a)).
fn parallel_wall(
    doc: &Document,
    command: &Map<String, Value>,
    args: &Map<String, Value>,
    path: &str,
) -> Result<Vec<Resolved>> {
    let given = Beside::deserialize(&Value::Object(args.clone()))
        .or_else(|e| refuse(path, e.to_string()))?;
    let at = format!("{path}.parallel_to");
    let Some(wall) = doc.walls.get(&given.parallel_to) else {
        return refuse(&at, "no such wall");
    };
    let (Some(a), Some(b)) = (doc.nodes.get(&wall.node_a), doc.nodes.get(&wall.node_b)) else {
        return refuse(&at, "the wall has no nodes");
    };
    if given.distance <= 0 {
        return refuse(&format!("{path}.distance"), "must be longer than zero");
    }
    let runs_x = matches!(wall.direction, Direction::PosX | Direction::NegX);
    let toward = match (runs_x, given.side.as_str()) {
        (true, "north") | (false, "east") => 1,
        (true, "south") | (false, "west") => -1,
        _ => {
            let (way, sides) = if runs_x {
                ("east to west", "north or south")
            } else {
                ("north to south", "east or west")
            };
            return refuse(
                &format!("{path}.side"),
                format!("the named wall runs {way}: say {sides}"),
            );
        }
    };
    let [(gypsum, _), (stud, _)] = catalog_materials(doc.project.id);
    let (layers, left) = interior_wall(gypsum, stud);
    let new_thickness = layers.iter().try_fold(0i64, |sum, l| {
        add(sum, l.thickness.value.nanometers(), path)
    })?;
    let old = faces(
        wall.direction,
        wall.left_extent.value.nanometers(),
        thickness_of(doc, wall, &at)?,
    );
    let new = faces(wall.direction, left.value.nanometers(), new_thickness);
    let line = if runs_x { a.y } else { a.x }.nanometers();
    let step = given.distance.saturating_mul(toward);
    let clear = given.measured.as_deref() != Some("centers");
    // From the old face on that side to the new face looking back, or center
    // to center.
    let (from, to) = if clear {
        if toward > 0 {
            (old.1, new.0)
        } else {
            (old.0, new.1)
        }
    } else {
        (
            old.0.saturating_add(old.1) / 2,
            new.0.saturating_add(new.1) / 2,
        )
    };
    let line = add(add(add(line, from, path)?, step, path)?, -to, path)?;

    let axis = if runs_x { "y" } else { "x" };
    let mut out = Vec::new();
    let mut ends = Vec::new();
    let mut marks = Vec::new();
    for (slot, end) in [("node_a", a), ("node_b", b)] {
        let (x, y) = if runs_x {
            (end.x.nanometers(), line)
        } else {
            (line, end.y.nanometers())
        };
        let (node, key) = derived(command, slot, "create_node", json!({"x": x, "y": y}));
        let id = Uuid::derive(key, "command", "0");
        out.push((node, None));
        ends.push(id);
        if given.source == Some(Source::Proposed) {
            marks.push(proposed_coordinate(
                command,
                &format!("{slot}_{axis}"),
                id,
                axis,
                line,
            ));
        }
    }
    out.append(&mut marks);
    let [start, end] = ends.as_slice() else {
        return refuse(path, "the wall has no nodes");
    };
    let args = json!({"storey": wall.storey, "node_a": start, "node_b": end,
        "direction": wall.direction, "function": "new"});
    let how = if clear {
        "clear distance face to face"
    } else {
        "on center"
    };
    let note = format!(
        "{} {} of {}, {how}",
        crate::units::format_length(Length::from_nanometers(given.distance)),
        given.side,
        wall.label,
    );
    out.push((envelope(command, "create_wall", args), Some(note)));
    Ok(out)
}
