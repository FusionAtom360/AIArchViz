use super::*;

/// What the model was last told by the user's side, at each call.
type Heard = Arc<Mutex<Vec<String>>>;

/// Proposes a node on a message and says so after the tool result.
struct Proposer(Heard);

impl AgentBackend for Proposer {
    fn provider(&self) -> &str {
        "scripted"
    }

    fn model(&self) -> &str {
        "scripted-1"
    }

    fn complete(&mut self, request: &Request<'_>) -> Result<Turn, AgentError> {
        let last = request.messages.last();
        let heard = match last {
            Some(Message::User(text)) => text.clone(),
            _ => String::new(),
        };
        self.0
            .lock()
            .unwrap_or_else(|e| panic!("{e}"))
            .push(heard.clone());
        let mut turn = Turn::default();
        if heard.ends_with("Add a node.") {
            turn.calls = vec![ToolCall {
                id: "c1".to_string(),
                name: "propose_edit".to_string(),
                arguments: node().to_string(),
            }];
        } else if heard.ends_with("Export the plan.") {
            turn.calls = vec![ToolCall {
                id: "c2".to_string(),
                name: "export_dxf".to_string(),
                arguments: json!({"destination": "plan.dxf"}).to_string(),
            }];
        } else {
            turn.text = "Ready.".to_string();
        }
        Ok(turn)
    }
}

fn proposer(app: &mut App) -> Heard {
    let heard = Heard::default();
    let log = heard.clone();
    app.chat.connect = Box::new(move || Ok(Box::new(Proposer(log.clone()))));
    heard
}

#[test]
fn confirm_commits_a_chat_proposal_without_calling_the_model() {
    let (ctx, mut app, _) = shop_app("chat-auto-commit");
    let heard = proposer(&mut app);
    click_on(&ctx, &mut app, "Assistant");
    let v = version(&app);
    say(&ctx, &mut app, "Add a node.");
    assert_eq!(version(&app), v);
    let waiting = shown(&ctx, &mut app);
    assert!(
        waiting.iter().any(|t| t == "Confirm commits this."),
        "{waiting:?}"
    );
    assert!(
        !waiting.iter().any(|t| t.contains("does not commit")),
        "{waiting:?}"
    );
    let calls = heard.lock().unwrap_or_else(|e| panic!("{e}")).len();
    click_on(&ctx, &mut app, "Confirm");
    finish(&ctx, &mut app);
    assert_eq!(version(&app), v + 1, "{}", app.status());
    assert_eq!(heard.lock().unwrap_or_else(|e| panic!("{e}")).len(), calls);
    let after = shown(&ctx, &mut app);
    assert!(!after.iter().any(|t| t == "Discard"), "{after:?}");
    assert!(
        after.iter().any(|t| t.starts_with("Committed: ")),
        "{after:?}"
    );
    let dir = app.session.as_ref().unwrap_or_else(|| panic!("open")).dir();
    let log = std::fs::read_to_string(dir.join("log.jsonl")).unwrap_or_default();
    assert!(log.contains("00000000-0000-4000-9000-000000000001"));
    // T-388 (P6): the chat's proposal is the built-in agent's.
    let last: Value =
        serde_json::from_str(log.lines().last().unwrap_or_default()).unwrap_or_default();
    assert_eq!(last["actor"], "agent", "{log}");
}

/// T-381: "Confirm commits this." is shown only when it will.
#[test]
fn a_blocked_chat_proposal_does_not_say_confirm_commits_it() {
    let (ctx, mut app, doc) = shop_app("chat-blocked");
    let wall = wall_id(&doc, "W-001");
    // Ten feet is far enough to carry the wall through what stands on it.
    let commands = json!({"commands": [{
        "id": "00000000-0000-4000-8000-000000000002",
        "idempotency_key": "00000000-0000-4000-9000-000000000002",
        "kind": "move_wall",
        "args": {
            "wall": wall,
            "reference": {"kind": "wall_center", "wall": wall},
            "motion": {"kind": "delta", "delta": "100 ft"},
            "edit": null,
            "absorb": [],
        }
    }]});
    app.chat.connect = Box::new(move || {
        Ok(Box::new(Scripted(
            [
                Turn {
                    text: String::new(),
                    calls: vec![ToolCall {
                        id: "c1".to_string(),
                        name: "propose_edit".to_string(),
                        arguments: commands.to_string(),
                    }],
                },
                Turn {
                    text: "Proposed.".to_string(),
                    calls: Vec::new(),
                },
            ]
            .into(),
        )))
    });
    click_on(&ctx, &mut app, "Assistant");
    say(&ctx, &mut app, "Move W-001.");
    let proposals = app.session.as_ref().map(|s| s.proposals());
    assert_eq!(proposals.map(|p| p.len()), Some(1));
    let panel = shown(&ctx, &mut app);
    assert!(
        panel.iter().any(|t| t.starts_with("Cannot commit: ")),
        "{panel:?}"
    );
    assert!(
        !panel.iter().any(|t| t == "Confirm commits this."),
        "{panel:?}"
    );
}

#[test]
fn the_next_message_tells_the_agent_what_was_committed_once() {
    let (ctx, mut app, _) = shop_app("chat-auto-note");
    let heard = proposer(&mut app);
    click_on(&ctx, &mut app, "Assistant");
    say(&ctx, &mut app, "Add a node.");
    click_on(&ctx, &mut app, "Confirm");
    say(&ctx, &mut app, "Thanks.");
    say(&ctx, &mut app, "Bye.");
    let said: Vec<String> = heard
        .lock()
        .unwrap_or_else(|e| panic!("{e}"))
        .iter()
        .filter(|t| !t.is_empty())
        .cloned()
        .collect();
    assert_eq!(said.len(), 3, "{said:?}");
    assert!(said[1].contains("committed"), "{said:?}");
    // The note carries no echo text: it would put stored names into the
    // user's own message (9.6).
    assert!(!said[1].contains("node"), "{said:?}");
    assert!(said[1].ends_with("Thanks."), "{said:?}");
    assert_eq!(said[2], "Bye.");
    let after = shown(&ctx, &mut app);
    assert!(after.iter().any(|t| t == "You: Thanks."), "{after:?}");
}

#[test]
fn confirm_writes_a_chat_export_and_the_agent_is_told() {
    let (ctx, mut app, _) = shop_app("chat-export");
    let heard = proposer(&mut app);
    click_on(&ctx, &mut app, "Assistant");
    say(&ctx, &mut app, "Export the plan.");
    let waiting = shown(&ctx, &mut app);
    assert!(
        waiting.iter().any(|t| t == "Confirm writes this file."),
        "{waiting:?}"
    );
    click_on(&ctx, &mut app, "Confirm");
    say(&ctx, &mut app, "Thanks.");
    let said = heard.lock().unwrap_or_else(|e| panic!("{e}")).clone();
    let last = said.iter().rfind(|t| !t.is_empty());
    let last = last.unwrap_or_else(|| panic!("{said:?}"));
    assert!(last.contains("export is written"), "{last}");
    assert!(!last.contains("plan.dxf"), "{last}");
    let dir = app.session.as_ref().unwrap_or_else(|| panic!("open")).dir();
    assert!(dir.join("plan.dxf").is_file());
}

#[test]
fn a_missing_key_is_said_in_the_panel() {
    let (ctx, mut app, _) = shop_app("chat-no-key");
    app.chat.connect = Box::new(|| Err(AgentError::NoKey("add one".to_string())));
    click_on(&ctx, &mut app, "Assistant");
    say(&ctx, &mut app, "Hello");
    let after = shown(&ctx, &mut app);
    assert!(
        after.iter().any(|t| t.contains("no API key: add one")),
        "{after:?}"
    );
    assert_eq!(app.chat.input, "Hello", "the message is kept to send again");
}

#[test]
fn opening_a_project_forgets_the_conversation() {
    let (ctx, mut app, _) = shop_app("chat-first");
    proposes_a_node(&mut app);
    click_on(&ctx, &mut app, "Assistant");
    say(&ctx, &mut app, "Add a node.");
    let (dir, _) = crate::scene::tests::shop("chat-second");
    app.opened(crate::session::Session::open(&dir, Box::new(|| {})));
    let after = shown(&ctx, &mut app);
    assert!(!after.iter().any(|t| t.starts_with("You:")), "{after:?}");
}
