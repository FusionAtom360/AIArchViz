use super::*;

pub(crate) fn schema_of<T: JsonSchema>() -> Value {
    serde_json::to_value(schemars::schema_for!(T)).unwrap_or(Value::Null)
}

/// The schema without `context`: the app supplies the view, not the agent.
fn without_context<T: JsonSchema>() -> Value {
    let mut schema = schema_of::<T>();
    if let Some(props) = schema.get_mut("properties").and_then(Value::as_object_mut) {
        props.remove("context");
    }
    if let Some(required) = schema.get_mut("required").and_then(Value::as_array_mut) {
        required.retain(|r| r != "context");
    }
    schema
}

/// The JSON Schema of a tool's arguments; `None` for a tool without a
/// backend.
pub fn input_schema(name: &str) -> Option<Value> {
    if !spec(name)?.backed {
        return None;
    }
    let mut schema = match name {
        "get_scene_summary" | "get_view_context" | "list_violations" | "required_parameters" => {
            schema_of::<CursorArgs>()
        }
        "asset_access" => schema_of::<access::AccessArgs>(),
        "get_entity" => schema_of::<EntityRequest>(),
        "find_entities" => schema_of::<FindRequest>(),
        "resolve_reference" => without_context::<ReferenceRequest>(),
        "resolve_direction" => without_context::<DirectionRequest>(),
        "measure" => schema_of::<MeasureRequest>(),
        "get_proposal" => schema_of::<ProposalPageArgs>(),
        "determining_dimensions" => schema_of::<DeterminingArgs>(),
        // Lengths as text and positions from named things (DEC-36).
        "propose_edit" => archviz_core::agent_propose_schema(),
        "discard_proposal" | "commit_proposal" => schema_of::<ProposalArgs>(),
        "undo" | "redo" => schema_of::<NoArgs>(),
        "apply_operator" => schema_of::<OperatorArgs>(),
        "export_dxf" | "export_scene_package" | "export_ifc" => schema_of::<ExportArgs>(),
        "search_assets" => schema_of::<acquire::SearchArgs>(),
        "fetch_asset" => schema_of::<acquire::FetchArgs>(),
        "request_purchase" => schema_of::<acquire::PurchaseArgs>(),
        _ => return acquire::material_schema(name),
    };
    // MCP wants an object schema at the root; a tagged enum has only oneOf.
    if let Some(root) = schema.as_object_mut() {
        root.entry("type").or_insert_with(|| json!("object"));
    }
    Some(schema)
}

/// The schema a client is shown (T-304c, Q-112). Some clients drop `$ref`,
/// `$defs` and a schema that is only a top-level `oneOf`, so the listed copy
/// has every reference inlined, a tool with variants lists the union of the
/// variants' properties, and `propose_edit` lists the command envelope with
/// each kind's arguments described in text. It is for listing only: calls are
/// validated against [`input_schema`], which is unchanged.
pub fn listed_schema(name: &str) -> Option<Value> {
    let full = input_schema(name)?;
    let defs = full.get("$defs").cloned().unwrap_or(Value::Null);
    let mut schema = if name == "propose_edit" {
        flatten_commands(full, &defs)
    } else {
        full
    };
    if let Some(root) = schema.as_object_mut() {
        root.remove("$defs");
    }
    let mut schema = inline(&schema, &defs, 0);
    flatten_variants(&mut schema);
    if let Some(root) = schema.as_object_mut() {
        root.entry("properties").or_insert_with(|| json!({}));
    }
    Some(schema)
}

/// The definition a `#/$defs/Name` reference names.
fn ref_name(node: &Value) -> Option<&str> {
    node.get("$ref")?.as_str()?.strip_prefix("#/$defs/")
}

/// `node` with every reference replaced by its definition. A reference's
/// sibling keywords (a description) are kept. Depth is bounded so a
/// recursive definition cannot loop; past the bound a reference becomes `{}`.
fn inline(node: &Value, defs: &Value, depth: usize) -> Value {
    match node {
        Value::Object(map) => {
            if let Some(name) = ref_name(node) {
                let mut out = match defs.get(name) {
                    Some(def) if depth < 16 => inline(def, defs, depth + 1),
                    _ => json!({}),
                };
                if let Some(out) = out.as_object_mut() {
                    for (k, v) in map {
                        if k != "$ref" {
                            out.insert(k.clone(), inline(v, defs, depth));
                        }
                    }
                }
                return out;
            }
            Value::Object(
                map.iter()
                    .filter(|(k, _)| k.as_str() != "$defs")
                    .map(|(k, v)| (k.clone(), inline(v, defs, depth)))
                    .collect(),
            )
        }
        Value::Array(items) => Value::Array(items.iter().map(|v| inline(v, defs, depth)).collect()),
        other => other.clone(),
    }
}

/// A one-line type for a property: a definition's name, `[T]` for an array,
/// or the JSON type.
fn brief(node: &Value) -> String {
    if let Some(name) = ref_name(node) {
        return name.to_string();
    }
    if let Some(any) = node.get("anyOf").or_else(|| node.get("oneOf")) {
        let parts: Vec<String> = any
            .as_array()
            .map(|a| a.iter().map(brief).collect())
            .unwrap_or_default();
        return parts.join("|");
    }
    match node.get("type") {
        Some(Value::String(t)) if t == "array" => {
            format!("[{}]", node.get("items").map_or("any".to_string(), brief))
        }
        Some(Value::String(t)) => t.clone(),
        Some(Value::Array(ts)) => ts
            .iter()
            .filter_map(Value::as_str)
            .collect::<Vec<_>>()
            .join("|"),
        _ => "any".to_string(),
    }
}

/// `{field* Type, other Type}` for an object schema: `*` marks required, and a
/// constant property shows as `name="value"`.
fn describe_object(node: &Value, uses: &mut Vec<String>) -> String {
    let required: Vec<&str> = node
        .get("required")
        .and_then(Value::as_array)
        .map(|r| r.iter().filter_map(Value::as_str).collect())
        .unwrap_or_default();
    let mut parts = Vec::new();
    if let Some(props) = node.get("properties").and_then(Value::as_object) {
        for (field, schema) in props {
            if let Some(c) = schema.get("const").and_then(Value::as_str) {
                parts.push(format!("{field}=\"{c}\""));
                continue;
            }
            collect_refs(schema, uses);
            let star = if required.contains(&field.as_str()) {
                "*"
            } else {
                ""
            };
            parts.push(format!("{field}{star} {}", brief(schema)));
        }
    }
    format!("{{{}}}", parts.join(", "))
}

/// The definition names `node` refers to, in order, once each.
fn collect_refs(node: &Value, uses: &mut Vec<String>) {
    match node {
        Value::Object(map) => {
            if let Some(name) = ref_name(node)
                && !uses.iter().any(|u| u == name)
            {
                uses.push(name.to_string());
            }
            map.values().for_each(|v| collect_refs(v, uses));
        }
        Value::Array(items) => items.iter().for_each(|v| collect_refs(v, uses)),
        _ => {}
    }
}

/// One line for a definition: an enum's values, an object's fields, a union's
/// variants, or the scalar type.
fn describe_def(def: &Value, uses: &mut Vec<String>) -> String {
    if let Some(values) = def.get("enum").and_then(Value::as_array) {
        return values
            .iter()
            .filter_map(Value::as_str)
            .collect::<Vec<_>>()
            .join("|");
    }
    let variants = def.get("oneOf").or_else(|| def.get("anyOf"));
    if let Some(variants) = variants.and_then(Value::as_array) {
        return variants
            .iter()
            .map(|v| describe_def(v, uses))
            .collect::<Vec<_>>()
            .join(" | ");
    }
    if def.get("properties").is_some() {
        return describe_object(def, uses);
    }
    match (def.get("type").and_then(Value::as_str), def.get("format")) {
        (Some(t), Some(Value::String(f))) => format!("{t} ({f})"),
        (Some(t), _) => t.to_string(),
        _ => "any".to_string(),
    }
}

/// `propose_edit`: the command list keeps its envelope (`kind`, `id`,
/// `idempotency_key`) and `args` becomes an object whose description lists,
/// from the full schema, each kind's arguments and the types they use.
fn flatten_commands(mut schema: Value, defs: &Value) -> Value {
    let Some(variants) = defs
        .get("Command")
        .and_then(|c| c.get("oneOf"))
        .and_then(Value::as_array)
    else {
        return schema;
    };
    let mut kinds = Vec::new();
    let mut lines = Vec::new();
    let mut uses = Vec::new();
    for variant in variants {
        let Some(kind) = variant["properties"]["kind"]["const"].as_str() else {
            continue;
        };
        let args = variant["properties"]["args"].clone();
        let body = match ref_name(&args).and_then(|n| defs.get(n)) {
            Some(def) if def.get("properties").is_some() => describe_object(def, &mut uses),
            // A command with two forms (create_wall).
            Some(def) if def.get("anyOf").is_some() => describe_def(def, &mut uses),
            _ => "{}".to_string(),
        };
        kinds.push(json!(kind));
        lines.push(format!("{kind}: {body}"));
    }
    // Definitions the lines use, and those they use in turn.
    let mut legend = Vec::new();
    let mut i = 0;
    while i < uses.len() {
        let name = uses[i].clone();
        i += 1;
        if name == "Command" {
            continue;
        }
        if let Some(def) = defs.get(&name) {
            let text = describe_def(def, &mut uses);
            legend.push(format!("{name} = {text}"));
        }
    }
    let description = format!(
        "The arguments of the command, an object. `*` marks a required field. Per kind:\n{}\nTypes:\n{}",
        lines.join("\n"),
        legend.join("\n")
    );
    let item = json!({
        "type": "object",
        "description": "One command (8.1).",
        "properties": {
            "kind": {"type": "string", "enum": kinds},
            "id": {"type": "string", "format": "uuid"},
            "idempotency_key": {"type": "string", "format": "uuid"},
            "args": {"type": "object", "description": description},
        },
        "required": ["kind", "id", "idempotency_key", "args"],
    });
    if let Some(commands) = schema
        .get_mut("properties")
        .and_then(|p| p.get_mut("commands"))
        .and_then(Value::as_object_mut)
    {
        commands.insert("items".to_string(), item);
    }
    schema
}

/// A root that is only a `oneOf` of objects with a constant discriminator
/// (`kind`, `operator`) becomes one object: the discriminator is a string
/// enum, the other properties are the union, and the description names each
/// variant's required fields.
fn flatten_variants(schema: &mut Value) {
    let Some(root) = schema.as_object_mut() else {
        return;
    };
    let Some(variants) = root.remove("oneOf").and_then(|v| v.as_array().cloned()) else {
        return;
    };
    let discriminator = ["kind", "operator"].into_iter().find(|d| {
        variants
            .iter()
            .all(|v| v["properties"][*d].get("const").is_some())
    });
    let Some(discriminator) = discriminator else {
        return;
    };
    let mut properties = serde_json::Map::new();
    let mut values = Vec::new();
    let mut notes = Vec::new();
    for variant in &variants {
        let value = variant["properties"][discriminator]["const"]
            .as_str()
            .unwrap_or("")
            .to_string();
        if let Some(props) = variant["properties"].as_object() {
            for (field, def) in props {
                if field != discriminator {
                    properties
                        .entry(field.clone())
                        .or_insert_with(|| def.clone());
                }
            }
        }
        let required: Vec<&str> = variant
            .get("required")
            .and_then(Value::as_array)
            .map(|r| r.iter().filter_map(Value::as_str).collect())
            .unwrap_or_default();
        let required: Vec<&str> = required
            .into_iter()
            .filter(|f| *f != discriminator)
            .collect();
        notes.push(format!(
            "{discriminator}=\"{value}\" requires {}",
            required.join(", ")
        ));
        values.push(json!(value));
    }
    properties.insert(
        discriminator.to_string(),
        json!({"type": "string", "enum": values}),
    );
    let lead = root
        .get("description")
        .and_then(Value::as_str)
        .map(|d| format!("{d} "))
        .unwrap_or_default();
    root.insert(
        "description".to_string(),
        json!(format!("{lead}Variants: {}.", notes.join("; "))),
    );
    root.insert("properties".to_string(), Value::Object(properties));
    root.insert("required".to_string(), json!([discriminator]));
    root.remove("title");
}
