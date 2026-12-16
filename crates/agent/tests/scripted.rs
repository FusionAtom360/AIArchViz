//! T-389 (REVIEW-3 M-6, M-7): the conversation of T-306 with no key and no
//! network. The model is a script; the tools, the project and the app's
//! Confirm are the real ones.

use crate::common;

use archviz_agent::{AgentBackend, AgentError, Message, Request, ToolCall, Turn};
use serde_json::{Value, json};

/// Answers from the conversation alone: it looks the item up, then moves what
/// the tool found, or asks if the tool found more than one.
#[derive(Default)]
struct Script {
    /// Numbers the call and command ids.
    calls: u32,
}

/// What the user's newest request asks for: the tool that finds the item, the
/// item's name, and the move.
fn asked(messages: &[Message]) -> (&'static str, &'static str, Value, &'static str) {
    let text = messages
        .iter()
        .rev()
        .find_map(|m| match m {
            Message::User(text) => Some(text.as_str()),
            _ => None,
        })
        .unwrap_or_default();
    let exact = |delta: &str| json!({"kind": "delta", "delta": delta});
    if text.contains("lathe 2 feet north") {
        ("find_entities", "lathe", exact("2 ft"), "y")
    } else if text.contains("workbench 3 feet west") {
        ("find_entities", "workbench", exact("-3 ft"), "x")
    } else if text.contains("lathe about 6 inches east") {
        let motion = json!({"kind": "delta", "delta": "6 in", "source": "proposed"});
        ("find_entities", "lathe", motion, "x")
    } else if text.contains("shelf unit 1 foot south") {
        ("resolve_reference", "Shelf unit", exact("-1 ft"), "y")
    } else {
        panic!("unscripted: {text}")
    }
}

impl Script {
    fn call(&mut self, name: &str, arguments: Value) -> Turn {
        self.calls += 1;
        Turn {
            text: String::new(),
            calls: vec![ToolCall {
                id: format!("call_{}", self.calls),
                name: name.to_string(),
                arguments: arguments.to_string(),
            }],
        }
    }
}

impl AgentBackend for Script {
    fn provider(&self) -> &str {
        "scripted"
    }

    fn model(&self) -> &str {
        "scripted-1"
    }

    fn complete(&mut self, request: &Request<'_>) -> Result<Turn, AgentError> {
        let (finder, name, motion, axis) = asked(request.messages);
        let Some(Message::ToolResult { content, .. }) = request.messages.last() else {
            return Ok(self.call(finder, json!({"kind": "occurrence", "name": name})));
        };
        let result: Value = serde_json::from_str(content)
            .map_err(|e| AgentError::Provider(format!("{e}: {content}")))?;
        if let Some(echo) = result.get("echo") {
            return Ok(Turn {
                text: format!("Press Confirm: {echo}"),
                calls: Vec::new(),
            });
        }
        if finder == "resolve_reference" {
            // It asks only because the tool says the phrase is ambiguous.
            assert_eq!(result["ambiguity"]["kind"], "referent", "{result}");
            let question = "Which shelf unit do you mean?";
            return Ok(self.call(
                "ask_user",
                json!({"kind": "referent", "question": question}),
            ));
        }
        assert_eq!(result["total"], 1, "{result}");
        let n = self.calls;
        let command = json!({
            "id": format!("00000000-0000-4000-8000-0000000007{n:02x}"),
            "idempotency_key": format!("00000000-0000-4000-9000-0000000007{n:02x}"),
            "kind": "move_occurrence",
            "args": {"occurrence": result["items"][0]["id"], "axis": axis,
                "motion": motion, "edit": null, "absorb": []},
        });
        Ok(self.call("propose_edit", json!({"commands": [command]})))
    }
}

#[test]
fn a_scripted_backend_makes_three_edits_and_asks_about_the_ambiguous_one() {
    let agent = common::three_edits_and_a_question(Box::new(Script::default()), "scripted");
    let mut called = Vec::new();
    let mut proposals = Vec::new();
    for message in agent.history() {
        match message {
            Message::Assistant { calls, .. } => {
                called.extend(calls.iter().map(|c| c.name.as_str()));
            }
            Message::ToolResult { content, .. } => {
                assert!(!content.starts_with("error:"), "{content}");
                if content.contains("\"echo\"") {
                    proposals.push(content.as_str());
                }
            }
            Message::User(_) => {}
        }
    }
    let edit = ["find_entities", "propose_edit"];
    let mut expected: Vec<&str> = edit.repeat(3);
    expected.extend(["resolve_reference", "ask_user"]);
    assert_eq!(called, expected);
    // Only the approximate amount is Proposed (9.2).
    let proposed: Vec<bool> = proposals.iter().map(|p| p.contains("(Proposed)")).collect();
    assert_eq!(proposed, [false, false, true], "{proposals:?}");
}
