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

mod area;
mod coverage;
mod position;
mod resolve;
mod schema;
mod semantic;

pub use schema::agent_propose_schema;

use position::*;
use resolve::*;
use schema::*;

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
