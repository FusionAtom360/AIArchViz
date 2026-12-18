//! The diff between two documents, and the flags on it.

use super::*;

fn json(doc: &Document) -> Result<Value, ProposeError> {
    serde_json::to_value(doc).map_err(|e| ProposeError::Json(CanonicalError::Json(e.to_string())))
}

/// The JSON Schema of the document, through which Lengths are found.
pub(crate) fn document_schema() -> Result<Value, ProposeError> {
    serde_json::to_value(schemars::schema_for!(Document))
        .map_err(|e| ProposeError::Json(CanonicalError::Json(e.to_string())))
}

/// The schema of one entity of the collection `key`.
pub(crate) fn entity_schema(root: &Value, key: &str) -> Value {
    root.get("properties")
        .and_then(|p| p.get(key))
        .and_then(|f| f.get("additionalProperties"))
        .cloned()
        .unwrap_or(Value::Null)
}

/// One entry per changed entity, ordered by collection then id (Q-36).
pub(crate) fn diff_documents(
    base: &Document,
    after: &Document,
) -> Result<Vec<DiffEntry>, ProposeError> {
    let (a, b) = (json(base)?, json(after)?);
    let root = document_schema()?;
    let empty = serde_json::Map::new();
    let (am, bm) = (
        a.as_object().unwrap_or(&empty),
        b.as_object().unwrap_or(&empty),
    );
    let keys: BTreeSet<&String> = am.keys().chain(bm.keys()).collect();
    let mut out = Vec::new();
    for key in keys {
        let field_schema = root
            .get("properties")
            .and_then(|p| p.get(key))
            .cloned()
            .unwrap_or(Value::Null);
        let mut push = |id: Option<Uuid>, x: Option<&Value>, y: Option<&Value>, schema: &Value| {
            if x == y {
                return;
            }
            let change = match (x, y) {
                (None, Some(_)) => Change::Added,
                (Some(_), None) => Change::Removed,
                _ => Change::Changed,
            };
            let mut paths = Vec::new();
            if let (Some(x), Some(y)) = (x, y) {
                changed_paths(x, y, "", &mut paths);
            }
            out.push(DiffEntry {
                collection: key.clone(),
                id,
                change,
                before: x.cloned(),
                after: y.cloned(),
                before_display: x.map(|v| display(v, schema, &root)),
                after_display: y.map(|v| display(v, schema, &root)),
                changed_paths: paths,
            });
        };
        if COLLECTIONS.contains(&key.as_str()) {
            let entity_schema = entity_schema(&root, key);
            let (xa, ya) = (
                am.get(key).and_then(Value::as_object).unwrap_or(&empty),
                bm.get(key).and_then(Value::as_object).unwrap_or(&empty),
            );
            let ids: BTreeSet<&String> = xa.keys().chain(ya.keys()).collect();
            for id in ids {
                let uuid: Option<Uuid> = serde_json::from_value(Value::String(id.clone())).ok();
                push(uuid, xa.get(id), ya.get(id), &entity_schema);
            }
        } else {
            push(None, am.get(key), bm.get(key), &field_schema);
        }
    }
    Ok(out)
}

/// JSON pointers of every `{source: "proposed", value}` object in `v`.
fn proposed_paths(v: &Value, at: &str, out: &mut Vec<String>) {
    match v {
        Value::Object(map) => {
            if map.get("source").and_then(Value::as_str) == Some("proposed")
                && map.contains_key("value")
            {
                out.push(at.to_string());
            }
            for (k, x) in map {
                proposed_paths(x, &format!("{at}/{k}"), out);
            }
        }
        Value::Array(items) => {
            for (i, x) in items.iter().enumerate() {
                proposed_paths(x, &format!("{at}/{i}"), out);
            }
        }
        _ => {}
    }
}

/// ProposedValue flags, sorted, then ExistingConditionEdit flags in diff
/// order (collection, then id), each with the baseline values (6.7) of the
/// entity's changed paths.
pub(super) fn flags(
    base: &Document,
    after: &Document,
    baseline: &Document,
    diff: &[DiffEntry],
) -> Result<Vec<Flag>, ProposeError> {
    let existing = |wall: &Uuid| {
        [base, after].iter().any(|d| {
            d.walls
                .get(wall)
                .is_some_and(|w| w.function == Function::Existing)
        })
    };
    let mut proposed = BTreeSet::new();
    let mut edits = Vec::new();
    // The baseline as JSON and the schema, made only when first needed.
    let mut baseline_json: Option<(Value, Value)> = None;
    for d in diff {
        if let (Some(after_value), true) = (&d.after, d.change != Change::Removed) {
            let mut paths = Vec::new();
            match d.collection.as_str() {
                // These keep the source beside the value (DEC-34).
                "nodes" | "constraints" => {
                    for (path, _) in crate::params::proposed_values(&d.collection, after_value) {
                        let source = match path.as_str() {
                            "/x" => "/x_source",
                            "/y" => "/y_source",
                            _ => "/source",
                        };
                        let changed = |p: &str| d.changed_paths.iter().any(|c| c == p);
                        if d.change == Change::Added || changed(source) || changed(&path) {
                            proposed.insert((d.collection.clone(), d.id, path));
                        }
                    }
                }
                _ => proposed_paths(after_value, "", &mut paths),
            }
            for p in paths {
                let touched = d.change == Change::Added
                    || d.changed_paths
                        .iter()
                        .any(|c| c == &p || c.starts_with(&format!("{p}/")));
                if touched {
                    proposed.insert((d.collection.clone(), d.id, p));
                }
            }
        }
        let Some(id) = d.id else { continue };
        let on_existing = match d.collection.as_str() {
            "walls" => existing(&id),
            // A node that ends an existing wall is that wall's position.
            "nodes" => [base, after].iter().any(|doc| {
                doc.walls
                    .values()
                    .any(|w| (w.node_a == id || w.node_b == id) && w.function == Function::Existing)
            }),
            "openings" => [base, after]
                .iter()
                .any(|doc| doc.openings.get(&id).is_some_and(|o| existing(&o.host))),
            "occurrences" => [base, after].iter().any(|doc| {
                doc.occurrences
                    .get(&id)
                    .is_some_and(|o| match &o.placement {
                        Placement::WallMounted { wall, .. } => existing(wall),
                        _ => false,
                    })
            }),
            _ => false,
        };
        let is_wall_edit =
            !matches!(d.collection.as_str(), "walls" | "nodes") || d.change != Change::Added;
        if on_existing && is_wall_edit {
            let mut values = Vec::new();
            if !d.changed_paths.is_empty() {
                let (json_baseline, root) = match baseline_json.take() {
                    Some(made) => made,
                    None => (json(baseline)?, document_schema()?),
                };
                let entity = serde_json::to_value(id)
                    .ok()
                    .and_then(|key| {
                        json_baseline
                            .get(&d.collection)
                            .and_then(|c| c.get(key.as_str()?))
                    })
                    .cloned();
                let shown = entity
                    .as_ref()
                    .map(|v| display(v, &entity_schema(&root, &d.collection), &root));
                for path in &d.changed_paths {
                    values.push(BaselineValue {
                        path: path.clone(),
                        value: entity.as_ref().and_then(|v| v.pointer(path)).cloned(),
                        display: shown.as_ref().and_then(|v| v.pointer(path)).cloned(),
                    });
                }
                baseline_json = Some((json_baseline, root));
            }
            edits.push(Flag::ExistingConditionEdit {
                collection: d.collection.clone(),
                id,
                baseline: values,
            });
        }
    }
    let mut out: Vec<Flag> = proposed
        .into_iter()
        .map(|(collection, id, path)| Flag::ProposedValue {
            collection,
            id,
            path,
        })
        .collect();
    out.extend(edits);
    Ok(out)
}

/// The document's entity maps, keyed by id; every other field is a singleton.
pub(crate) const COLLECTIONS: &[&str] = &[
    "assets",
    "camera_bookmarks",
    "ceilings",
    "constraints",
    "coverings",
    "datums",
    "element_types",
    "features",
    "layer_sets",
    "materials",
    "nodes",
    "occurrences",
    "openings",
    "roofs",
    "slabs",
    "spaces",
    "storeys",
    "underlays",
    "variant_slots",
    "walls",
];

/// JSON pointers of every value that differs between `a` and `b`.
/// `key` as one token of a JSON pointer.
fn pointer_token(key: &str) -> String {
    key.replace('~', "~0").replace('/', "~1")
}

pub(super) fn changed_paths(a: &Value, b: &Value, at: &str, out: &mut Vec<String>) {
    match (a, b) {
        (Value::Object(x), Value::Object(y)) => {
            let keys: BTreeSet<&String> = x.keys().chain(y.keys()).collect();
            for k in keys {
                let path = format!("{at}/{}", pointer_token(k));
                match (x.get(k), y.get(k)) {
                    (Some(p), Some(q)) => changed_paths(p, q, &path, out),
                    _ => out.push(path),
                }
            }
        }
        (Value::Array(x), Value::Array(y)) if x.len() == y.len() => {
            for (i, (p, q)) in x.iter().zip(y).enumerate() {
                changed_paths(p, q, &format!("{at}/{i}"), out);
            }
        }
        _ if a != b => out.push(at.to_string()),
        _ => {}
    }
}

/// `value` with every Length (found through `schema`) shown in feet and inches.
pub(super) fn display(value: &Value, schema: &Value, root: &Value) -> Value {
    map_lengths(value, schema, root, "", &mut |_, nm| {
        Value::String(format_length(Length::from_nanometers(nm)))
    })
}

/// `value` with every Length (found through `schema`) replaced by what
/// `f` gives for its JSON pointer and nanometers. `at` points to `value`.
pub(crate) fn map_lengths(
    value: &Value,
    schema: &Value,
    root: &Value,
    at: &str,
    f: &mut dyn FnMut(&str, i64) -> Value,
) -> Value {
    if let Some(name) = schema
        .get("$ref")
        .and_then(Value::as_str)
        .and_then(|r| r.strip_prefix("#/$defs/"))
    {
        if name == "Length"
            && let Some(n) = value.as_i64()
        {
            return f(at, n);
        }
        if let Some(def) = root.get("$defs").and_then(|d| d.get(name)) {
            return map_lengths(value, def, root, at, f);
        }
        return value.clone();
    }
    for key in ["anyOf", "oneOf"] {
        if let Some(branches) = schema.get(key).and_then(Value::as_array) {
            let pick = branches.iter().find(|b| matches_branch(value, b, root));
            return pick.map_or_else(|| value.clone(), |b| map_lengths(value, b, root, at, f));
        }
    }
    match value {
        Value::Object(map) => {
            let props = schema.get("properties");
            let extra = schema.get("additionalProperties").filter(|v| v.is_object());
            Value::Object(
                map.iter()
                    .map(|(k, v)| {
                        let sub = props.and_then(|p| p.get(k)).or(extra);
                        let path = format!("{at}/{}", pointer_token(k));
                        (
                            k.clone(),
                            sub.map_or_else(|| v.clone(), |s| map_lengths(v, s, root, &path, f)),
                        )
                    })
                    .collect(),
            )
        }
        Value::Array(items) => {
            let sub = schema.get("items");
            Value::Array(
                items
                    .iter()
                    .enumerate()
                    .map(|(i, v)| {
                        let path = format!("{at}/{i}");
                        sub.map_or_else(|| v.clone(), |s| map_lengths(v, s, root, &path, f))
                    })
                    .collect(),
            )
        }
        other => other.clone(),
    }
}

/// Whether `value` belongs to the schema branch `b` of an anyOf or oneOf.
fn matches_branch(value: &Value, b: &Value, root: &Value) -> bool {
    let b = match b
        .get("$ref")
        .and_then(Value::as_str)
        .and_then(|r| r.strip_prefix("#/$defs/"))
        .and_then(|name| root.get("$defs").and_then(|d| d.get(name)))
    {
        Some(def) if def.get("properties").is_some() || def.get("type").is_some() => def,
        _ => b,
    };
    match value {
        Value::Null => b.get("type").and_then(Value::as_str) == Some("null"),
        Value::Object(map) => {
            let props = b.get("properties");
            if let (Some(kind), Some(expected)) = (
                map.get("kind"),
                props
                    .and_then(|p| p.get("kind"))
                    .and_then(|k| k.get("const")),
            ) {
                return kind == expected;
            }
            if map.len() == 1
                && let (Some(k), Some(req)) = (
                    map.keys().next(),
                    b.get("required").and_then(Value::as_array),
                )
            {
                return matches!(req.as_slice(), [only] if only.as_str() == Some(k.as_str()));
            }
            b.get("type").and_then(Value::as_str) != Some("null")
        }
        _ => b.get("type").and_then(Value::as_str) != Some("null"),
    }
}
