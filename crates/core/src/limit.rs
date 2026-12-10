//! The largest coordinate or length (T-283).
//!
//! A command may give no coordinate or length beyond [`COORDINATE_LIMIT`] in
//! magnitude, and nothing that holds a larger one is exported, so the exact
//! integer arithmetic downstream has room to spare. The limit is on what is
//! given, not on what is stored: a log written before it still replays.
//! Lengths are found through the schemas (Q-36), so a new argument or field
//! is limited without being listed here. Pixel coordinates are not lengths
//! and have their own range (Q-83).

use std::fmt;
use std::sync::OnceLock;

use serde::Serialize;
use serde_json::Value;

use crate::command::{Action, CommandError};
use crate::document::Document;
use crate::length::Length;
use crate::proposal::map_lengths;
use crate::units::format_length;

/// The largest magnitude of a coordinate or length: 10^15 nm, about 621 miles.
pub const COORDINATE_LIMIT: Length = Length::from_nanometers(1_000_000_000_000_000);

/// A length beyond [`COORDINATE_LIMIT`], or a value that cannot be checked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LimitError {
    /// `path` is a JSON pointer into what was checked.
    Beyond {
        path: String,
        value: Length,
    },
    Json(String),
}

impl fmt::Display for LimitError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            LimitError::Beyond { path, value } => write!(
                f,
                "{path} is {}; a coordinate or length may be at most {} either way (10^15 nm, \
                 about 621 miles)",
                format_length(*value),
                format_length(COORDINATE_LIMIT)
            ),
            LimitError::Json(e) => f.write_str(e),
        }
    }
}

impl std::error::Error for LimitError {}

/// The first length of `value` beyond the limit, found through its type's
/// `schema`.
fn check<T: Serialize>(value: &T, schema: &Value) -> Result<(), LimitError> {
    let value = serde_json::to_value(value).map_err(|e| LimitError::Json(e.to_string()))?;
    let mut beyond = None;
    map_lengths(&value, schema, schema, "", &mut |path, nm| {
        if beyond.is_none() && nm.unsigned_abs() > COORDINATE_LIMIT.nanometers().unsigned_abs() {
            beyond = Some(LimitError::Beyond {
                path: path.to_string(),
                value: Length::from_nanometers(nm),
            });
        }
        Value::from(nm)
    });
    beyond.map_or(Ok(()), Err)
}

/// Refuses a command that gives a coordinate or length beyond the limit.
pub(crate) fn check_command_limit(action: &Action) -> Result<(), CommandError> {
    // Built once: a proposal checks every command.
    static SCHEMA: OnceLock<Value> = OnceLock::new();
    let schema = SCHEMA.get_or_init(|| schemars::schema_for!(Action).to_value());
    check(action, schema).map_err(|e| CommandError::InvalidArguments(e.to_string()))
}

/// Refuses a document that holds a coordinate or length beyond the limit.
/// Every export runs this first.
pub fn check_document_limit(document: &Document) -> Result<(), LimitError> {
    static SCHEMA: OnceLock<Value> = OnceLock::new();
    let schema = SCHEMA.get_or_init(|| schemars::schema_for!(Document).to_value());
    check(document, schema)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::CreateNode;
    use crate::command::tests::genesis;

    fn node(x: i64) -> Action {
        Action::CreateNode(CreateNode {
            x: Length::from_nanometers(x),
            y: Length::from_nanometers(0),
        })
    }

    #[test]
    fn the_limit_itself_is_allowed_and_one_more_is_not() {
        let max = COORDINATE_LIMIT.nanometers();
        assert_eq!(check_command_limit(&node(max)), Ok(()));
        assert_eq!(check_command_limit(&node(-max)), Ok(()));
        for x in [max + 1, -max - 1, i64::MAX, i64::MIN] {
            assert!(check_command_limit(&node(x)).is_err(), "{x}");
        }
    }

    #[test]
    fn the_message_names_the_argument_in_feet_and_inches() {
        let error = check_command_limit(&node(2 * COORDINATE_LIMIT.nanometers()))
            .map_err(|e| e.to_string());
        assert_eq!(
            error,
            Err(
                "invalid arguments: /args/x is ~6561679'-9 1/2\"; a coordinate or length may be \
                 at most ~3280839'-10 3/4\" either way (10^15 nm, about 621 miles)"
                    .to_string()
            )
        );
    }

    #[test]
    fn a_document_is_checked_field_by_field() {
        let mut doc = genesis();
        assert_eq!(check_document_limit(&doc), Ok(()));
        let far = Length::from_nanometers(i64::MIN);
        let id = crate::identity::Uuid::from_bytes([7; 16]);
        doc.nodes.insert(
            id,
            crate::document::Node {
                x: Length::from_nanometers(0),
                y: far,
                join: crate::document::JoinType::Isolated,
                x_source: None,
                y_source: None,
            },
        );
        assert_eq!(
            check_document_limit(&doc),
            Err(LimitError::Beyond {
                path: format!("/nodes/{id}/y"),
                value: far,
            })
        );
    }
}
