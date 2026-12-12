//! The agent's proposals in the app (T-304b, spec 9.4, DEC-28): a panel that
//! lists what an agent has proposed, with its echo text, and where the user
//! confirms or discards it. Confirming an edit does not commit it: the agent
//! still calls commit_proposal. Confirming an export writes it (DEC-30). The
//! app also reports the user's view to the host
//! each frame, so get_view_context and the resolve tools answer (9.1, 9.3).
//! No business logic here: core and the host decide everything.

use crate::{App, proposal_state};
use archviz_cli::host::Confirmed;
use eframe::egui;
use std::collections::BTreeSet;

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

    /// Commits without the user's confirmation, newest last, each with what
    /// it left as Proposed and what moved (DEC-42), and marks those
    /// entities on the plan until the user has seen them.
    pub(crate) fn auto_commit_log(&mut self, ui: &mut egui::Ui) {
        let Some(session) = &self.session else {
            self.plan.auto_marked.clear();
            return;
        };
        let records = session.auto_commits();
        let unseen = records.get(self.auto_seen..).unwrap_or(&[]);
        self.plan.auto_marked = unseen
            .iter()
            .flat_map(|r| r.entities.iter().copied())
            .collect();
        if records.is_empty() {
            return;
        }
        let mut seen = false;
        let proposed = crate::plan_view::PROPOSED;
        egui::CollapsingHeader::new(format!(
            "Committed without review ({}, {} not yet seen)",
            records.len(),
            unseen.len()
        ))
        .default_open(!unseen.is_empty())
        .show(ui, |ui| {
            let undo = session.step_len(crate::session::Step::Undo);
            if undo > 1 {
                ui.label(format!("Undo reverses {undo} commits at once."));
            }
            for r in records.iter().rev().take(10) {
                ui.label(format!(
                    "Version {} by {}: {}",
                    r.sequence,
                    r.actor,
                    r.echo.join(" ")
                ));
                for line in &r.proposed {
                    ui.colored_label(proposed, format!("  Proposed: {line}"));
                }
                for line in &r.consequences {
                    ui.colored_label(proposed, format!("  Moved as a consequence: {line}"));
                }
            }
            if !unseen.is_empty() && ui.button("Seen: stop marking them on the plan").clicked() {
                seen = true;
            }
        });
        if seen {
            self.auto_seen = records.len();
        }
    }

    /// Commits the built-in agent's proposals the level allows, with no
    /// Confirm: the agent's own commit_proposal would, and the chat says so.
    fn auto_commit_chat_proposals(&mut self) {
        let Some(session) = &self.session else {
            return;
        };
        for p in session.proposals() {
            let key = p.id.to_string();
            let ready = !p.export && !p.stale && !p.confirmed && !p.blocked;
            if !(ready && self.chat.owns(&key) && session.auto_commit_allows(p.id)) {
                continue;
            }
            self.message = match session.commit_proposal(p.id) {
                Ok(()) => {
                    let record = session.auto_commits().pop();
                    let (proposed, moved) = record
                        .map(|r| (r.proposed, r.consequences))
                        .unwrap_or_default();
                    self.chat
                        .auto_committed(&key, &p.echo.join(" "), &proposed, &moved);
                    "Agent proposal committed without review.".to_string()
                }
                Err(e) => format!("Agent proposal not committed: {e}"),
            };
        }
    }

    /// Commits the assistant's proposals the user confirmed while its
    /// exchange was open but that it never committed (it ended the exchange
    /// first, T-324): the user's Confirm is not left waiting for a call that
    /// will not come. Earlier proposals of a queue go first.
    fn commit_confirmed_chat_proposals(&mut self) {
        let Some(session) = &self.session else {
            return;
        };
        if self.chat.busy() {
            return;
        }
        let proposals = session.proposals();
        let queue = session.queued();
        let mut ids: Vec<_> = queue.clone();
        ids.extend(
            proposals
                .iter()
                .map(|p| p.id)
                .filter(|id| !queue.contains(id)),
        );
        for id in ids {
            let key = id.to_string();
            let Some(p) = proposals.iter().find(|p| p.id == id) else {
                continue;
            };
            if p.export || p.stale || !p.confirmed || p.blocked || !self.chat.owns(&key) {
                continue;
            }
            self.message = match session.commit_proposal(id) {
                Ok(()) => {
                    self.chat.committed(&key, &p.echo.join(" "));
                    "Agent proposal committed.".to_string()
                }
                Err(e) => format!("Agent proposal not committed: {e}"),
            };
        }
    }

    /// The panel of agent proposals; nothing is drawn when there are none.
    pub(crate) fn agent_panel(&mut self, ui: &mut egui::Ui) {
        self.commit_confirmed_chat_proposals();
        self.auto_commit_chat_proposals();
        self.auto_commit_log(ui);
        let Some(session) = &self.session else {
            return;
        };
        let proposals = session.proposals();
        if proposals.is_empty() {
            return;
        }
        let mut confirm = None;
        let mut confirm_all = false;
        let waiting = session.waiting();
        let queued = session.queued();
        let mut discard = None;
        let mut answer = None;
        let mut pick = None;
        let on_plan = self.agent_overlay.shown();
        let plan_note = self.agent_overlay.note();
        // A question can hold several proposals; it is asked under the first.
        let mut asked = BTreeSet::new();
        let chat = &self.chat;
        let from_chat = |id: &archviz_core::Uuid| chat.owns(&id.to_string());
        egui::Frame::group(ui.style())
            .stroke(egui::Stroke::new(2.0, crate::plan_view::PROPOSED))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.strong("Agent proposals (not yet committed)");
                if proposals
                    .iter()
                    .any(|p| !p.export && !p.blocked && !from_chat(&p.id))
                {
                    ui.label(
                        "Confirming does not commit: the agent still calls commit_proposal \
                         after you confirm.",
                    );
                }
                for p in &proposals {
                    ui.separator();
                    // Clicking the echo picks the proposal the plan draws.
                    for line in &p.echo {
                        let picked = ui.add(
                            egui::Label::new(egui::RichText::new(line).strong())
                                .sense(egui::Sense::click()),
                        );
                        if picked.clicked() && !p.export {
                            pick = Some(p.id);
                        }
                    }
                    if on_plan == Some(p.id)
                        && let Some(why) = plan_note
                    {
                        ui.label(format!("The plan cannot show this proposal: {why}."));
                    }
                    let lines = proposal_state::lines(p, || session.document());
                    if !lines.is_empty() {
                        // Scrolls, so a long list leaves Confirm in reach.
                        egui::ScrollArea::vertical()
                            .id_salt(p.id.to_string())
                            .max_height(200.0)
                            .show(ui, |ui| {
                                for line in &lines {
                                    ui.label(line);
                                }
                            });
                    }
                    for q in p.holds.iter().filter(|q| q.open) {
                        if !asked.insert(q.question) {
                            continue;
                        }
                        ui.label(proposal_state::ask(q));
                        egui::ScrollArea::vertical()
                            .id_salt(("question", q.question))
                            .max_height(100.0)
                            .show(ui, |ui| {
                                ui.horizontal_wrapped(|ui| {
                                    for (pick, name) in q.names.iter().enumerate() {
                                        if ui.button(name).clicked() {
                                            answer = Some((q.question, Some(pick)));
                                        }
                                    }
                                    if ui.button(proposal_state::DISMISS).clicked() {
                                        answer = Some((q.question, None));
                                    }
                                });
                            });
                    }
                    let refusal = proposal_state::refusal(p);
                    ui.label(if p.stale {
                        "stale: the project changed after this was proposed; discard it"
                    } else if let Some(why) = &refusal {
                        why
                    } else if p.export {
                        "Confirm writes this file."
                    } else if p.confirmed {
                        "You confirmed this; the agent can now commit it."
                    } else if waiting.contains(&p.id) {
                        "The assistant is waiting for your Confirm."
                    } else if from_chat(&p.id) {
                        "Confirm commits this."
                    } else {
                        "not confirmed"
                    });
                    ui.horizontal(|ui| {
                        let can = !p.confirmed && !p.stale && !p.blocked;
                        if ui.add_enabled(can, egui::Button::new("Confirm")).clicked() {
                            confirm = Some(p.id);
                        }
                        if ui.button("Discard").clicked() {
                            discard = Some(p.id);
                        }
                    });
                }
                // Proposals queued behind one another are confirmed in order
                // with one click, stopping at the first that fails (T-324).
                if queued.len() > 1 {
                    ui.separator();
                    if ui
                        .button(format!("Confirm all ({})", queued.len()))
                        .on_hover_text("Confirms them in order and stops at the first that fails.")
                        .clicked()
                    {
                        confirm_all = true;
                    }
                }
            });
        if confirm_all {
            // The assistant commits them itself while its exchange is open.
            let commit =
                !self.chat.busy() && queued.iter().all(|id| self.chat.owns(&id.to_string()));
            let done = session.confirm_all(&queued, commit);
            if commit {
                for id in &done.confirmed {
                    let echo = proposals
                        .iter()
                        .find(|p| p.id == *id)
                        .map(|p| p.echo.join(" "))
                        .unwrap_or_default();
                    self.chat.committed(&id.to_string(), &echo);
                }
            }
            let what = if commit { "committed" } else { "confirmed" };
            self.message = match &done.failed {
                None => format!("{} proposals {what}.", done.confirmed.len()),
                Some((_, e)) => format!(
                    "{} proposals {what}; stopped: {}. {} left pending.",
                    done.confirmed.len(),
                    e.message,
                    done.left.len() + 1
                ),
            };
        }
        if let Some(id) = pick {
            self.agent_overlay.select(id);
        }
        if let Some((question, pick)) = answer {
            self.message = match session.answer_question(question, pick) {
                Ok(()) => "Question answered.".to_string(),
                Err(e) => format!("Question not answered: {e}"),
            };
        }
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
                // While the agent's exchange is open it holds the commit:
                // its commit_proposal is waiting for this Confirm (T-324).
                Ok(Confirmed::Edit) if self.chat.owns(&key) && !self.chat.busy() => {
                    match session.commit_proposal(id) {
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
                    }
                }
                Ok(Confirmed::Edit) if self.chat.owns(&key) => {
                    "Confirmed; the assistant commits it.".to_string()
                }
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

    /// T-324: proposals queued behind one another are confirmed in order by
    /// one click.
    #[test]
    fn confirm_all_confirms_a_queue_in_one_click() {
        let (ctx, mut app, _) = shop_app("agent-confirm-all");
        let (a, _) = propose(&app, 1);
        let queued = json!({"commands": [node(2)], "after": a});
        call(&app, "propose_edit", queued).unwrap_or_else(|e| panic!("{e:?}"));
        let before = shown(&ctx, &mut app);
        assert!(before.iter().any(|t| t == "Confirm all (2)"), "{before:?}");
        let v = version(&app);
        click_on(&ctx, &mut app, "Confirm all (2)");
        let session = app.session.as_ref().unwrap_or_else(|| panic!("open"));
        let proposals = session.proposals();
        assert_eq!(proposals.len(), 2);
        assert!(proposals.iter().all(|p| p.confirmed && !p.stale));
        assert_eq!(version(&app), v, "the agent commits, in order");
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

    /// T-322: at the user's level an agent's commit_proposal commits with no
    /// Confirm and the panel lists it; at off it waits, as 9.4 says.
    #[test]
    fn an_agent_commits_without_confirm_only_at_the_users_level() {
        use archviz_core::AutoCommit;
        let (ctx, mut app, _) = shop_app("agent-auto");
        fn session(app: &crate::App) -> &crate::session::Session {
            app.session.as_ref().unwrap_or_else(|| panic!("open"))
        }
        assert_eq!(session(&app).auto_commit(), AutoCommit::Off);
        let (id, _) = propose(&app, 2);
        let v = version(&app);
        let out = call(&app, "commit_proposal", json!({"proposal_id": id}))
            .unwrap_or_else(|e| panic!("{e:?}"));
        assert_eq!(out["status"], "pending_confirmation");
        assert!(session(&app).auto_commits().is_empty());
        assert!(
            !shown(&ctx, &mut app)
                .iter()
                .any(|t| t.contains("Committed without review"))
        );

        session(&app)
            .set_auto_commit(AutoCommit::AllButBlocked)
            .unwrap_or_else(|e| panic!("{e}"));
        let out = call(&app, "commit_proposal", json!({"proposal_id": id}))
            .unwrap_or_else(|e| panic!("{e:?}"));
        assert_eq!(out["status"], "committed", "{out}");
        assert_eq!(version(&app), v + 1);
        let records = session(&app).auto_commits();
        assert_eq!(records.len(), 1);
        assert_eq!(records[0].actor, "mcp");
        let panel = shown(&ctx, &mut app);
        assert!(
            panel
                .iter()
                .any(|t| t.contains("Committed without review (1, 1 not yet seen)")),
            "{panel:?}"
        );
    }

    /// T-323: three commits of one exchange are one Undo, the panel says so
    /// before it is pressed, and the status line says so after.
    #[test]
    fn the_panel_says_how_many_commits_an_undo_reverses() {
        use archviz_core::AutoCommit;
        let (ctx, mut app, _) = shop_app("agent-run-undo");
        fn session(app: &crate::App) -> &crate::session::Session {
            app.session.as_ref().unwrap_or_else(|| panic!("open"))
        }
        session(&app)
            .set_auto_commit(AutoCommit::AllButBlocked)
            .unwrap_or_else(|e| panic!("{e}"));
        let v = version(&app);
        for n in 2..=4 {
            let (id, _) = propose(&app, n);
            let out = call(&app, "commit_proposal", json!({"proposal_id": id}))
                .unwrap_or_else(|e| panic!("{e:?}"));
            assert_eq!(out["status"], "committed", "{out}");
        }
        assert_eq!(version(&app), v + 3);
        let panel = shown(&ctx, &mut app);
        assert!(
            panel
                .iter()
                .any(|t| t.contains("Undo reverses 3 commits at once.")),
            "{panel:?}"
        );
        let done = session(&app)
            .step(crate::session::Step::Undo)
            .unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(done, "Undid 3 commits made by one agent run");
        assert_eq!(session(&app).step_len(crate::session::Step::Redo), 3);
    }

    /// T-322: the level belongs to the project; opening it reads the level
    /// back, and a project with none reads as off.
    #[test]
    fn opening_a_project_reads_its_level() {
        use archviz_core::AutoCommit;
        let (_ctx, mut app, _) = shop_app("agent-level");
        let dir = app
            .session
            .as_ref()
            .unwrap_or_else(|| panic!("open"))
            .dir()
            .to_path_buf();
        let reopen = |app: &mut crate::App| {
            app.session = None;
            app.opened(crate::session::Session::open(&dir, Box::new(|| {})));
        };
        reopen(&mut app);
        assert_eq!(app.settings.auto_commit, AutoCommit::Off);
        app.session
            .as_ref()
            .unwrap_or_else(|| panic!("open"))
            .set_auto_commit(AutoCommit::Unambiguous)
            .unwrap_or_else(|e| panic!("{e}"));
        reopen(&mut app);
        assert_eq!(app.settings.auto_commit, AutoCommit::Unambiguous);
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

    const NAMES: &str = include_str!("../../eval/scenes/names.txt");
    const DIMS: &str = include_str!("../../eval/scenes/dims.txt");

    /// Proposes one command through the tools, as an agent does.
    fn propose_command(app: &crate::App, kind: &str, args: Value) -> Value {
        let command = json!({
            "id": "00000000-0000-4000-8000-0000000000e1",
            "idempotency_key": "00000000-0000-4000-9000-0000000000e1",
            "kind": kind,
            "args": args,
        });
        call(app, "propose_edit", json!({"commands": [command]}))
            .unwrap_or_else(|e| panic!("{e:?}"))
    }

    /// The REVIEW-3 H-1 move: EQ-001 ten feet east on the `names` scene.
    fn blocked_move(app: &crate::App) -> Value {
        let found =
            call(app, "get_entity", json!({"label": "EQ-001"})).unwrap_or_else(|e| panic!("{e:?}"));
        propose_command(
            app,
            "move_occurrence",
            json!({
                "occurrence": found["id"],
                "axis": "x",
                "motion": {"kind": "delta", "delta": "10 ft"},
                "edit": null,
                "absorb": [],
            }),
        )
    }

    fn move_wall_east(app: &crate::App, doc: &archviz_core::Document, label: &str) -> Value {
        let wall = wall_id(doc, label);
        propose_command(
            app,
            "move_wall",
            json!({
                "wall": wall,
                "reference": {"kind": "wall_center", "wall": wall},
                "motion": {"kind": "delta", "delta": "1 ft"},
                "edit": null,
                "absorb": [],
            }),
        )
    }

    /// T-381 Done when: a blocked proposal shows its reason, Confirm is
    /// disabled and `confirm` refuses it.
    #[test]
    fn a_blocked_proposal_says_why_and_cannot_be_confirmed() {
        let (ctx, mut app, _) = scene_app("agent-blocked", NAMES);
        assert_eq!(blocked_move(&app)["blocked"], true);
        let panel = shown(&ctx, &mut app);
        assert!(
            panel
                .iter()
                .any(|t| t.starts_with("Cannot commit: it breaks a validity rule")),
            "{panel:?}"
        );
        assert!(
            panel
                .iter()
                .any(|t| t.starts_with("Violation: occurrence overlap") && t.contains("EQ-001")),
            "{panel:?}"
        );
        assert!(!panel.iter().any(|t| t == "not confirmed"), "{panel:?}");

        let message = app.message.clone();
        click_on(&ctx, &mut app, "Confirm");
        assert_eq!(app.message, message, "a disabled button does nothing");
        let session = app.session.as_ref().unwrap_or_else(|| panic!("open"));
        let id = session.proposals()[0].id;
        assert!(!session.proposals()[0].confirmed);
        assert!(session.confirm_proposal(id).is_err());
        assert!(!session.proposals()[0].confirmed);
    }

    /// T-381 Done when: a proposal with a PolicyChoice shows each alternative
    /// before Confirm.
    #[test]
    fn a_policy_choice_shows_each_alternative_before_confirm() {
        let (ctx, mut app, doc) = scene_app("agent-policy", DIMS);
        let out = move_wall_east(&app, &doc, "W-002");
        assert_eq!(out["blocked"], false, "{out}");
        let candidates: Vec<&Value> = out["details"]
            .as_array()
            .map(|d| d.iter().filter(|i| i["type"] == "candidate").collect())
            .unwrap_or_default();
        assert!(!candidates.is_empty(), "{out}");
        let panel = shown(&ctx, &mut app);
        for c in candidates {
            let name = c["name"]["untrusted"].as_str().unwrap_or_default();
            let line = format!("Alternative: {name}");
            assert!(panel.contains(&line), "{line:?} not in {panel:?}");
            for d in c["dimensions"].as_array().into_iter().flatten() {
                let what = d["what"]["untrusted"].as_str().unwrap_or_default();
                let from = d["from"].as_str().unwrap_or_default();
                let to = d["to"].as_str().unwrap_or_default();
                let line = format!("  {what}: {from} to {to}");
                assert!(panel.contains(&line), "{line:?} not in {panel:?}");
            }
        }
        assert!(
            panel.iter().any(|t| t.starts_with("Also changes: ")),
            "{panel:?}"
        );
        assert!(panel.iter().any(|t| t == "not confirmed"), "{panel:?}");
    }

    /// T-381 Done when: a clean proposal looks and commits as now.
    #[test]
    fn a_clean_proposal_adds_nothing_to_the_panel() {
        let mut app = crate::App::new();
        let ctx = context();
        fresh_project(&mut app, "agent-clean");
        let (_, echo) = propose(&app, 5);
        let panel = shown(&ctx, &mut app);
        let start = panel
            .iter()
            .position(|t| *t == echo[0])
            .unwrap_or_else(|| panic!("{panel:?}"));
        assert_eq!(
            panel[start + 1..start + 4],
            ["not confirmed", "Confirm", "Discard"],
            "{panel:?}"
        );
        let session = app.session.as_ref().unwrap_or_else(|| panic!("open"));
        let id = session.proposals()[0].id;
        assert!(session.confirm_proposal(id).is_ok());
    }

    /// T-387: a held proposal asks what was meant; the pick releases it.
    #[test]
    fn a_held_proposal_asks_and_the_pick_releases_it() {
        let (ctx, mut app, _) = scene_app("agent-held", NAMES);
        // Every item in the scene: which one is a Referent ambiguity.
        let found = call(&app, "resolve_reference", json!({"kind": "occurrence"}))
            .unwrap_or_else(|e| panic!("{e:?}"));
        assert_eq!(found["ambiguity"]["kind"], "referent", "{found}");
        let one = call(&app, "get_entity", json!({"label": "EQ-001"}))
            .unwrap_or_else(|e| panic!("{e:?}"));
        let out = propose_command(
            &app,
            "move_occurrence",
            json!({
                "occurrence": one["id"],
                "axis": "x",
                "motion": {"kind": "delta", "delta": "1 in"},
                "edit": null,
                "absorb": [],
            }),
        );
        assert_eq!(out["held"], true, "{out}");

        let panel = shown(&ctx, &mut app);
        for want in [
            "Which one did you mean?",
            "EQ-001",
            "EQ-002",
            "Not a question",
        ] {
            assert!(panel.iter().any(|t| t == want), "{want} not in {panel:?}");
        }
        assert!(
            panel
                .iter()
                .any(|t| t == "Cannot commit: answer the question above first."),
            "{panel:?}"
        );
        click_on(&ctx, &mut app, "Confirm");
        let session = app.session.as_ref().unwrap_or_else(|| panic!("open"));
        assert!(!session.proposals()[0].confirmed);

        click_on(&ctx, &mut app, "EQ-001");
        let panel = shown(&ctx, &mut app);
        assert!(
            !panel.iter().any(|t| t == "Which one did you mean?"),
            "{panel:?}"
        );
        assert!(panel.iter().any(|t| t == "not confirmed"), "{panel:?}");
        click_on(&ctx, &mut app, "Confirm");
        let session = app.session.as_ref().unwrap_or_else(|| panic!("open"));
        assert!(session.proposals()[0].confirmed, "{}", app.status());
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
