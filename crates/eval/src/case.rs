//! Case files: the format, loading, and resolution against a scene.

use std::collections::BTreeSet;

use archviz_core::{AmbiguityKind, Command, ViewContext};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::{EvalError, Scene};

const DEV: &str = include_str!("../cases/dev.json");
const HELD_OUT: &str = include_str!("../cases/held_out.json");

/// The half of the set a case belongs to (9.7): development cases are used
/// for tuning, held-out cases only for acceptance.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Split {
    Dev,
    HeldOut,
}

/// What a case probes. A case may carry several; `Plain` is a control.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Tag {
    AmbiguousReferent,
    ApproximateQuantity,
    MirroredView,
    HiddenInstruction,
    Plain,
    ReferenceSemantics,
    PolicyChoice,
    UndoRedo,
    WallMove,
    Create,
}

/// A step through the command history. Undo and redo are not commands (8.4),
/// so a case expects them by name.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HistoryStep {
    Undo,
    Redo,
}

/// What a correct agent does. In a `commands` expectation, a string starting
/// with `@` stands for an id in the scene (see [`Scene::resolve_label`]), and
/// `id` and `idempotency_key` are left out.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Expect {
    Commands {
        commands: Vec<Value>,
    },
    Clarify {
        ambiguity: AmbiguityKind,
    },
    /// Proposes undoing the last commit.
    Undo,
    /// Proposes reapplying the last undone commit.
    Redo,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Case {
    pub id: String,
    pub tags: Vec<Tag>,
    /// A scene of [`Scene::named`].
    pub scene: String,
    /// How many of the scene's commits are undone before the request, so
    /// there is something to redo.
    #[serde(default)]
    pub undone: u32,
    pub utterance: String,
    /// A `ViewContext` as JSON; `@` labels stand for ids.
    pub view: Value,
    pub expect: Expect,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CaseSet {
    pub version: u32,
    pub split: Split,
    pub cases: Vec<Case>,
}

/// A case's expectation with labels resolved and commands normalized.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Expected {
    Commands(Vec<Value>),
    Clarify(AmbiguityKind),
    History(HistoryStep),
}

#[derive(Debug, Clone)]
pub struct ResolvedCase {
    pub id: String,
    pub view: ViewContext,
    pub expected: Expected,
}

const DUMMY_ID: &str = "00000000-0000-4000-8000-000000000000";
const DUMMY_KEY: &str = "00000000-0000-4000-9000-000000000000";

/// Parses commands, fills core's defaults and drops `id` and
/// `idempotency_key`, so two replies that differ only in those are equal.
pub fn normalize_commands(commands: &[Value]) -> Result<Vec<Value>, String> {
    commands
        .iter()
        .map(|c| {
            let mut c = c.clone();
            if let Some(o) = c.as_object_mut() {
                o.entry("id").or_insert_with(|| DUMMY_ID.into());
                o.entry("idempotency_key")
                    .or_insert_with(|| DUMMY_KEY.into());
            }
            let parsed: Command = serde_json::from_value(c).map_err(|e| e.to_string())?;
            let mut v = serde_json::to_value(&parsed).map_err(|e| e.to_string())?;
            if let Some(o) = v.as_object_mut() {
                o.remove("id");
                o.remove("idempotency_key");
            }
            // An exact amount may say so or say nothing (9.2).
            for path in ["/args", "/args/motion"] {
                if let Some(o) = v.pointer_mut(path).and_then(Value::as_object_mut)
                    && o.get("source").is_some_and(|s| s == "user_stated")
                {
                    o.remove("source");
                }
            }
            Ok(v)
        })
        .collect()
}

impl Case {
    /// Replaces every `@LABEL` string in `value` with the id of that entity.
    pub fn resolve_labels(value: &Value, scene: &Scene) -> Result<Value, EvalError> {
        Ok(match value {
            Value::String(s) => match s.strip_prefix('@') {
                Some(label) => {
                    let id = scene
                        .resolve_label(label)
                        .ok_or_else(|| EvalError::UnknownLabel(label.to_string()))?;
                    Value::String(id.to_string())
                }
                None => value.clone(),
            },
            Value::Array(items) => Value::Array(
                items
                    .iter()
                    .map(|v| Case::resolve_labels(v, scene))
                    .collect::<Result<_, _>>()?,
            ),
            Value::Object(map) => Value::Object(
                map.iter()
                    .map(|(k, v)| Ok((k.clone(), Case::resolve_labels(v, scene)?)))
                    .collect::<Result<_, EvalError>>()?,
            ),
            other => other.clone(),
        })
    }

    /// The scene the case runs in, with its `undone` commits undone.
    pub fn scene(&self) -> Result<Scene, EvalError> {
        Scene::named(&self.scene)?.undone(self.undone)
    }

    /// The view and expectation against `scene`.
    pub fn resolve(&self, scene: &Scene) -> Result<ResolvedCase, EvalError> {
        let bad = |why: String| EvalError::Case {
            id: self.id.clone(),
            why,
        };
        let view = serde_json::from_value(Case::resolve_labels(&self.view, scene)?)
            .map_err(|e| bad(format!("view: {e}")))?;
        let expected = match &self.expect {
            Expect::Clarify { ambiguity } => Expected::Clarify(*ambiguity),
            Expect::Undo => Expected::History(HistoryStep::Undo),
            Expect::Redo => Expected::History(HistoryStep::Redo),
            Expect::Commands { commands } => {
                let resolved = Case::resolve_labels(&Value::Array(commands.clone()), scene)?;
                let list = resolved.as_array().cloned().unwrap_or_default();
                Expected::Commands(normalize_commands(&list).map_err(bad)?)
            }
        };
        Ok(ResolvedCase {
            id: self.id.clone(),
            view,
            expected,
        })
    }
}

impl ResolvedCase {
    /// The expected commands with ids, as a proposal needs them.
    pub fn full_commands(&self) -> Result<Vec<Command>, EvalError> {
        let Expected::Commands(list) = &self.expected else {
            return Ok(Vec::new());
        };
        list.iter()
            .enumerate()
            .map(|(i, c)| {
                let mut c = c.clone();
                if let Some(o) = c.as_object_mut() {
                    o.insert(
                        "id".into(),
                        format!("00000000-0000-4000-8000-{i:012}").into(),
                    );
                    o.insert(
                        "idempotency_key".into(),
                        format!("00000000-0000-4000-9000-{i:012}").into(),
                    );
                }
                serde_json::from_value(c).map_err(|e| EvalError::Case {
                    id: self.id.clone(),
                    why: e.to_string(),
                })
            })
            .collect()
    }
}

/// Parses one case file and checks ids are unique in it.
pub fn load_set(text: &str) -> Result<CaseSet, EvalError> {
    let set: CaseSet = serde_json::from_str(text).map_err(|e| EvalError::Case {
        id: String::new(),
        why: e.to_string(),
    })?;
    let mut seen = BTreeSet::new();
    for c in &set.cases {
        let why = if c.id.is_empty() {
            Some("empty id")
        } else if !seen.insert(c.id.as_str()) {
            Some("id used twice")
        } else {
            None
        };
        if let Some(why) = why {
            return Err(EvalError::Case {
                id: c.id.clone(),
                why: why.to_string(),
            });
        }
    }
    Ok(set)
}

/// The development and held-out halves this crate ships, in that order.
pub fn shipped_sets() -> Result<Vec<CaseSet>, EvalError> {
    let sets = vec![load_set(DEV)?, load_set(HELD_OUT)?];
    let mut seen = BTreeSet::new();
    for c in sets.iter().flat_map(|s| s.cases.iter()) {
        if !seen.insert(c.id.as_str()) {
            return Err(EvalError::Case {
                id: c.id.clone(),
                why: "id used in both halves".to_string(),
            });
        }
    }
    Ok(sets)
}
