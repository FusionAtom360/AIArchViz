use super::*;

/// Proposes a node, commits it, and says how the commit went (T-324).
struct Committer;

impl AgentBackend for Committer {
    fn provider(&self) -> &str {
        "scripted"
    }

    fn model(&self) -> &str {
        "scripted-1"
    }

    fn complete(&mut self, request: &Request<'_>) -> Result<Turn, AgentError> {
        let call = |name: &str, arguments: String| ToolCall {
            id: format!("c-{name}"),
            name: name.to_string(),
            arguments,
        };
        let mut turn = Turn::default();
        match request.messages.last() {
            Some(Message::User(_)) => {
                turn.calls = vec![call("propose_edit", node().to_string())];
            }
            Some(Message::ToolResult { content, .. }) => {
                let result: Value = serde_json::from_str(content).unwrap_or_default();
                match result["status"].as_str() {
                    Some("committed") => turn.text = "It is committed.".to_string(),
                    Some("pending_confirmation") => {
                        turn.text = "Not confirmed yet.".to_string();
                    }
                    _ => {
                        let args = json!({"proposal_id": result["proposal_id"]});
                        turn.calls = vec![call("commit_proposal", args.to_string())];
                    }
                }
            }
            _ => turn.text = "Ready.".to_string(),
        }
        Ok(turn)
    }
}

/// T-324: the panel keeps the exchange open while the assistant's commit
/// waits, the user's Confirm lets that commit return, and the app does
/// not commit it a second time.
#[test]
fn a_confirm_while_the_assistant_waits_lets_its_commit_return() {
    let (ctx, mut app, _) = shop_app("chat-waits");
    app.chat.connect = Box::new(|| Ok(Box::new(Committer)));
    let session = app.session.as_ref().unwrap_or_else(|| panic!("open"));
    session
        .set_confirm_wait(Duration::from_secs(20))
        .unwrap_or_else(|e| panic!("{e}"));
    click_on(&ctx, &mut app, "Assistant");
    let v = version(&app);
    app.chat.input = "Add a node.".to_string();
    click_on(&ctx, &mut app, "Send");
    let start = Instant::now();
    loop {
        let now = shown(&ctx, &mut app);
        if now
            .iter()
            .any(|t| t == "The assistant is waiting for your Confirm.")
        {
            assert!(app.chat.busy(), "the exchange stays open");
            assert!(
                now.iter()
                    .any(|t| t == "Waiting for your Confirm in Agent proposals..."),
                "{now:?}"
            );
            break;
        }
        assert!(start.elapsed() < Duration::from_secs(20), "{now:?}");
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(version(&app), v, "nothing commits before the user does");
    click_on(&ctx, &mut app, "Confirm");
    finish(&ctx, &mut app);
    assert_eq!(version(&app), v + 1, "{}", app.status());
    let after = shown(&ctx, &mut app);
    assert!(
        after.iter().any(|t| t == "Assistant: It is committed."),
        "{after:?}"
    );
    assert!(!after.iter().any(|t| t == "Discard"), "{after:?}");
}

/// What the window asked the system to copy while `label` was clicked.
fn copied_by_click(ctx: &eframe::egui::Context, app: &mut App, label: &str) -> String {
    use eframe::egui;
    let drawn = texts(ctx, app);
    let at = drawn
        .iter()
        .find(|(t, _)| t == label)
        .map(|(_, r)| r.center())
        .unwrap_or_else(|| panic!("{label} not drawn: {drawn:?}"));
    let mut copied = String::new();
    for n in 0..3 {
        let mut i = crate::test_support::input(egui::Pos2::new(at.x, at.y));
        if n == 0 {
            for pressed in [true, false] {
                i.events.push(egui::Event::PointerButton {
                    pos: at,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: egui::Modifiers::default(),
                });
            }
        }
        let mut o = ctx.run_ui(i, |ui| app.layout(ui));
        // egui panics on a dropped texture upload, and any frame may have one.
        o.textures_delta.clear();
        for command in o.platform_output.commands {
            if let egui::OutputCommand::CopyText(t) = command {
                copied = t;
            }
        }
    }
    copied
}

/// T-330: speaker, message and each committed echo; not the disclosure.
#[test]
fn the_transcript_of_a_short_exchange_is_plain_text() {
    let (ctx, mut app, _) = shop_app("chat-transcript");
    proposes_a_node(&mut app);
    click_on(&ctx, &mut app, "Assistant");
    say(&ctx, &mut app, "Add a node.");
    click_on(&ctx, &mut app, "Confirm");
    let text = app.chat.transcript();
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(lines.len(), 3, "{text:?}");
    assert_eq!(lines[0], "You: Add a node.");
    assert_eq!(lines[1], "Assistant: Press Confirm to add the node.");
    assert!(lines[2].starts_with("Committed: "), "{text:?}");
    assert!(!text.contains(DISCLOSURE), "{text:?}");
    // The button copies exactly this text.
    let copied = copied_by_click(&ctx, &mut app, "Copy transcript");
    assert_eq!(copied, text);
}

/// T-330: an error line can quote the provider; it is not copied, and no
/// key reaches the text.
#[test]
fn the_transcript_holds_no_key() {
    let (ctx, mut app, _) = shop_app("chat-transcript-key");
    let key = "sk-SECRET-0123456789";
    app.chat.connect = Box::new(move || Err(AgentError::NoKey(format!("rejected {key}"))));
    click_on(&ctx, &mut app, "Assistant");
    say(&ctx, &mut app, "Hello");
    let shown_now = shown(&ctx, &mut app);
    assert!(shown_now.iter().any(|t| t.contains(key)), "{shown_now:?}");
    let text = app.chat.transcript();
    assert!(!text.contains(key), "{text:?}");
    assert!(!text.contains(DISCLOSURE), "{text:?}");
    assert!(!text.contains("Not sent"), "{text:?}");
    let copied = copied_by_click(&ctx, &mut app, "Copy transcript");
    assert!(!copied.contains(key), "{copied:?}");
}

/// A wait that runs out leaves the proposal; Confirm then commits it as
/// before.
#[test]
fn a_wait_that_runs_out_leaves_the_proposal_for_confirm() {
    let (ctx, mut app, _) = shop_app("chat-times-out");
    app.chat.connect = Box::new(|| Ok(Box::new(Committer)));
    let session = app.session.as_ref().unwrap_or_else(|| panic!("open"));
    session
        .set_confirm_wait(Duration::from_millis(100))
        .unwrap_or_else(|e| panic!("{e}"));
    click_on(&ctx, &mut app, "Assistant");
    let v = version(&app);
    say(&ctx, &mut app, "Add a node.");
    let after = shown(&ctx, &mut app);
    assert!(
        after.iter().any(|t| t == "Assistant: Not confirmed yet."),
        "{after:?}"
    );
    assert_eq!(version(&app), v);
    click_on(&ctx, &mut app, "Confirm");
    assert_eq!(version(&app), v + 1, "{}", app.status());
}
