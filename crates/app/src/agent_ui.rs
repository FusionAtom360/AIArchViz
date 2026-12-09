//! The agent's proposals in the app (T-304b, spec 9.4, DEC-28): a panel that
//! lists what an agent has proposed, with its echo text, and where the user
//! confirms or discards it. Confirming an edit does not commit it: the agent
//! still calls commit_proposal. Confirming an export writes it (DEC-30). The
//! app also reports the user's view to the host
//! each frame, so get_view_context and the resolve tools answer (9.1, 9.3).
//! No business logic here: core and the host decide everything.

use crate::App;
use archviz_cli::host::Confirmed;
use eframe::egui;

impl App {
    /// Sends the view the user is in (the 3D camera when the 3D view is
    /// shown, otherwise the plan, 9.3) to the host, with the selection
    /// sorted; called once per frame.
    pub(crate) fn report_view(&self) {
        if let Some(session) = &self.session {
            let mut context = self.current_view_context();
            context.selection.sort();
            context.selection.dedup();
            session.report_view(context);
        }
    }

    /// The panel of agent proposals; nothing is drawn when there are none.
    pub(crate) fn agent_panel(&mut self, ui: &mut egui::Ui) {
        let Some(session) = &self.session else {
            return;
        };
        let proposals = session.proposals();
        if proposals.is_empty() {
            return;
        }
        let mut confirm = None;
        let mut discard = None;
        let chat = &self.chat;
        let from_chat = |id: &archviz_core::Uuid| chat.owns(&id.to_string());
        egui::Frame::group(ui.style())
            .stroke(egui::Stroke::new(2.0, crate::plan_view::PROPOSED))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.strong("Agent proposals (not yet committed)");
                if proposals.iter().any(|p| !p.export && !from_chat(&p.id)) {
                    ui.label(
                        "Confirming does not commit: the agent still calls commit_proposal \
                         after you confirm.",
                    );
                }
                for p in &proposals {
                    ui.separator();
                    for line in &p.echo {
                        ui.label(egui::RichText::new(line).strong());
                    }
                    ui.label(if p.stale {
                        "stale: the project changed after this was proposed; discard it"
                    } else if p.export {
                        "Confirm writes this file."
                    } else if from_chat(&p.id) {
                        "Confirm commits this."
                    } else if p.confirmed {
                        "You confirmed this; the agent can now commit it."
                    } else {
                        "not confirmed"
                    });
                    ui.horizontal(|ui| {
                        if ui
                            .add_enabled(!p.confirmed && !p.stale, egui::Button::new("Confirm"))
                            .clicked()
                        {
                            confirm = Some(p.id);
                        }
                        if ui.button("Discard").clicked() {
                            discard = Some(p.id);
                        }
                    });
                }
            });
        if let Some(id) = confirm {
            let key = id.to_string();
            self.message = match session.confirm_proposal(id) {
                Ok(Confirmed::Exported(done)) => {
                    if self.chat.owns(&key) {
                        self.chat.exported(&key, &done.destination);
                    }
                    let notice = done.notice.map(|n| format!(" {n}")).unwrap_or_default();
                    format!("Exported to {}.{notice}", done.destination)
                }
                Ok(Confirmed::Edit) if self.chat.owns(&key) => match session.commit_proposal(id) {
                    Ok(()) => {
                        let echo = proposals
                            .iter()
                            .find(|p| p.id == id)
                            .map(|p| p.echo.join(" "))
                            .unwrap_or_default();
                        self.chat.committed(&key, &echo);
                        "Agent proposal committed.".to_string()
                    }
                    Err(e) => format!("Agent proposal not committed: {e}"),
                },
                Ok(Confirmed::Edit) => {
                    "Agent proposal confirmed; the agent can commit it.".to_string()
                }
                Err(e) => format!("Agent proposal not confirmed: {e}"),
            };
        }
        if let Some(id) = discard {
            self.message = match session.discard_proposal(id) {
                Ok(()) => "Agent proposal discarded.".to_string(),
                Err(e) => format!("Agent proposal not discarded: {e}"),
            };
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::scene::Entity;
    use crate::test_support::*;
    use archviz_cli::host::Attached;
    use serde_json::{Value, json};

    fn node(n: u32) -> Value {
        json!({
            "id": format!("00000000-0000-4000-8000-0000000000{n:02x}"),
            "idempotency_key": format!("00000000-0000-4000-9000-0000000000{n:02x}"),
            "kind": "create_node",
            "args": {"x": 25_400_000 * i64::from(n), "y": -25_400_000}
        })
    }

    fn call(app: &crate::App, tool: &str, args: Value) -> Result<Value, archviz_cli::CliError> {
        let dir = app.session.as_ref().unwrap_or_else(|| panic!("open")).dir();
        Attached::open(dir)
            .unwrap_or_else(|e| panic!("{e:?}"))
            .call(tool, &args)
    }

    fn propose(app: &crate::App, n: u32) -> (String, Vec<String>) {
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

    #[test]
    fn an_agent_proposal_appears_in_the_panel_with_its_echo() {
        let (ctx, mut app, _) = shop_app("agent-panel");
        let before = shown(&ctx, &mut app);
        assert!(!before.iter().any(|t| t == "Discard"), "{before:?}");
        let (_, echo) = propose(&app, 1);
        assert!(!echo.is_empty());
        let after = shown(&ctx, &mut app);
        for line in &echo {
            assert!(after.contains(line), "echo {line:?} not in {after:?}");
        }
        for label in ["Confirm", "Discard"] {
            assert!(after.iter().any(|t| t == label), "{label} not in {after:?}");
        }
        assert!(
            after.iter().any(|t| t.contains("does not commit")),
            "the panel says Confirm does not commit: {after:?}"
        );
        assert!(
            after.iter().any(|t| t.contains("not confirmed")),
            "{after:?}"
        );
    }

    #[test]
    fn confirm_lets_the_agent_commit_and_the_log_holds_the_entry() {
        let (ctx, mut app, _) = shop_app("agent-confirm");
        let (id, _) = propose(&app, 2);
        let v = version(&app);
        let out = call(&app, "commit_proposal", json!({"proposal_id": id}))
            .unwrap_or_else(|e| panic!("{e:?}"));
        assert_eq!(out["status"], "pending_confirmation");
        assert_eq!(version(&app), v);

        assert!(!click_on(&ctx, &mut app, "Confirm"), "{}", app.status());
        assert_eq!(version(&app), v, "Confirm does not commit");
        let waiting = shown(&ctx, &mut app);
        assert!(
            waiting.iter().any(|t| t.contains("You confirmed")),
            "{waiting:?}"
        );

        let out = call(&app, "commit_proposal", json!({"proposal_id": id}))
            .unwrap_or_else(|e| panic!("{e:?}"));
        assert_eq!(out["status"], "committed", "{out}");
        assert_eq!(version(&app), v + 1);
        let dir = app.session.as_ref().unwrap_or_else(|| panic!("open")).dir();
        let log = std::fs::read_to_string(dir.join("log.jsonl")).unwrap_or_default();
        assert!(
            log.contains(&format!("{:012x}", 0x02)),
            "log lacks the entry"
        );
        // The plan view refreshed: the new node is in the scene's version.
        let after = shown(&ctx, &mut app);
        assert!(
            !after.iter().any(|t| t == "Discard"),
            "a committed proposal leaves the panel: {after:?}"
        );
        assert_eq!(
            app.view.as_ref().map(|v| v.version),
            Some(v + 1),
            "the info panel shows the new version"
        );
    }

    #[test]
    fn discard_removes_the_proposal() {
        let (ctx, mut app, _) = shop_app("agent-discard");
        let (id, echo) = propose(&app, 3);
        assert!(!click_on(&ctx, &mut app, "Discard"));
        let after = shown(&ctx, &mut app);
        assert!(!after.contains(&echo[0]), "{after:?}");
        assert!(
            call(&app, "commit_proposal", json!({"proposal_id": id})).is_err(),
            "a discarded proposal cannot be committed"
        );
    }

    #[test]
    fn a_stale_proposal_is_marked_and_cannot_be_confirmed() {
        let (ctx, mut app, _) = shop_app("agent-stale");
        let (id, _) = propose(&app, 4);
        commit_node(&ctx, &mut app, 40);
        let after = shown(&ctx, &mut app);
        assert!(after.iter().any(|t| t.contains("stale")), "{after:?}");
        let v = version(&app);
        assert!(!click_on(&ctx, &mut app, "Confirm"));
        let out = call(&app, "commit_proposal", json!({"proposal_id": id}));
        assert!(
            out.is_err() || out.is_ok_and(|o| o["status"] != "committed"),
            "a stale proposal never commits"
        );
        assert_eq!(version(&app), v);
    }

    #[test]
    fn confirm_writes_an_agents_export() {
        let (ctx, mut app, _) = shop_app("agent-export");
        let asked = call(&app, "export_dxf", json!({"destination": "out/plan.dxf"}))
            .unwrap_or_else(|e| panic!("{e:?}"));
        assert_eq!(asked["status"], "pending_confirmation", "{asked}");
        let dir = app.session.as_ref().unwrap_or_else(|| panic!("open")).dir();
        let file = dir.join("out").join("plan.dxf");
        assert!(!file.exists());
        let panel = shown(&ctx, &mut app);
        for want in [
            "Export a DXF plan to out/plan.dxf",
            "Confirm writes this file.",
            "Confirm",
        ] {
            assert!(panel.iter().any(|t| t == want), "{want} not in {panel:?}");
        }
        assert!(
            !panel.iter().any(|t| t.contains("does not commit")),
            "{panel:?}"
        );
        assert!(!click_on(&ctx, &mut app, "Confirm"), "{}", app.status());
        assert!(file.exists(), "{}", app.status());
        let after = shown(&ctx, &mut app);
        assert!(!after.iter().any(|t| t == "Discard"), "{after:?}");
    }

    #[test]
    fn get_view_context_returns_what_the_plan_view_reports() {
        let (ctx, mut app, doc) = shop_app("agent-view-plan");
        let wall = wall_id(&doc, "W-001");
        app.plan.selected = Some(Entity::Wall(wall));
        // The pointer is on the top bar, off the plan.
        highlighted(&ctx, &mut app, eframe::egui::pos2(1.0, 1.0), vec![]);
        let got = call(&app, "get_view_context", json!({})).unwrap_or_else(|e| panic!("{e:?}"));
        assert_eq!(got["frame"], json!("plan"), "{got}");
        assert_eq!(got["selection"], json!([wall.to_string()]), "{got}");
        assert_eq!(got["hovered"], Value::Null, "{got}");

        // The pointer over a wall: that wall is the hovered entity.
        let shape = wall_shape(&app, "W-002");
        let at = wall_middle(&app, &shape);
        highlighted(&ctx, &mut app, at, vec![]);
        let got = call(&app, "get_view_context", json!({})).unwrap_or_else(|e| panic!("{e:?}"));
        assert_eq!(got["hovered"], json!(shape.id.to_string()), "{got}");

        // resolve_reference answers from the reported view.
        let got = call(&app, "resolve_reference", json!({"selected": true}))
            .unwrap_or_else(|e| panic!("{e:?}"));
        assert!(got.to_string().contains(&wall.to_string()), "{got}");
    }

    #[test]
    fn get_view_context_returns_what_the_3d_view_reports() {
        let (ctx, mut app, doc) = shop_app("agent-view-3d");
        app.view3d = true;
        app.viewer.camera.walk(1.0, 0.5, 0.0);
        app.viewer.selected = Some(wall_id(&doc, "W-001"));
        let _ = shown(&ctx, &mut app);
        let expected = app.viewer.context();
        let got = call(&app, "get_view_context", json!({})).unwrap_or_else(|e| panic!("{e:?}"));
        assert_eq!(got["frame"], json!(expected.frame), "{got}");
        assert!(got["frame"]["three_d"].is_object(), "{got}");
        assert_eq!(got["selection"], json!(expected.selection), "{got}");

        // Back to the plan: the frame follows the view the user is in.
        app.view3d = false;
        let _ = shown(&ctx, &mut app);
        let got = call(&app, "get_view_context", json!({})).unwrap_or_else(|e| panic!("{e:?}"));
        assert_eq!(got["frame"], json!("plan"), "{got}");
    }

    #[test]
    fn only_the_panels_confirm_button_confirms_a_proposal() {
        let files = [
            ("agent_ui.rs", include_str!("agent_ui.rs")),
            ("bar_ui.rs", include_str!("bar_ui.rs")),
            ("info_ui.rs", include_str!("info_ui.rs")),
            ("main.rs", include_str!("main.rs")),
            ("review_ui.rs", include_str!("review_ui.rs")),
            ("session.rs", include_str!("session.rs")),
            ("view_ui.rs", include_str!("view_ui.rs")),
        ];
        let mut calls = Vec::new();
        for (name, source) in files {
            let code = source.split("#[cfg(test)]").next().unwrap_or_default();
            for line in code.lines() {
                if line.contains(".confirm(") || line.contains("confirm_proposal(") {
                    calls.push((name, line.trim().to_string()));
                }
            }
        }
        let outside: Vec<_> = calls
            .iter()
            .filter(|(n, l)| !(*n == "session.rs" || *n == "agent_ui.rs") && !l.contains("review"))
            .collect();
        assert!(outside.is_empty(), "{outside:?}");
        let in_ui = calls.iter().filter(|(n, _)| *n == "agent_ui.rs").count();
        assert_eq!(in_ui, 1, "{calls:?}");
    }
}
