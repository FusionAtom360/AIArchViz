//! The schema of an agent's arguments, and the walk that parses the lengths in them.

use super::*;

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

pub(super) fn reference(name: &str) -> Value {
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
    // Only the commands on the offered list (T-583, DEC-190).
    if let Some(all) = defs
        .get_mut("Command")
        .and_then(|d| d.get_mut("oneOf"))
        .and_then(Value::as_array_mut)
    {
        all.retain(|b| kind_of(b).is_some_and(|k| super::coverage::OFFERED.contains(&k)));
    }
    // The user states tile sizes (10.2, DEC-68): the agent's set_material
    // changes the category alone.
    defs.insert(
        "SetMaterial".into(),
        object(
            json!({"material": reference("Uuid"), "category": {"type": "string",
                "description": "Any text, such as wood, tile, stone, metal, fabric or paint; \
                    blank removes it."}}),
            &["material", "category"],
        ),
    );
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
    super::area::patch(defs);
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
pub(super) struct Walk<'a> {
    pub(super) doc: &'a Document,
    pub(super) defs: &'a Value,
}

impl Walk<'_> {
    /// `value` with every length parsed into nanometers.
    pub(super) fn value(&self, value: &Value, schema: &Value, path: &str) -> Result<Value> {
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
