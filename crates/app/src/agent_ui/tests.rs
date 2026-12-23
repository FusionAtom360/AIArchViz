use crate::scene::Entity;
use crate::statechart::Tab;
use crate::test_support::context;
use crate::test_support::*;
use archviz_cli::host::Attached;
use serde_json::{Value, json};

fn node(n: u32) -> Value {
    json!({
        "id": format!("00000000-0000-4000-8000-0000000000{n:02x}"),
        "idempotency_key": format!("00000000-0000-4000-9000-0000000000{n:02x}"),
        "kind": "create_node",
        "args": {"position": {"at": {"x": format!("{n} in"), "y": "-1 in"}}}
    })
}

fn call(app: &crate::App, tool: &str, args: Value) -> Result<Value, archviz_cli::CliError> {
    let dir = app.session.as_ref().unwrap_or_else(|| panic!("open")).dir();
    Attached::open(dir)
        .unwrap_or_else(|e| panic!("{e:?}"))
        .call(tool, &args)
}

/// A second proposal, queued after `first`.
pub(crate) fn propose_after(app: &crate::App, n: u32, first: &str) {
    let queued = json!({"commands": [node(n)], "after": first});
    call(app, "propose_edit", queued).unwrap_or_else(|e| panic!("{e:?}"));
}

pub(crate) fn propose(app: &crate::App, n: u32) -> (String, Vec<String>) {
    let p = call(app, "propose_edit", json!({"commands": [node(n)]}))
        .unwrap_or_else(|e| panic!("{e:?}"));
    let id = p["proposal_id"].as_str().unwrap_or_default().to_string();
    let echo = p["echo"]
        .as_array()
        .unwrap_or_else(|| panic!("{p}"))
        .iter()
        .map(|l| l["untrusted"].as_str().unwrap_or_default().to_string())
        .collect();
    (id, echo)
}

fn shown(ctx: &eframe::egui::Context, app: &mut crate::App) -> Vec<String> {
    texts(ctx, app).into_iter().map(|(t, _)| t).collect()
}

mod auto;
mod blocked;
mod panel;
