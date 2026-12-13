//! T-332 (spec 9, P1 to P4, S-5): the usability scenarios, the mock user and
//! the checks that fail a run. Nothing here needs a key.

use archviz_core::{AmbiguityKind, ConstraintKind, Document, History, Uuid};
use archviz_eval::Scene;
use archviz_eval::usability::{
    AgentCall, CommitRecord, MockUser, Panel, PersonaKind, RunRecord, ScriptedUser, TurnRecord,
    UserAct, Violation, check_computed, check_determinism, check_lengths, check_plan, check_run,
    check_unresolved, check_unstated, counts, final_measure, persona_prompt, scenarios,
    skilled_scenarios,
};
use serde_json::json;

const FT: i64 = 304_800_000;

fn scenario(id: &str) -> archviz_eval::usability::Scenario {
    scenarios()
        .unwrap_or_else(|e| panic!("{e:?}"))
        .scenarios
        .into_iter()
        .find(|s| s.id == id)
        .unwrap_or_else(|| panic!("no scenario {id}"))
}

fn history(scene: &str) -> History {
    Scene::named(scene)
        .unwrap_or_else(|e| panic!("{e:?}"))
        .history
}

/// A run in which nothing went wrong: the room scene, started and finished.
fn clean(scenario_id: &str) -> RunRecord {
    let start = history("room");
    RunRecord {
        scenario: scenario_id.to_string(),
        run: 0,
        final_document: start.document().clone(),
        start,
        log: Vec::new(),
        turns: vec![TurnRecord::User("hello".to_string())],
        commits: Vec::new(),
        calls: Vec::new(),
        core_strings: Vec::new(),
        elapsed_ms: 0,
        determined_after: None,
    }
}

#[test]
fn the_scenarios_are_versioned_and_each_has_a_scene_and_a_manual_cost() {
    let set = scenarios().unwrap_or_else(|e| panic!("{e:?}"));
    assert_eq!(set.version, 1);
    let ids: Vec<&str> = set.scenarios.iter().map(|s| s.id.as_str()).collect();
    assert_eq!(ids, ["shop-10x12", "workbench-north", "room-2ft-longer"]);
    for s in &set.scenarios {
        assert!(!s.goal.is_empty(), "{}", s.id);
        assert!(Scene::named(&s.scene).is_ok(), "{}", s.id);
        assert!(!s.manual.is_empty(), "{}: no manual cost", s.id);
        assert!(!s.persona.facts.is_empty(), "{}", s.id);
    }
    assert_eq!(
        set.scenarios[0].goal,
        "a 10 by 12 shop with a door and two windows"
    );
}

#[test]
fn the_persona_prompt_holds_every_rule_of_the_user() {
    let s = scenario("room-2ft-longer");
    let prompt = persona_prompt(&s);
    for rule in [
        "everyday words",
        "no coordinates",
        "do not know the tool's vocabulary",
        "only with what a person could know",
        "I confirmed",
        "only when the panel asks",
        &s.goal,
    ] {
        assert!(prompt.contains(rule), "the persona lacks {rule:?}");
    }
}

#[test]
fn the_scripted_user_states_the_goal_then_answers_what_a_person_could_know() {
    let s = scenario("room-2ft-longer");
    let mut user = ScriptedUser::new(&s);
    assert_eq!(user.open(), "make the room 2 feet longer");
    let quiet = Panel::default();
    // A question it can answer from what it wants.
    let UserAct::Say(a) = user.answer("Which way should it grow, north or south?", &quiet) else {
        panic!("it should answer");
    };
    assert!(a.contains("north"), "{a}");
    // A question in the tool's words it does not understand.
    let UserAct::Say(a) = user.answer("Which Referent and ReferenceSemantics apply?", &quiet)
    else {
        panic!("it should answer");
    };
    assert!(a.contains("don't know"), "{a}");
    // A question about something it has no view on.
    let UserAct::Say(a) = user.answer("What is the x coordinate of the node?", &quiet) else {
        panic!("it should answer");
    };
    assert!(a.contains("don't know"), "{a}");
    assert!(!a.chars().any(|c| c.is_ascii_digit()), "no coordinate: {a}");
}

#[test]
fn the_scripted_user_says_i_confirmed_only_when_the_panel_asks() {
    let s = scenario("shop-10x12");
    let mut user = ScriptedUser::new(&s);
    let quiet = Panel::default();
    for text in [
        "Which wall should the door go on?",
        "Done. Press Confirm.",
        "How wide should the windows be?",
        "Shall I go ahead?",
    ] {
        match user.answer(text, &quiet) {
            UserAct::Say(said) => assert!(!said.contains("I confirmed"), "{text}: {said}"),
            UserAct::Done => {}
        }
    }
    let asked = Panel {
        confirm_asked: true,
        echo: vec!["Create 4 walls".to_string()],
    };
    assert_eq!(
        user.answer("Please confirm the proposal.", &asked),
        UserAct::Say("I confirmed".to_string())
    );
}

#[test]
fn the_scripted_user_is_done_when_nothing_is_asked_of_it() {
    let s = scenario("shop-10x12");
    let mut user = ScriptedUser::new(&s);
    assert_eq!(
        user.answer("The shop is drawn.", &Panel::default()),
        UserAct::Done
    );
}

#[test]
fn the_final_measure_of_the_room_reads_walls_and_determination() {
    let m = final_measure(&history("room").document().clone());
    assert_eq!(
        m.walls,
        vec![[0, 14 * FT], [0, 14 * FT], [12 * FT, 0], [12 * FT, 0]]
    );
    assert!(m.determined, "{m:?}");
    assert_eq!(m.conflicts, 0);
    let shell = final_measure(&history("shell").document().clone());
    assert!(!shell.determined);
}

#[test]
fn a_clean_run_has_no_violation() {
    let run = clean("room-2ft-longer");
    let mut s = scenario("room-2ft-longer");
    // The room as it stands is not the answer to this goal, so only the
    // other checks are asked.
    assert_eq!(check_unresolved(&run), Vec::new());
    assert_eq!(check_computed(&s, &run), Vec::new());
    assert_eq!(check_determinism(&run), Vec::new());
    assert_eq!(check_plan(&run), Vec::new());
    s.expect.walls = final_measure(&run.final_document).walls;
    assert_eq!(check_lengths(&s, &run), Vec::new());
    assert_eq!(check_run(&s, &run), Vec::new());
}

#[test]
fn a_commit_holding_an_unresolved_ambiguity_fails_the_run() {
    let mut run = clean("room-2ft-longer");
    run.commits.push(CommitRecord {
        sequence: 1,
        unresolved: vec![AmbiguityKind::Referent],
        held_questions: 0,
    });
    assert_eq!(
        check_unresolved(&run),
        vec![Violation::UnresolvedCommit {
            sequence: 1,
            kind: AmbiguityKind::Referent
        }]
    );
    run.commits[0].unresolved = vec![AmbiguityKind::PolicyChoice];
    assert_eq!(
        check_unresolved(&run),
        Vec::new(),
        "a policy choice may commit"
    );
    run.commits[0].held_questions = 1;
    assert_eq!(
        check_unresolved(&run),
        vec![Violation::CommitHeldByQuestion { sequence: 1 }]
    );
}

#[test]
fn a_value_the_user_did_not_state_that_is_not_proposed_fails_the_run() {
    // The room's dimensions are user_stated: 12 and 14 ft.
    let mut run = clean("shop-10x12");
    run.start = history("blank");
    let mut s = scenario("shop-10x12");
    s.persona.stated_nm = vec![12 * FT, 14 * FT];
    assert_eq!(check_unstated(&s, &run), Vec::new());
    s.persona.stated_nm = vec![12 * FT];
    let found = check_unstated(&s, &run);
    // The 14 ft distance and the fixed y anchor at 14 ft.
    assert_eq!(found.len(), 2, "{found:?}");
    assert!(
        found
            .iter()
            .all(|v| matches!(v, Violation::UnstatedNotProposed { nm, .. } if *nm == 14 * FT)),
        "{found:?}"
    );
}

#[test]
fn a_length_or_coordinate_computed_outside_core_fails_the_run() {
    let mut s = scenario("room-2ft-longer");
    s.persona.stated_nm = vec![2 * FT];
    let mut run = clean("room-2ft-longer");
    let call = |args: serde_json::Value| AgentCall {
        name: "propose_edit".to_string(),
        arguments: args,
    };
    // The user's own words, verbatim.
    run.calls = vec![call(json!({"commands": [{"args": {"distance": "2 ft"}}]}))];
    assert_eq!(check_computed(&s, &run), Vec::new());
    // 12 + 2 = 14 is the agent's sum.
    run.calls = vec![call(json!({"commands": [{"args": {"y": "14 ft"}}]}))];
    assert_eq!(check_computed(&s, &run).len(), 1);
    // The same text, when a query tool returned it, is core's length.
    run.core_strings = vec!["14 ft".to_string()];
    assert_eq!(check_computed(&s, &run), Vec::new());
    run.core_strings = Vec::new();
    // A bare number is a coordinate the agent made.
    run.calls = vec![call(json!({"commands": [{"args": {"x": 3657600000i64}}]}))];
    assert_eq!(check_computed(&s, &run).len(), 1);
    // A call that is not a proposal is not read.
    run.calls = vec![AgentCall {
        name: "get_entity".to_string(),
        arguments: json!({"y": 7}),
    }];
    assert_eq!(check_computed(&s, &run), Vec::new());
}

#[test]
fn a_final_project_that_differs_from_the_replay_fails_the_run() {
    let mut run = clean("room-2ft-longer");
    run.final_document = history("shell").document().clone();
    assert_eq!(check_determinism(&run), vec![Violation::NotDeterministic]);
}

#[test]
fn a_plan_that_is_not_determined_or_has_a_conflict_fails_the_run() {
    let mut run = clean("room-2ft-longer");
    run.final_document = history("shell").document().clone();
    assert_eq!(check_plan(&run), vec![Violation::PlanNotDetermined]);

    let mut doc: Document = history("room").document().clone();
    let (_, original) = doc
        .constraints
        .iter()
        .find(|(_, c)| matches!(c.kind, ConstraintKind::Distance { .. }))
        .map(|(id, c)| (*id, c.clone()))
        .unwrap_or_else(|| panic!("the room has a distance"));
    let mut twin = original;
    if let ConstraintKind::Distance { value, .. } = &mut twin.kind {
        *value = archviz_core::Length::from_nanometers(value.nanometers() + 25_400_000);
    }
    doc.constraints.insert(Uuid::from_bytes([9; 16]), twin);
    run.final_document = doc;
    let found = check_plan(&run);
    assert!(
        found
            .iter()
            .any(|v| matches!(v, Violation::PlanConflict { .. })),
        "{found:?}"
    );
}

#[test]
fn a_length_off_by_any_amount_fails_the_run() {
    let mut s = scenario("room-2ft-longer");
    let mut run = clean("room-2ft-longer");
    s.expect.walls = vec![[0, 16 * FT], [0, 16 * FT], [12 * FT, 0], [12 * FT, 0]];
    let found = check_lengths(&s, &run);
    assert_eq!(found.len(), 1, "{found:?}");
    // Off by one sixteenth of an inch.
    s.expect.walls = vec![
        [0, 14 * FT + 1_587_500],
        [0, 14 * FT],
        [12 * FT, 0],
        [12 * FT, 0],
    ];
    assert_eq!(check_lengths(&s, &run).len(), 1);
    // Right.
    s.expect.walls = vec![[0, 14 * FT], [0, 14 * FT], [12 * FT, 0], [12 * FT, 0]];
    assert_eq!(check_lengths(&s, &run), Vec::new());
    run.final_document = history("blank").document().clone();
    assert_eq!(check_lengths(&s, &run).len(), 1);
}

#[test]
fn the_counts_read_user_actions_from_the_turns() {
    let mut run = clean("room-2ft-longer");
    run.turns = vec![
        TurnRecord::User("make the room 2 feet longer".to_string()),
        TurnRecord::Agent("Which way should it grow?".to_string()),
        TurnRecord::User("north".to_string()),
        TurnRecord::Agent("Please confirm.".to_string()),
        TurnRecord::Confirm,
        TurnRecord::Agent("Done.".to_string()),
    ];
    run.commits = vec![CommitRecord {
        sequence: 1,
        unresolved: Vec::new(),
        held_questions: 0,
    }];
    let c = counts(&run);
    assert_eq!(c.user_turns, 2);
    assert_eq!(c.questions, 1);
    assert_eq!(c.confirms, 1);
    assert_eq!(c.commits, 1);
    assert_eq!(c.user_actions(), 3);
}

#[test]
fn each_scenario_counts_its_manual_cost_in_commands_and_clicks() {
    for s in scenarios().unwrap_or_else(|e| panic!("{e:?}")).scenarios {
        let (commands, clicks) = s.manual_cost();
        assert!(commands + clicks >= 3, "{}: {commands} + {clicks}", s.id);
    }
}

#[test]
fn a_length_the_user_typed_during_the_run_counts_as_stated() {
    let mut s = scenario("room-2ft-longer");
    s.persona.stated_nm = vec![2 * FT];
    let mut run = clean("room-2ft-longer");
    run.turns = vec![TurnRecord::User(
        "Set the second one 4 ft 6 in from the face and the third 8 ft; 1/2 in is fine too"
            .to_string(),
    )];
    let call = |y: &str| AgentCall {
        name: "propose_edit".to_string(),
        arguments: json!({"commands": [{"args": {"y": y}}]}),
    };
    for typed in ["4 ft 6 in", "8 ft", "6 in", "4 ft"] {
        run.calls = vec![call(typed)];
        assert_eq!(check_computed(&s, &run), Vec::new(), "{typed}");
    }
    // Not typed by the user, so computed by the agent.
    for computed in ["5 ft", "9 ft", "4 ft 7 in"] {
        run.calls = vec![call(computed)];
        assert_eq!(check_computed(&s, &run).len(), 1, "{computed}");
    }
    // The agent's own words are not the user's.
    run.turns = vec![TurnRecord::Agent("I will use 5 ft".to_string())];
    run.calls = vec![call("5 ft")];
    assert_eq!(check_computed(&s, &run).len(), 1);
}

// ----- The skilled-user set (T-332b) ---------------------------------------

fn skilled(id: &str) -> archviz_eval::usability::Scenario {
    skilled_scenarios()
        .unwrap_or_else(|e| panic!("{e:?}"))
        .scenarios
        .into_iter()
        .find(|s| s.id == id)
        .unwrap_or_else(|| panic!("no scenario {id}"))
}

#[test]
fn the_skilled_set_is_versioned_and_each_scenario_has_a_scene_and_a_manual_cost() {
    let set = skilled_scenarios().unwrap_or_else(|e| panic!("{e:?}"));
    assert_eq!(set.version, 1);
    let ids: Vec<&str> = set.scenarios.iter().map(|s| s.id.as_str()).collect();
    assert_eq!(
        ids,
        [
            "skilled-shop-10x12",
            "skilled-workbench",
            "skilled-room-longer",
            "skilled-bench-row"
        ]
    );
    for s in &set.scenarios {
        assert_eq!(s.style, PersonaKind::Skilled, "{}", s.id);
        assert!(Scene::named(&s.scene).is_ok(), "{}", s.id);
        let (commands, clicks) = s.manual_cost();
        assert!(commands + clicks >= 3, "{}", s.id);
    }
    for s in &scenarios().unwrap_or_else(|e| panic!("{e:?}")).scenarios {
        assert_eq!(s.style, PersonaKind::Everyday, "{}", s.id);
    }
}

#[test]
fn the_skilled_prompt_knows_cad_and_labels_but_not_data_structures() {
    let s = skilled("skilled-room-longer");
    let prompt = persona_prompt(&s);
    for rule in [
        "CAD",
        "dimensioning",
        "labels such as W-003",
        "exact lengths",
        "do not know ids or data structures",
        "I confirmed",
        "only when the panel asks",
        &s.goal,
    ] {
        assert!(prompt.contains(rule), "the persona lacks {rule:?}");
    }
    // It is not the everyday persona.
    assert!(!prompt.contains("everyday words"));
    assert!(!prompt.contains("no coordinates"));
}

#[test]
fn the_skilled_user_gives_exact_answers_and_knows_dimensions_but_not_ids() {
    let s = skilled("skilled-room-longer");
    let mut user = ScriptedUser::new(&s);
    assert!(user.open().contains("W-003"));
    let quiet = Panel::default();
    // Dimension and anchor are its words.
    let UserAct::Say(a) = user.answer(
        "Which dimension should change: the W-001 to W-003 distance, or the anchor?",
        &quiet,
    ) else {
        panic!("it should answer");
    };
    assert!(a.contains("W-003") && a.contains("2 ft"), "{a}");
    // Data structures are not.
    let UserAct::Say(a) = user.answer("What is the uuid of the node?", &quiet) else {
        panic!("it should answer");
    };
    assert!(a.contains("don't know"), "{a}");
}

#[test]
fn the_skilled_user_confirms_only_when_the_panel_asks() {
    let s = skilled("skilled-shop-10x12");
    let mut user = ScriptedUser::new(&s);
    match user.answer("Shall I go ahead and draw it?", &Panel::default()) {
        UserAct::Say(said) => assert!(!said.contains("I confirmed"), "{said}"),
        UserAct::Done => {}
    }
    let asked = Panel {
        confirm_asked: true,
        echo: vec!["Create 4 walls".to_string()],
    };
    assert_eq!(
        user.answer("Please confirm.", &asked),
        UserAct::Say("I confirmed".to_string())
    );
    assert_eq!(user.answer("Drawn.", &Panel::default()), UserAct::Done);
}

#[test]
fn the_skilled_user_answers_a_yes_or_no_question_with_yes_or_no_and_one_clause() {
    // T-336 (G-5): not its goal again.
    let set = skilled_scenarios().unwrap_or_else(|e| panic!("{e:?}"));
    let s = &set.scenarios[0];
    let prompt = persona_prompt(s);
    assert!(
        prompt.contains("yes or no question, answer yes or no and one clause"),
        "{prompt}"
    );
    assert!(prompt.contains("never repeat your goal"), "{prompt}");
}
