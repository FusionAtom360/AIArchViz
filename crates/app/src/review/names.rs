use super::*;

pub(crate) fn array(v: &Value) -> &[Value] {
    v.as_array().map_or(&[], Vec::as_slice)
}

pub(crate) fn uuid(v: &Value) -> Option<Uuid> {
    serde_json::from_value(v.clone()).ok()
}

/// A JSON value in words: strings as they are, anything else compact.
pub(crate) fn text(v: Option<&Value>) -> String {
    match v {
        None | Some(Value::Null) => "none".to_string(),
        Some(Value::String(s)) => s.clone(),
        Some(other) => other.to_string(),
    }
}

/// "layer_sets" reads as "layer set".
pub(crate) fn singular(collection: &str) -> String {
    collection
        .strip_suffix('s')
        .unwrap_or(collection)
        .replace('_', " ")
}

/// Names entities: a label ("wall W-001"), an opening by its host ("door in
/// W-005"), a node by its position, a constraint in the echo's words, and
/// anything else by its collection and the start of its id.
pub(crate) struct Names<'a> {
    doc: &'a Document,
    names: BTreeMap<Uuid, String>,
}

/// The name of `entity` of `collection`, from its JSON.
fn own_name(collection: &str, entity: &Value) -> Option<String> {
    if let Some(label) = entity["label"].as_str().or(entity["name"].as_str()) {
        return Some(format!("{} {label}", singular(collection)));
    }
    if collection == "nodes" {
        let at = |axis: &str| serde_json::from_value::<Length>(entity[axis].clone()).ok();
        return Some(format!(
            "node at ({}, {})",
            format_length(at("x")?),
            format_length(at("y")?)
        ));
    }
    None
}

impl<'a> Names<'a> {
    pub(crate) fn new(doc: &'a Document, diff: &[Value]) -> Names<'a> {
        let mut names = BTreeMap::new();
        let mut openings = Vec::new();
        if let Ok(Value::Object(fields)) = serde_json::to_value(doc) {
            for (collection, entities) in fields {
                let Value::Object(entities) = entities else {
                    continue;
                };
                for (id, entity) in entities {
                    let Some(id) = uuid(&Value::String(id)) else {
                        continue;
                    };
                    if collection == "openings" {
                        openings.push((id, entity));
                    } else if let Some(name) = own_name(&collection, &entity) {
                        names.insert(id, name);
                    }
                }
            }
        }
        // Entities the proposal adds are named as they are after it.
        for entry in diff {
            let collection = entry["collection"].as_str().unwrap_or_default();
            if let Some(id) = uuid(&entry["id"])
                && !names.contains_key(&id)
            {
                if collection == "openings" {
                    openings.push((id, entry["after"].clone()));
                } else if let Some(name) = own_name(collection, &entry["after"]) {
                    names.insert(id, name);
                }
            }
        }
        for (id, opening) in openings {
            let kind = opening["kind"].as_str().unwrap_or("opening");
            let host = uuid(&opening["host"])
                .and_then(|h| names.get(&h))
                .map_or_else(String::new, |h| {
                    format!(" in {}", h.trim_start_matches("wall "))
                });
            names.insert(id, format!("{}{host}", words(kind).to_lowercase()));
        }
        Names { doc, names }
    }

    /// An entity of `collection`, with `value` its before or after JSON.
    pub(super) fn entity(
        &self,
        collection: &str,
        id: Option<Uuid>,
        value: Option<&Value>,
    ) -> String {
        let kind = singular(collection);
        let Some(id) = id else {
            return kind;
        };
        self.known(collection, id, value)
            .unwrap_or_else(|| format!("{kind} {}", short(id)))
    }

    /// The label, name or description of an entity, if it has one.
    pub(crate) fn known(
        &self,
        collection: &str,
        id: Uuid,
        value: Option<&Value>,
    ) -> Option<String> {
        if let Some(name) = self.names.get(&id) {
            return Some(name.clone());
        }
        if collection == "constraints"
            && let Some(c) = value
                .cloned()
                .and_then(|v| serde_json::from_value::<Constraint>(v).ok())
        {
            return Some(describe_constraint(self.doc, &c.kind));
        }
        None
    }

    /// Any id: a named entity, a constraint of the document, or the id.
    pub(super) fn id(&self, id: Uuid) -> String {
        if let Some(name) = self.names.get(&id) {
            return name.clone();
        }
        if let Some(c) = self.doc.constraints.get(&id) {
            return describe_constraint(self.doc, &c.kind);
        }
        short(id)
    }

    /// A violation's detail in words, every length in feet-inches.
    pub(super) fn detail(&self, key: Option<&str>, v: &Value) -> String {
        const LENGTHS: [&str; 11] = [
            "free",
            "needed",
            "length",
            "offset",
            "dx",
            "dy",
            "required",
            "clearance",
            "by",
            "stated",
            "derived",
        ];
        match v {
            Value::Null => String::new(),
            Value::String(s) => match uuid(v) {
                Some(id) => self.id(id),
                None => s.replace('_', " "),
            },
            Value::Number(n) if key.is_some_and(|k| LENGTHS.contains(&k)) => n
                .as_i64()
                .map(|nm| format_length(Length::from_nanometers(nm)))
                .unwrap_or_else(|| n.to_string()),
            Value::Array(items) => items
                .iter()
                .map(|i| self.detail(key, i))
                .collect::<Vec<_>>()
                .join("; "),
            Value::Object(fields) => fields
                .iter()
                .map(|(k, v)| {
                    let inner = self.detail(Some(k), v);
                    // "style does not fit because the door is too small".
                    let k = match k.as_str() {
                        "why" => "because".to_string(),
                        k => k.replace('_', " "),
                    };
                    if inner.is_empty() {
                        k
                    } else {
                        format!("{k} {inner}")
                    }
                })
                .collect::<Vec<_>>()
                .join(", "),
            other => other.to_string(),
        }
    }

    /// An ExistingConditionEdit flag in words: the element (a node by its
    /// position and the existing walls it ends), then each changed value as
    /// `<path>: <baseline> -> <after>` in display units (6.7).
    pub(super) fn existing(&self, flag: &Value, diff: &[Value]) -> Vec<String> {
        let collection = flag["collection"].as_str().unwrap_or_default();
        let id = uuid(&flag["id"]);
        let mut name = self.entity(collection, id, None);
        if collection == "nodes" {
            let ends: Vec<String> = self
                .doc
                .walls
                .iter()
                .filter(|(_, w)| Some(w.node_a) == id || Some(w.node_b) == id)
                .map(|(_, w)| w.label.to_string())
                .collect();
            if !ends.is_empty() {
                name.push_str(&format!(", end of {}", ends.join(", ")));
            }
        }
        let entry = diff
            .iter()
            .find(|d| d["collection"].as_str() == Some(collection) && uuid(&d["id"]) == id);
        let mut lines = vec![name];
        for b in array(&flag["baseline"]) {
            let path = b["path"].as_str().unwrap_or_default();
            let after = entry.and_then(|d| d["after_display"].pointer(path));
            lines.push(format!(
                "  {path}: {} -> {}",
                text(b.get("display")),
                text(after)
            ));
        }
        lines
    }

    /// The dimension a move edit changes (`DimensionTarget`).
    pub(super) fn target(&self, target: &Value) -> String {
        let of = |field: &str| uuid(&target[field]).map(|id| self.id(id));
        let axis = target["axis"].as_str().unwrap_or("?").to_uppercase();
        match target["kind"].as_str() {
            Some("constraint") => of("constraint").unwrap_or_default(),
            Some("opening_offset") => {
                format!("the offset of {}", of("opening").unwrap_or_default())
            }
            Some("occurrence_offset") => {
                format!("the offset of {}", of("occurrence").unwrap_or_default())
            }
            Some("node_coordinate") => format!("{} {axis}", of("node").unwrap_or_default()),
            Some("occurrence_coordinate") => {
                format!("{} {axis}", of("occurrence").unwrap_or_default())
            }
            _ => target.to_string(),
        }
    }

    /// One candidate of an ambiguity: the dimension, what it is set to and
    /// what moves.
    pub(super) fn candidate(&self, c: &Value, default: Option<Uuid>) -> String {
        let choice = uuid(&c["choice"]).map(|id| (id, self.id(id)));
        let mut line = choice.as_ref().map_or_else(String::new, |(_, n)| n.clone());
        let edits: Vec<String> = array(&c["edits"])
            .iter()
            .map(|e| {
                let value = serde_json::from_value::<Length>(e["value"].clone())
                    .map(format_length)
                    .unwrap_or_else(|_| e["value"].to_string());
                format!("{} to {value}", self.target(&e["target"]))
            })
            .collect();
        if !edits.is_empty() {
            line.push_str(&format!(": set {}", edits.join(", ")));
        }
        let moved: Vec<String> = array(&c["moved"])
            .iter()
            .filter_map(uuid)
            .map(|id| self.id(id))
            .collect();
        if !moved.is_empty() {
            line.push_str(&format!("; moves {}", moved.join(", ")));
        }
        if choice.is_some_and(|(id, _)| Some(id) == default) {
            line.push_str(" (default)");
        }
        line
    }
}

/// One line per measurement `pending` demotes (7.5), sorted: both dimensions
/// as the echo names them, then the values and the residual as core reports
/// them. `doc` is the document the proposal was made against.
pub(super) fn demotions(doc: &Document, pending: &Pending, names: &Names) -> Vec<String> {
    // A dimension the proposal adds, and what it stands on, is in the
    // document the proposal makes.
    let after = preview::document_after(doc, pending).unwrap_or_else(|_| doc.clone());
    let kind = |id: Uuid| after.constraints.get(&id).map(|c| &c.kind);
    // A dimension with its own value; anything else by its name.
    let dimension = |id: Uuid, value: Option<Length>| match kind(id) {
        Some(k) => {
            let value = value.map_or_else(String::new, |v| {
                let v = match k {
                    ConstraintKind::Fixed { axis, .. } => from_origin(&after, *axis, v),
                    _ => v,
                };
                format!(" ({})", format_length(v))
            });
            format!("{}{value}", describe_constraint(&after, k))
        }
        None => names.id(id),
    };
    let report = &pending.result["constraint_status"];
    let length = |id: Uuid, field: &str| {
        serde_json::from_value::<Length>(report[id.to_string()][field].clone()).ok()
    };
    let mut lines: Vec<String> = report
        .as_object()
        .into_iter()
        .flatten()
        .filter(|(_, r)| r["outcome"] == "demoted")
        .filter_map(|(id, r)| uuid(&Value::String(id.clone())).map(|id| (id, r)))
        .map(|(id, r)| {
            let with: Vec<String> = array(&r["with"])
                .iter()
                .filter_map(uuid)
                .map(|other| dimension(other, length(other, "value")))
                .collect();
            let with = if with.is_empty() {
                "what the walls' layers give".to_string()
            } else {
                with.join(" and ")
            };
            let values = kind(id)
                .and_then(|k| {
                    dimension::residual_text(
                        &after,
                        k,
                        length(id, "value"),
                        length(id, "computed"),
                        length(id, "residual"),
                    )
                })
                .map_or_else(String::new, |v| format!(": {v}"));
            let this = dimension(id, length(id, "value"));
            format!("{this} disagrees with {with}{values}. It becomes a reference.")
        })
        .collect();
    lines.sort();
    lines
}

fn short(id: Uuid) -> String {
    id.to_string().chars().take(8).collect()
}

/// "reference_semantics" reads as "Reference semantics".
pub(crate) fn words(snake: &str) -> String {
    let spaced = snake.replace('_', " ");
    let mut chars = spaced.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => spaced,
    }
}
