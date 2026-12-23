//! Canonical JSON for the document (spec 5.5).
//!
//! The canonical form is UTF-8 JSON with object keys sorted by Unicode code
//! point, no insignificant whitespace, integers only (any non-integer number
//! is an error), `null` for absent optional values, and strings escaped as
//! `serde_json` escapes them (`"`, `\`, control characters; everything else
//! literal). The writer sorts keys itself, so the output never depends on
//! how a map was built or on serde_json's feature flags.

use std::fmt;

use serde::Serialize;
use serde_json::Value;

use crate::document::{Document, SCHEMA_VERSION};

/// Why a document could not be written or read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CanonicalError {
    /// A value could not be converted to or from JSON.
    Json(String),
    /// A number that is not an integer.
    NonInteger(String),
    /// The document has no schema_version, or one this build does not read.
    UnsupportedVersion(Option<u64>),
}

impl fmt::Display for CanonicalError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            CanonicalError::Json(e) => write!(f, "invalid document JSON: {e}"),
            CanonicalError::NonInteger(n) => write!(f, "number {n} is not an integer"),
            CanonicalError::UnsupportedVersion(Some(v)) => {
                write!(
                    f,
                    "schema_version {v} is not supported (expected {SCHEMA_VERSION})"
                )
            }
            CanonicalError::UnsupportedVersion(None) => f.write_str("schema_version is missing"),
        }
    }
}

impl std::error::Error for CanonicalError {}

/// The canonical JSON text of `value`: a document, a log entry or a snapshot.
pub fn to_canonical_json<T: Serialize>(value: &T) -> Result<String, CanonicalError> {
    let value = serde_json::to_value(value).map_err(|e| CanonicalError::Json(e.to_string()))?;
    let mut out = String::new();
    write_value(&value, None, 0, &mut out)?;
    Ok(out)
}

/// Parses a document, rejecting unknown fields and other schema versions.
pub fn from_canonical_json(text: &str) -> Result<Document, CanonicalError> {
    let value: Value =
        serde_json::from_str(text).map_err(|e| CanonicalError::Json(e.to_string()))?;
    let version = value.get("schema_version").and_then(Value::as_u64);
    if version != Some(u64::from(SCHEMA_VERSION)) {
        return Err(CanonicalError::UnsupportedVersion(version));
    }
    // Deserialize from the text, not the Value, so serde reports positions.
    let mut doc: Document =
        serde_json::from_str(text).map_err(|e| CanonicalError::Json(e.to_string()))?;
    // A wall slot written before faces is on both (T-584).
    crate::variant_slot::faces::split_wall_slots(&mut doc);
    Ok(doc)
}

/// `value` pretty-printed with sorted keys, two-space indents and a
/// trailing newline: for files people read, such as schemas.
pub fn to_pretty_json<T: Serialize>(value: &T) -> Result<String, CanonicalError> {
    let value = serde_json::to_value(value).map_err(|e| CanonicalError::Json(e.to_string()))?;
    let mut out = String::new();
    write_value(&value, Some(2), 0, &mut out)?;
    out.push('\n');
    Ok(out)
}

/// The JSON Schema of the document, pretty-printed with sorted keys and a
/// trailing newline: the content of schemas/document.schema.json.
pub fn document_schema_json() -> Result<String, CanonicalError> {
    let schema = schemars::schema_for!(Document);
    let value = serde_json::to_value(&schema).map_err(|e| CanonicalError::Json(e.to_string()))?;
    let mut out = String::new();
    write_value(&value, Some(2), 0, &mut out)?;
    out.push('\n');
    Ok(out)
}

/// Writes `value` canonically (no indent) or pretty (`indent` spaces per level).
fn write_value(
    value: &Value,
    indent: Option<usize>,
    depth: usize,
    out: &mut String,
) -> Result<(), CanonicalError> {
    let newline = |out: &mut String, depth: usize| {
        if let Some(step) = indent {
            out.push('\n');
            out.extend(std::iter::repeat_n(' ', step * depth));
        }
    };
    match value {
        Value::Null => out.push_str("null"),
        Value::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
        Value::Number(n) => {
            if let Some(i) = n.as_i64() {
                out.push_str(&i.to_string());
            } else if let Some(u) = n.as_u64() {
                out.push_str(&u.to_string());
            } else {
                return Err(CanonicalError::NonInteger(n.to_string()));
            }
        }
        Value::String(s) => write_string(s, out)?,
        Value::Array(items) => {
            out.push('[');
            for (i, item) in items.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                newline(out, depth + 1);
                write_value(item, indent, depth + 1, out)?;
            }
            if !items.is_empty() {
                newline(out, depth);
            }
            out.push(']');
        }
        Value::Object(map) => {
            let mut entries: Vec<(&String, &Value)> = map.iter().collect();
            entries.sort_by(|a, b| a.0.cmp(b.0));
            out.push('{');
            for (i, (key, item)) in entries.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                newline(out, depth + 1);
                write_string(key, out)?;
                out.push(':');
                if indent.is_some() {
                    out.push(' ');
                }
                write_value(item, indent, depth + 1, out)?;
            }
            if !entries.is_empty() {
                newline(out, depth);
            }
            out.push('}');
        }
    }
    Ok(())
}

fn write_string(s: &str, out: &mut String) -> Result<(), CanonicalError> {
    let quoted = serde_json::to_string(s).map_err(|e| CanonicalError::Json(e.to_string()))?;
    out.push_str(&quoted);
    Ok(())
}

#[cfg(test)]
mod tests;
