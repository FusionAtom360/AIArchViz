use super::*;

const NAMES: &str = include_str!("../../../../eval/scenes/names.txt");
const DIMS: &str = include_str!("../../../../eval/scenes/dims.txt");

/// Proposes one command through the tools, as an agent does.
fn propose_command(app: &crate::App, kind: &str, args: Value) -> Value {
    let command = json!({
        "id": "00000000-0000-4000-8000-0000000000e1",
        "idempotency_key": "00000000-0000-4000-9000-0000000000e1",
        "kind": kind,
        "args": args,
    });
    call(app, "propose_edit", json!({"commands": [command]})).unwrap_or_else(|e| panic!("{e:?}"))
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
    // The reason is in the bar, the violation in the details (T-333d).
    app.panel.tab = Tab::Assistant;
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
    // The alternatives are in the details, in the Assistant tab (T-333d).
    app.panel.tab = Tab::Assistant;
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
        panel[start + 1..start + 5],
        ["Confirm", "Discard", "Details", "not confirmed"],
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
    let one =
        call(&app, "get_entity", json!({"label": "EQ-001"})).unwrap_or_else(|e| panic!("{e:?}"));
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

    // The question and its answers are in the Assistant tab (T-333d).
    app.panel.tab = Tab::Assistant;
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
            .any(|t| t == "Cannot commit: answer the question in the Assistant tab first."),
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
        ("agent_ui.rs", include_str!("../../agent_ui.rs")),
        ("agent_ui/bar.rs", include_str!("../../agent_ui/bar.rs")),
        (
            "proposal_bar_ui.rs",
            include_str!("../../proposal_bar_ui.rs"),
        ),
        ("bar_ui.rs", include_str!("../../bar_ui.rs")),
        ("info_ui.rs", include_str!("../../info_ui.rs")),
        ("main.rs", include_str!("../../main.rs")),
        ("review_ui.rs", include_str!("../../review_ui.rs")),
        ("session.rs", include_str!("../../session.rs")),
        ("view_ui.rs", include_str!("../../view_ui.rs")),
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
        .filter(|(n, l)| !(*n == "session.rs" || *n == "agent_ui/bar.rs") && !l.contains("review"))
        .collect();
    assert!(outside.is_empty(), "{outside:?}");
    // Only the proposal bar's code reaches it (T-333d).
    let in_ui = calls
        .iter()
        .filter(|(n, _)| *n == "agent_ui/bar.rs")
        .count();
    assert_eq!(in_ui, 1, "{calls:?}");
}
