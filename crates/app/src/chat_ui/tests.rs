use std::collections::VecDeque;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use archviz_agent::{AgentBackend, AgentError, DISCLOSURE, Message, Request, ToolCall, Turn};
use serde_json::{Value, json};

use crate::App;
use crate::test_support::*;

struct Scripted(VecDeque<Turn>);

impl AgentBackend for Scripted {
    fn provider(&self) -> &str {
        "scripted"
    }

    fn model(&self) -> &str {
        "scripted-1"
    }

    fn complete(&mut self, _request: &Request<'_>) -> Result<Turn, AgentError> {
        self.0
            .pop_front()
            .ok_or_else(|| AgentError::Provider("script over".to_string()))
    }
}

fn node() -> Value {
    json!({"commands": [{
        "id": "00000000-0000-4000-8000-000000000001",
        "idempotency_key": "00000000-0000-4000-9000-000000000001",
        "kind": "create_node",
        "args": {"position": {"at": {"x": "1 in", "y": "-1 in"}}}
    }]})
}

/// A backend that proposes a node and then says so.
fn proposes_a_node(app: &mut App) {
    app.chat.connect = Box::new(|| {
        Ok(Box::new(Scripted(
            [
                Turn {
                    text: String::new(),
                    calls: vec![ToolCall {
                        id: "c1".to_string(),
                        name: "propose_edit".to_string(),
                        arguments: node().to_string(),
                    }],
                },
                Turn {
                    text: "Press Confirm to add the node.".to_string(),
                    calls: Vec::new(),
                },
            ]
            .into(),
        )))
    });
}

fn shown(ctx: &eframe::egui::Context, app: &mut App) -> Vec<String> {
    texts(ctx, app).into_iter().map(|(t, _)| t).collect()
}

/// Runs frames until the request has ended.
fn finish(ctx: &eframe::egui::Context, app: &mut App) {
    let start = Instant::now();
    loop {
        let _ = texts(ctx, app);
        if !app.chat.busy() {
            return;
        }
        assert!(start.elapsed() < Duration::from_secs(30), "no answer");
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn say(ctx: &eframe::egui::Context, app: &mut App, text: &str) {
    app.chat.input = text.to_string();
    click_on(ctx, app, "Send");
    finish(ctx, app);
}

mod basic;
mod commits;
mod layout;
mod needs;
mod wait;
