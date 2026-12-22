//! When each thing was last named by a commit, for the browser's "recently
//! used" sort (T-571). The document keeps no times; the committed log says
//! which command came after which.

use std::collections::BTreeMap;

use archviz_core::Event;
use serde_json::Value;

use super::*;

/// Every text in `value` that could name something (an id or a content
/// hash), with `sequence`.
fn names(value: &Value, sequence: u64, out: &mut BTreeMap<String, u64>) {
    match value {
        Value::String(s) if s.len() == 36 || s.starts_with("sha256:") => {
            out.insert(s.clone(), sequence);
        }
        Value::Array(items) => items.iter().for_each(|v| names(v, sequence, out)),
        Value::Object(map) => {
            for (key, v) in map {
                // The command's own ids name nothing of the model.
                if key != "idempotency_key" && key != "id" {
                    names(v, sequence, out);
                }
            }
        }
        _ => {}
    }
}

impl Session {
    /// The sequence of the last commit that named each id or content hash;
    /// empty if the log cannot be read.
    pub fn last_used(&self) -> BTreeMap<String, u64> {
        let entries = self.lock().project.entries().unwrap_or_default();
        let mut out = BTreeMap::new();
        for entry in entries {
            if let Event::Commit { commands, .. } = &entry.event
                && let Ok(value) = serde_json::to_value(commands)
            {
                names(&value, entry.sequence, &mut out);
            }
        }
        out
    }
}
