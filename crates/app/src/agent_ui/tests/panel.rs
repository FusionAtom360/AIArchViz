use super::*;

#[test]
fn an_agent_proposal_appears_in_the_panel_with_its_echo() {
    let (ctx, mut app, _) = shop_app("agent-panel");
    let before = shown(&ctx, &mut app);
    assert!(!before.iter().any(|t| t == "Discard"), "{before:?}");
    let (_, echo) = propose(&app, 1);
    assert!(!echo.is_empty());
    // The note that Confirm does not commit is in the details, in the
    // Assistant tab; the echo and the buttons are in the bar (T-333d).
    app.panel.tab = Tab::Assistant;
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
    app.panel.tab = crate::statechart::Tab::Assistant;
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
    app.panel.tab = crate::statechart::Tab::Assistant;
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
