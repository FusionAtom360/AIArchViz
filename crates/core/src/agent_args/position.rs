//! Positions an agent states: at coordinates, or from something named.

use super::*;

/// A resolved position: the coordinates it gives, and how it was stated.
pub(super) struct Position {
    pub(super) x: Option<i64>,
    pub(super) y: Option<i64>,
    /// The offsets from the anchor, when there is one.
    pub(super) offset: Option<(i64, i64)>,
    pub(super) note: String,
}

pub(super) fn add(a: i64, b: i64, path: &str) -> Result<i64> {
    a.checked_add(b)
        .map_or_else(|| refuse(path, "length out of range"), Ok)
}

/// `4'-0" north, 2'-0" west`: the parts that are not zero.
fn distances(east: i64, north: i64) -> String {
    let part = |v: i64, plus: &str, minus: &str| {
        let way = if v < 0 { minus } else { plus };
        (v != 0).then(|| {
            let size = Length::from_nanometers(v.saturating_abs());
            format!("{} {way}", crate::units::format_length(size))
        })
    };
    [part(north, "north", "south"), part(east, "east", "west")]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join(", ")
}

/// The deserialized form of a walked `Point`.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Given {
    at: Option<At>,
    from: Option<Uuid>,
    #[serde(default)]
    east: i64,
    #[serde(default)]
    north: i64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct At {
    x: Option<i64>,
    y: Option<i64>,
}

/// The coordinates of something a position may be measured from.
fn anchor(doc: &Document, id: Uuid) -> Option<(Option<i64>, Option<i64>)> {
    let nm = Length::nanometers;
    if let Some(n) = doc.nodes.get(&id) {
        return Some((Some(nm(n.x)), Some(nm(n.y))));
    }
    if let Some(d) = doc.datums.get(&id) {
        return Some(match d.geometry {
            DatumGeometry::Point { x, y } => (Some(nm(x)), Some(nm(y))),
            DatumGeometry::XLine { x } => (Some(nm(x)), None),
            DatumGeometry::YLine { y } => (None, Some(nm(y))),
        });
    }
    match &doc.occurrences.get(&id)?.placement {
        Placement::Floor { x, y, .. } | Placement::CeilingMounted { x, y, .. } => {
            Some((Some(nm(x.value)), Some(nm(y.value))))
        }
        Placement::WallMounted { .. } => None,
    }
}

pub(super) fn position(doc: &Document, value: &Value, path: &str) -> Result<Position> {
    let given = Given::deserialize(value).or_else(|e| refuse(path, e.to_string()))?;
    match (given.at, given.from) {
        (Some(at), None) => Ok(Position {
            x: at.x,
            y: at.y,
            offset: None,
            note: "position given as coordinates".to_string(),
        }),
        (None, Some(id)) => {
            let from = format!("{path}.from");
            let Some((x, y)) = anchor(doc, id) else {
                return refuse(&from, "name a node, a datum or a floor or ceiling item");
            };
            // An offset along an axis the anchor does not fix means nothing.
            if (x.is_none() && given.east != 0) || (y.is_none() && given.north != 0) {
                return refuse(&from, "a datum line only anchors one axis");
            }
            let name = crate::echo::name(doc, doc, id);
            let apart = distances(given.east, given.north);
            let note = if apart.is_empty() {
                format!("at {name}")
            } else {
                format!("{apart} of {name}")
            };
            Ok(Position {
                x: x.map(|x| add(x, given.east, path)).transpose()?,
                y: y.map(|y| add(y, given.north, path)).transpose()?,
                offset: Some((given.east, given.north)),
                note,
            })
        }
        _ => refuse(path, "give either `at` or `from`"),
    }
}

impl Position {
    pub(super) fn both(&self, path: &str) -> Result<(i64, i64)> {
        match (self.x, self.y) {
            (Some(x), Some(y)) => Ok((x, y)),
            _ => refuse(path, "needs both x and y"),
        }
    }

    /// The coordinate on `axis` ("x" or "y"). Anything said about the other
    /// axis is refused, not dropped.
    pub(super) fn along(&self, axis: &str, path: &str) -> Result<i64> {
        let (this, other) = if axis == "x" {
            (self.x, self.offset.map_or(self.y.is_some(), |o| o.1 != 0))
        } else {
            (self.y, self.offset.map_or(self.x.is_some(), |o| o.0 != 0))
        };
        match this {
            Some(v) if !other => Ok(v),
            _ => refuse(path, format!("give the {axis} coordinate only")),
        }
    }
}

// ---------------------------------------------------------------- commands

/// One command of the result and what its echo adds.
pub(super) type Resolved = (Value, Option<String>);

/// Takes `name` out of `args` as a position.
pub(super) fn take(
    doc: &Document,
    args: &mut Map<String, Value>,
    name: &str,
    path: &str,
) -> Result<Position> {
    let path = format!("{path}.{name}");
    match args.remove(name) {
        Some(v) => position(doc, &v, &path),
        None => refuse(&path, "is required"),
    }
}

/// Replaces the position at `args[name]` with `{x, y}`.
pub(super) fn point(
    doc: &Document,
    args: &mut Map<String, Value>,
    name: &str,
    path: &str,
) -> Result<String> {
    let p = take(doc, args, name, path)?;
    let (x, y) = p.both(&format!("{path}.{name}"))?;
    args.insert(name.to_string(), json!({"x": x, "y": y}));
    Ok(p.note)
}

/// The points of an explicit boundary at `args[name]`.
pub(super) fn boundary(
    doc: &Document,
    args: &mut Map<String, Value>,
    name: &str,
    path: &str,
) -> Result<Vec<String>> {
    let mut notes = Vec::new();
    let Some(points) = args
        .get_mut(name)
        .and_then(|b| b.get_mut("points"))
        .and_then(Value::as_array_mut)
    else {
        return Ok(notes);
    };
    for (i, value) in points.iter_mut().enumerate() {
        let at = format!("{path}.{name}.points[{i}]");
        let p = position(doc, value, &at)?;
        let (x, y) = p.both(&at)?;
        *value = json!({"x": x, "y": y});
        if !notes.contains(&p.note) {
            notes.push(p.note);
        }
    }
    Ok(notes)
}

pub(super) fn envelope(command: &Map<String, Value>, kind: &str, args: Value) -> Value {
    let mut out = command.clone();
    out.insert("kind".into(), kind.into());
    out.insert("args".into(), args);
    Value::Object(out)
}

/// A further command made from `command`, with ids derived from its own.
pub(super) fn derived(
    command: &Map<String, Value>,
    slot: &str,
    kind: &str,
    args: Value,
) -> (Value, Uuid) {
    let of = |field: &str| {
        let base = command
            .get(field)
            .and_then(|v| Uuid::deserialize(v).ok())
            .unwrap_or_else(|| Uuid::from_bytes([0; 16]));
        Uuid::derive(base, "agent", slot)
    };
    let key = of("idempotency_key");
    let value = json!({"id": of("id"), "idempotency_key": key, "kind": kind, "args": args});
    (value, key)
}

/// Marks a node coordinate Proposed: `create_node` holds no source (DEC-34).
pub(super) fn proposed_coordinate(
    command: &Map<String, Value>,
    slot: &str,
    node: Uuid,
    axis: &str,
    value: i64,
) -> Resolved {
    let args = json!({"target": {"kind": "node_coordinate", "node": node, "axis": axis},
        "value": value, "source": "proposed"});
    let (command, _) = derived(command, slot, "set_constraint_value", args);
    (command, None)
}
