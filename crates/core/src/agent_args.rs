//! What an agent's `propose_edit` holds, and the commands it stands for
//! (T-383, Q-118, DEC-36; spec P2).
//!
//! The agent writes every length as the user did, and places new things from
//! something named or at coordinates the user stated. Core parses the text,
//! computes the geometry and returns ordinary commands: the log, the CLI and
//! stored commands keep integer nanometers.
//!
//! [`agent_propose_schema`] is the command schema with those argument forms.
//! [`agent_commands`] walks the arguments along that schema, parsing every
//! length, then computes positions.

use std::fmt;

use serde::Deserialize;
use serde_json::{Map, Value, json};

mod semantic;

use crate::command::Command;
use crate::create::catalog_materials;
use crate::defaults::interior_wall;
use crate::document::{
    Axis, ConstraintKind, DatumGeometry, DeclaredDimensions, Direction, Document, Placement,
    Source, Wall,
};
use crate::identity::Uuid;
use crate::length::Length;
use crate::units::{InputContext, parse_length};

/// The commands an agent's arguments stand for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgentCommands {
    /// With every length in nanometers and every position computed.
    pub commands: Vec<Command>,
    /// For each command, what its echo adds about how it was stated.
    pub notes: Vec<Option<String>>,
}

/// Why an argument was refused. `path` names it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgentArgError {
    pub path: String,
    pub why: String,
}

impl fmt::Display for AgentArgError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.path, self.why)
    }
}

impl std::error::Error for AgentArgError {}

type Result<T> = std::result::Result<T, AgentArgError>;

fn refuse<T>(path: &str, why: impl Into<String>) -> Result<T> {
    Err(AgentArgError {
        path: path.to_string(),
        why: why.into(),
    })
}

// ------------------------------------------------------------------ schema

#[derive(schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
#[allow(dead_code)]
struct ProposeArgs {
    commands: Vec<Command>,
    /// The id of a pending proposal these commands follow. They are checked
    /// against the project as that proposal would leave it, and can be
    /// confirmed and committed only after it. Leave null for a proposal that
    /// needs nothing pending.
    after: Option<Uuid>,
}

fn reference(name: &str) -> Value {
    json!({"$ref": format!("#/$defs/{name}")})
}

fn object(properties: Value, required: &[&str]) -> Value {
    json!({"type": "object", "properties": properties, "required": required,
        "additionalProperties": false})
}

/// The JSON Schema of an agent's `propose_edit` arguments.
pub fn agent_propose_schema() -> Value {
    let mut schema =
        serde_json::to_value(schemars::schema_for!(ProposeArgs)).unwrap_or(Value::Null);
    if let Some(defs) = schema.get_mut("$defs").and_then(Value::as_object_mut) {
        patch(defs);
    }
    schema
}

/// Replaces every definition that holds a coordinate or an integer length.
fn patch(defs: &mut Map<String, Value>) {
    // The user imports textures, with their license and packaging permission
    // (10.4, T-513b); the agent is not offered that command.
    if let Some(all) = defs
        .get_mut("Command")
        .and_then(|d| d.get_mut("oneOf"))
        .and_then(Value::as_array_mut)
    {
        all.retain(|b| kind_of(b) != Some("import_material"));
    }
    defs.insert(
        "Length".into(),
        json!({"type": "string", "description":
            "A length as the user wrote it, for example \"5 ft 6 in\", \"4'\" or \"-2'\"."}),
    );
    let length = || reference("Length");
    let uuid = || reference("Uuid");
    let source = || json!({"anyOf": [reference("Source"), {"type": "null"}]});
    defs.insert(
        "Point".into(),
        json!({"anyOf": [
            object(json!({"at": object(json!({"x": length(), "y": length()}), &[])}), &["at"]),
            object(json!({"from": uuid(), "east": length(), "north": length()}), &["from"]),
        ]}),
    );
    defs.insert(
        "CreateNode".into(),
        object(
            json!({"position": reference("Point"), "source": source()}),
            &["position"],
        ),
    );
    let geometry = |kind: &str| {
        object(
            json!({"kind": {"type": "string", "const": kind}, "position": reference("Point")}),
            &["kind", "position"],
        )
    };
    defs.insert(
        "DatumGeometry".into(),
        json!({"oneOf": [geometry("point"), geometry("x_line"), geometry("y_line")]}),
    );

    // The floor and ceiling placements take one position.
    for branch in branches(defs.get_mut("Placement")) {
        let Some(props) = branch.get_mut("properties").and_then(Value::as_object_mut) else {
            continue;
        };
        if props.remove("x").is_none() {
            continue;
        }
        props.remove("y");
        props.insert("position".into(), reference("Point"));
        props.insert("source".into(), source());
        let floor = kind_of(branch) == Some("floor");
        if floor && let Some(props) = branch.get_mut("properties").and_then(Value::as_object_mut) {
            semantic_properties(props);
        }
        if let Some(required) = branch.get_mut("required").and_then(Value::as_array_mut) {
            required.retain(|r| r != "x" && r != "y");
            // A floor item may be placed by its surroundings instead.
            if !floor {
                required.push("position".into());
            }
        }
    }
    // A move is by a distance, never to a coordinate.
    if let Some(motion) = defs.get_mut("Motion").and_then(Value::as_object_mut) {
        motion.insert(
            "description".into(),
            "How far a move goes: a signed distance along the axis.".into(),
        );
        if let Some(branches) = motion.get_mut("oneOf").and_then(Value::as_array_mut) {
            branches.retain(|b| kind_of(b) == Some("delta"));
        }
    }
    // A Fixed value is a coordinate; a set value is one when its target is.
    for branch in branches(defs.get_mut("ConstraintKind")) {
        if kind_of(branch) == Some("fixed")
            && let Some(props) = branch.get_mut("properties").and_then(Value::as_object_mut)
        {
            props.insert("value".into(), reference("Point"));
        }
    }
    if let Some(def) = defs.get_mut("SetConstraintValue") {
        if let Some(props) = def.get_mut("properties").and_then(Value::as_object_mut) {
            props.insert(
                "value".into(),
                json!({"anyOf": [length(), reference("Point")]}),
            );
            props.insert(
                "delta".into(),
                json!({"anyOf": [length(), {"type": "null"}], "description":
                    "Instead of `value`, on a distance between two things: how much longer it \
                     becomes, as the user said it (\"2 ft\"); negative for shorter. Core works \
                     out the new length. Leave `value` out."}),
            );
        }
        if let Some(required) = def.get_mut("required").and_then(Value::as_array_mut) {
            required.retain(|r| r != "value");
        }
    }
    if let Some(between) = defs.remove("CreateWall") {
        let beside = object(
            json!({
                "parallel_to": uuid(),
                "side": {"type": "string", "enum": ["north", "south", "east", "west"]},
                "distance": length(),
                "measured": {"type": "string", "enum": ["clear", "centers"]},
                "source": source(),
            }),
            &["parallel_to", "side", "distance"],
        );
        defs.insert("CreateWall".into(), json!({"anyOf": [between, beside]}));
    }
}

/// How a floor item may be placed by its surroundings (T-328). Each axis
/// takes one statement: `position`, or one of these.
fn semantic_properties(props: &mut Map<String, Value>) {
    let sides = json!({"type": "string", "enum": ["north", "south", "east", "west"],
        "description": "Which face of the target the item is on: the face that looks this way \
            (a wall's face on that side, an item's edge on that side). A wall runs along one \
            axis, so only its two long sides are named."});
    let target = || {
        json!({"anyOf": [reference("Uuid")],
            "description": "A wall or an item (floor or ceiling), by id."})
    };
    props.insert(
        "against".into(),
        json!({"type": "array", "description":
            "The item touches a face: it lies on that side with its edge on the face. It fixes \
             one axis (east or west: x; north or south: y). Never give coordinates for it.",
            "items": object(json!({"target": target(), "side": sides.clone()}),
                &["target", "side"])}),
    );
    props.insert(
        "gap_from".into(),
        json!({"type": "array", "description":
            "The item lies on a side of a face with this clear distance between them, as the \
             user said it (\"3 ft\"). It fixes one axis. Zero or more; to touch, use `against`.",
            "items": object(json!({"target": target(), "side": sides,
                "distance": reference("Length")}), &["target", "side", "distance"])}),
    );
    props.insert(
        "centered_on".into(),
        object(
            json!({"target": target(), "axis": {"type": "string", "enum": ["x", "y"]}}),
            &["target", "axis"],
        ),
    );
    if let Some(centered) = props.get_mut("centered_on").and_then(Value::as_object_mut) {
        centered.insert(
            "description".into(),
            "The item's middle is on the middle of the target along this axis (x runs east-west). \
             It fixes that axis."
                .into(),
        );
    }
    props.insert(
        "anchor".into(),
        json!({"type": "string", "enum": ["center", "north_edge", "south_edge", "east_edge",
            "west_edge", "north_east_corner", "north_west_corner", "south_east_corner",
            "south_west_corner"],
            "description": "With `position`: which part of the item the position names. The \
            default is its center. An edge names that edge's middle along the other axis."}),
    );
}

/// The `kind` a branch of a tagged union is for.
fn kind_of(branch: &Value) -> Option<&str> {
    branch.pointer("/properties/kind/const")?.as_str()
}

fn branches(def: Option<&mut Value>) -> impl Iterator<Item = &mut Value> {
    def.and_then(|d| d.get_mut("oneOf"))
        .and_then(Value::as_array_mut)
        .into_iter()
        .flatten()
}

// -------------------------------------------------------------------- walk

fn ref_name(schema: &Value) -> Option<&str> {
    schema.get("$ref")?.as_str()?.strip_prefix("#/$defs/")
}

fn choices(schema: &Value) -> Option<&Vec<Value>> {
    schema
        .get("oneOf")
        .or_else(|| schema.get("anyOf"))?
        .as_array()
}

fn is_type(value: &Value, name: &str) -> bool {
    match name {
        "null" => value.is_null(),
        "object" => value.is_object(),
        "array" => value.is_array(),
        "string" => value.is_string(),
        "boolean" => value.is_boolean(),
        "integer" | "number" => value.is_number(),
        _ => true,
    }
}

/// Whether `value` is meant as this form. A constant property decides alone,
/// so that a fault further in is reported where it is.
fn fits(value: &Value, schema: &Value, defs: &Value) -> bool {
    if let Some(name) = ref_name(schema) {
        // A number where text is wanted is still a length: the walk says so.
        if name == "Length" {
            return value.is_string() || value.is_number();
        }
        return defs.get(name).is_some_and(|d| fits(value, d, defs));
    }
    if let Some(any) = choices(schema) {
        return any.iter().any(|s| fits(value, s, defs));
    }
    if let Some(c) = schema.get("const") {
        return value == c;
    }
    let typed = match schema.get("type") {
        Some(Value::String(t)) => is_type(value, t),
        Some(Value::Array(ts)) => ts
            .iter()
            .filter_map(Value::as_str)
            .any(|t| is_type(value, t)),
        _ => true,
    };
    if !typed {
        return false;
    }
    let (Some(map), Some(props)) = (
        value.as_object(),
        schema.get("properties").and_then(Value::as_object),
    ) else {
        return true;
    };
    let constants: Vec<(&String, &Value)> = props
        .iter()
        .filter_map(|(k, p)| Some((k, p.get("const")?)))
        .collect();
    if constants.is_empty() {
        required(schema).all(|r| map.contains_key(r))
    } else {
        constants.iter().all(|(k, c)| map.get(*k) == Some(*c))
    }
}

fn required(schema: &Value) -> impl Iterator<Item = &str> {
    schema
        .get("required")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
}

/// The caller's unit and the schema definitions.
struct Walk<'a> {
    doc: &'a Document,
    defs: &'a Value,
}

impl Walk<'_> {
    /// `value` with every length parsed into nanometers.
    fn value(&self, value: &Value, schema: &Value, path: &str) -> Result<Value> {
        if let Some(name) = ref_name(schema) {
            if name == "Length" {
                return self.length(value, path);
            }
            return match self.defs.get(name) {
                Some(def) => self.value(value, def, path),
                None => Ok(value.clone()),
            };
        }
        if let Some(any) = choices(schema) {
            return match any.iter().find(|s| fits(value, s, self.defs)) {
                Some(s) => self.value(value, s, path),
                None => refuse(path, "not one of the accepted forms"),
            };
        }
        match value {
            Value::Object(map) => self.object(map, schema, path),
            Value::Array(items) => {
                let item = schema.get("items").unwrap_or(&Value::Null);
                items
                    .iter()
                    .enumerate()
                    .map(|(i, v)| self.value(v, item, &format!("{path}[{i}]")))
                    .collect::<Result<Vec<_>>>()
                    .map(Value::Array)
            }
            other => Ok(other.clone()),
        }
    }

    fn object(&self, map: &Map<String, Value>, schema: &Value, path: &str) -> Result<Value> {
        let props = schema.get("properties").and_then(Value::as_object);
        let extra = schema.get("additionalProperties");
        if let Some(missing) = required(schema).find(|r| !map.contains_key(*r)) {
            return refuse(&format!("{path}.{missing}"), "is required");
        }
        let mut out = Map::new();
        for (key, v) in map {
            let at = format!("{path}.{key}");
            let converted = match (props.and_then(|p| p.get(key)), extra) {
                (Some(s), _) => self.value(v, s, &at)?,
                (None, Some(Value::Bool(false))) => return refuse(&at, "is not an argument here"),
                (None, Some(s @ Value::Object(_))) => self.value(v, s, &at)?,
                (None, _) => v.clone(),
            };
            out.insert(key.clone(), converted);
        }
        Ok(Value::Object(out))
    }

    fn length(&self, value: &Value, path: &str) -> Result<Value> {
        let Some(text) = value.as_str() else {
            return refuse(path, "a length is given as text, for example \"5 ft 6 in\"");
        };
        match parse_length(text, InputContext::User, self.doc.project.default_unit) {
            Ok(parsed) => Ok(json!(parsed.length.nanometers())),
            Err(e) => refuse(path, e.to_string()),
        }
    }
}

// --------------------------------------------------------------- positions

/// A resolved position: the coordinates it gives, and how it was stated.
struct Position {
    x: Option<i64>,
    y: Option<i64>,
    /// The offsets from the anchor, when there is one.
    offset: Option<(i64, i64)>,
    note: String,
}

fn add(a: i64, b: i64, path: &str) -> Result<i64> {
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
        Placement::Floor { x, y, .. } | Placement::CeilingMounted { x, y } => {
            Some((Some(nm(x.value)), Some(nm(y.value))))
        }
        Placement::WallMounted { .. } => None,
    }
}

fn position(doc: &Document, value: &Value, path: &str) -> Result<Position> {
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
    fn both(&self, path: &str) -> Result<(i64, i64)> {
        match (self.x, self.y) {
            (Some(x), Some(y)) => Ok((x, y)),
            _ => refuse(path, "needs both x and y"),
        }
    }

    /// The coordinate on `axis` ("x" or "y"). Anything said about the other
    /// axis is refused, not dropped.
    fn along(&self, axis: &str, path: &str) -> Result<i64> {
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
type Resolved = (Value, Option<String>);

/// Takes `name` out of `args` as a position.
fn take(doc: &Document, args: &mut Map<String, Value>, name: &str, path: &str) -> Result<Position> {
    let path = format!("{path}.{name}");
    match args.remove(name) {
        Some(v) => position(doc, &v, &path),
        None => refuse(&path, "is required"),
    }
}

/// Replaces the position at `args[name]` with `{x, y}`.
fn point(doc: &Document, args: &mut Map<String, Value>, name: &str, path: &str) -> Result<String> {
    let p = take(doc, args, name, path)?;
    let (x, y) = p.both(&format!("{path}.{name}"))?;
    args.insert(name.to_string(), json!({"x": x, "y": y}));
    Ok(p.note)
}

/// The points of an explicit boundary at `args[name]`.
fn boundary(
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

fn envelope(command: &Map<String, Value>, kind: &str, args: Value) -> Value {
    let mut out = command.clone();
    out.insert("kind".into(), kind.into());
    out.insert("args".into(), args);
    Value::Object(out)
}

/// A further command made from `command`, with ids derived from its own.
fn derived(command: &Map<String, Value>, slot: &str, kind: &str, args: Value) -> (Value, Uuid) {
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
fn proposed_coordinate(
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

fn resolve(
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
fn faces(direction: Direction, left: i64, thickness: i64) -> (i64, i64) {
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

fn thickness_of(doc: &Document, wall: &Wall, path: &str) -> Result<i64> {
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

/// The commands `commands` stands for in `doc`.
pub fn agent_commands(doc: &Document, commands: &[Value]) -> Result<AgentCommands> {
    let schema = agent_propose_schema();
    let defs = schema.get("$defs").unwrap_or(&Value::Null);
    let walk = Walk { doc, defs };
    let command_schema = reference("Command");
    let mut out = AgentCommands {
        commands: Vec::new(),
        notes: Vec::new(),
    };
    // The sizes of element types this proposal creates, for placing them.
    let mut pending = semantic::Pending::new();
    for (i, command) in commands.iter().enumerate() {
        let path = format!("commands[{i}]");
        let walked = walk.value(command, &command_schema, &path)?;
        let Some(walked) = walked.as_object() else {
            return refuse(&path, "expected an object");
        };
        if walked.get("kind").and_then(Value::as_str) == Some("create_element_type") {
            let dims = walked
                .get("args")
                .and_then(|a| a.get("declared_dimensions"))
                .and_then(|d| DeclaredDimensions::deserialize(d).ok());
            let key = walked
                .get("idempotency_key")
                .and_then(|v| Uuid::deserialize(v).ok());
            if let (Some(dims), Some(key)) = (dims, key) {
                pending.add_type(Uuid::derive(key, "command", "0"), dims);
            }
        }
        let key = walked
            .get("idempotency_key")
            .and_then(|v| Uuid::deserialize(v).ok());
        for (value, note) in resolve(doc, &pending, walked, &path)? {
            // A floor item placed here is a target for the commands after it.
            if let (Some(key), Some("place_occurrence"), Some(args)) = (
                key,
                value.get("kind").and_then(Value::as_str),
                value.get("args").and_then(Value::as_object),
            ) {
                // Named by the command's own `id`, which the agent knows
                // before the call (T-338 b); the item's id follows from its
                // key and is not known until the result.
                let own = walked.get("id").and_then(|v| Uuid::deserialize(v).ok());
                for name in [own, Some(Uuid::derive(key, "command", "0"))]
                    .into_iter()
                    .flatten()
                {
                    pending.add_item(doc, name, args);
                }
            }
            let command = Command::deserialize(value).or_else(|e| refuse(&path, e.to_string()))?;
            out.commands.push(command);
            out.notes.push(note);
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests;
