//! The tool set, in process (9.5): the MCP server's table, schema checks and
//! tier gate, run against the project the app holds.

use std::sync::{Arc, Mutex, PoisonError, Weak};

use archviz_cli::host::Shared;
use archviz_cli::tools::{self, Client, Tier};
use archviz_mcp::{Backend, Server, ToolFailure, failure};
use serde_json::{Value, json};

use crate::{ToolDef, Tools};

/// Holds the project weakly: a request still running when the user closes a
/// project does not keep its lock.
struct InProcess(Weak<Mutex<Shared>>);

impl Backend for InProcess {
    fn call(&mut self, name: &str, arguments: &Value) -> Result<Value, ToolFailure> {
        let shared = self.0.upgrade().ok_or_else(|| ToolFailure {
            code: "NOT_FOUND".to_string(),
            message: "the project was closed".to_string(),
        })?;
        // A commit waits for the user's Confirm with the project unlocked,
        // so the app can take it meanwhile (T-324).
        if name == "commit_proposal" {
            return tools::commit_waiting(&shared, Client::Agent, arguments.clone())
                .map_err(failure);
        }
        let mut shared = shared.lock().unwrap_or_else(PoisonError::into_inner);
        tools::call_from(&mut shared, Client::Agent, name, arguments.clone()).map_err(failure)
    }
}

pub struct HostTools {
    server: Server,
    backend: InProcess,
}

impl HostTools {
    /// The tools up to T2: read, propose, commit and file output. Committing
    /// still waits for the user's confirmation in the app (9.4).
    pub fn new(shared: &Arc<Mutex<Shared>>) -> Self {
        HostTools::with_ceiling(shared, Tier::T2)
    }

    /// The tools up to `ceiling`. T3 and T4 (asset search and fetch, purchase
    /// requests) are for the user to switch on: each call still passes the
    /// host's gate (T-504).
    pub fn with_ceiling(shared: &Arc<Mutex<Shared>>, ceiling: Tier) -> Self {
        HostTools {
            server: Server::new(ceiling),
            backend: InProcess(Arc::downgrade(shared)),
        }
    }
}

impl Tools for HostTools {
    fn user_spoke(&mut self) {
        if let Some(shared) = self.backend.0.upgrade() {
            let mut shared = shared.lock().unwrap_or_else(PoisonError::into_inner);
            shared.edit.user_spoke();
        }
    }

    fn definitions(&self) -> Vec<ToolDef> {
        self.server
            .definitions()
            .into_iter()
            .map(|(name, description, parameters)| ToolDef {
                name: name.to_string(),
                description,
                parameters,
            })
            .collect()
    }

    fn call(&mut self, name: &str, arguments: &str) -> String {
        let arguments = if arguments.trim().is_empty() {
            json!({})
        } else {
            match serde_json::from_str(arguments) {
                Ok(v) => v,
                Err(_) => return "error: invalid arguments: not JSON".to_string(),
            }
        };
        match self.server.call_tool(name, arguments, &mut self.backend) {
            Ok((false, text)) => text,
            Ok((true, text)) => format!("error: {text}"),
            Err(why) => format!("error: {why}"),
        }
    }
}
