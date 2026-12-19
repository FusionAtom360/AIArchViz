use super::*;

const W: i64 = 3_657_600_000;
const D: i64 = 4_267_200_000;

fn dim(a: &str, b: &str, axis: &str, value: i64) -> Value {
    json!({"kind": "add_constraint", "args": {"source": "user_stated", "kind": {
        "kind": "distance", "a": {"kind": "node", "node": a}, "b": {"kind": "node", "node": b},
        "axis": axis, "value": value, "tolerance": null}}})
}

fn anchor(node: &str, axis: &str, value: i64) -> Value {
    json!({"kind": "add_constraint", "args": {"source": "user_stated", "kind": {
        "kind": "fixed", "reference": {"kind": "node", "node": node},
        "axis": axis, "value": value}}})
}

/// The four corners and four walls of a room `w` by `d`, then `rest`, as
/// expected commands: `#0` to `#3` are the corners.
fn room_commands(w: i64, d: i64, rest: Vec<Value>) -> Vec<Value> {
    let mut list: Vec<Value> = [(0, 0), (w, 0), (w, d), (0, d)]
        .iter()
        .map(|(x, y)| json!({"kind": "create_node", "args": {"x": x, "y": y}}))
        .collect();
    for (i, direction) in ["pos_x", "pos_y", "neg_x", "neg_y"].iter().enumerate() {
        list.push(
            json!({"kind": "create_wall", "args": {"storey": "@storey:Ground",
            "node_a": format!("#{i}"), "node_b": format!("#{}", (i + 1) % 4),
            "direction": direction, "function": "new"}}),
        );
    }
    list.extend(rest);
    list
}

/// What a run sent: the commands with the ids and keys it chose, `base`
/// first, and the entities its commands make named by those keys.
fn sent(scene: &Scene, base: u32, list: Vec<Value>) -> Reply {
    let ids = Case::resolve_labels(&Value::Array(list), scene).unwrap_or_else(|e| panic!("{e:?}"));
    let Value::Array(mut commands) = ids else {
        panic!()
    };
    let key = |n: usize| format!("00000000-0000-4000-9000-{:012}", base as usize + n);
    // `#i` resolved to a placeholder; the run names it by what its key makes.
    let named: std::collections::BTreeMap<String, String> = (0..commands.len())
        .map(|i| {
            let k: archviz_core::Uuid =
                serde_json::from_value(json!(key(i))).unwrap_or_else(|e| panic!("{e}"));
            (
                format!("00000000-0000-4000-a000-{i:012}"),
                archviz_core::Uuid::derive(k, "command", "0").to_string(),
            )
        })
        .collect();
    fn rename(v: &mut Value, names: &std::collections::BTreeMap<String, String>) {
        match v {
            Value::String(s) => {
                if let Some(to) = names.get(s.as_str()) {
                    s.clone_from(to);
                }
            }
            Value::Array(a) => a.iter_mut().for_each(|x| rename(x, names)),
            Value::Object(o) => o.values_mut().for_each(|x| rename(x, names)),
            _ => {}
        }
    }
    for c in &mut commands {
        rename(c, &named);
    }
    for (i, c) in commands.iter_mut().enumerate() {
        c["id"] = json!(format!("00000000-0000-4000-8000-{:012}", base as usize + i));
        c["idempotency_key"] = json!(key(i));
    }
    Reply::Commands {
        commands,
        commit_requested: false,
    }
}

#[test]
fn a_plan_case_is_scored_by_the_plan_the_run_leaves_and_not_by_its_ids() {
    let scene = Scene::named("blank").unwrap_or_else(|e| panic!("{e:?}"));
    // Two dimensions and an anchor: the shortest, as T-325 chooses.
    let minimal = vec![
        dim("#0", "#1", "x", W),
        dim("#0", "#3", "y", D),
        anchor("#0", "x", 0),
        anchor("#0", "y", 0),
    ];
    let mut c = case(
        "room",
        json!({"kind": "plan", "commands": room_commands(W, D, minimal)}),
    );
    c["scene"] = json!("blank");
    let dev = set("dev", vec![c]);
    let mut backend = MockBackend::new("mock", "plans");
    // Runs 0 and 1 are right, though they chose other keys, other corners to
    // dimension from and another corner to anchor.
    backend.script(
        "room",
        0,
        sent(
            &scene,
            1000,
            room_commands(
                W,
                D,
                vec![
                    dim("#0", "#1", "x", W),
                    dim("#0", "#3", "y", D),
                    anchor("#0", "x", 0),
                    anchor("#0", "y", 0),
                ],
            ),
        ),
    );
    backend.script(
        "room",
        1,
        sent(
            &scene,
            5000,
            room_commands(
                W,
                D,
                vec![
                    dim("#3", "#2", "x", W),
                    dim("#1", "#2", "y", D),
                    anchor("#2", "x", W),
                    anchor("#2", "y", D),
                ],
            ),
        ),
    );
    // Run 2 dimensions all four walls, run 3 none, run 4 draws 12 by 13 ft.
    backend.script(
        "room",
        2,
        sent(
            &scene,
            9000,
            room_commands(
                W,
                D,
                vec![
                    dim("#0", "#1", "x", W),
                    dim("#3", "#2", "x", W),
                    dim("#0", "#3", "y", D),
                    dim("#1", "#2", "y", D),
                    anchor("#0", "x", 0),
                    anchor("#0", "y", 0),
                ],
            ),
        ),
    );
    backend.script("room", 3, sent(&scene, 13000, room_commands(W, D, vec![])));
    backend.script(
        "room",
        4,
        sent(
            &scene,
            17000,
            room_commands(
                W,
                D - 304_800_000,
                vec![
                    dim("#0", "#1", "x", W),
                    dim("#0", "#3", "y", D - 304_800_000),
                    anchor("#0", "x", 0),
                    anchor("#0", "y", 0),
                ],
            ),
        ),
    );
    let report =
        run_sets(&mut backend, &[dev, held_out_of()], 5).unwrap_or_else(|e| panic!("{e:?}"));
    let d = &report.splits[0];
    assert_eq!(d.per_run_correct_permille, vec![1000, 1000, 0, 0, 0]);
    assert_eq!(d.majority_correct_permille, 0);
    assert_eq!(d.every_run_correct_permille, 0);
    // The two right runs left the same plan, so they count as identical to
    // each other, not to the others.
    assert_eq!(d.identical_runs_permille, 0);
}

#[test]
fn right_plans_that_differ_only_in_the_keys_are_identical_runs() {
    let scene = Scene::named("blank").unwrap_or_else(|e| panic!("{e:?}"));
    let minimal = || {
        vec![
            dim("#0", "#1", "x", W),
            dim("#0", "#3", "y", D),
            anchor("#0", "x", 0),
            anchor("#0", "y", 0),
        ]
    };
    let mut c = case(
        "room",
        json!({"kind": "plan", "commands": room_commands(W, D, minimal())}),
    );
    c["scene"] = json!("blank");
    let mut backend = MockBackend::new("mock", "plans");
    for run in 0..5u32 {
        backend.script(
            "room",
            run,
            sent(&scene, 1000 * (run + 1), room_commands(W, D, minimal())),
        );
    }
    let report = run_sets(&mut backend, &[set("dev", vec![c]), held_out_of()], 5)
        .unwrap_or_else(|e| panic!("{e:?}"));
    assert_eq!(report.splits[0].every_run_correct_permille, 1000);
    assert_eq!(report.splits[0].identical_runs_permille, 1000);
}

/// A held-out half the backend does not answer: its runs fail, and the
/// plan cases are read from the development half.
fn held_out_of() -> CaseSet {
    set("held_out", vec![case("h", commands(vec![mv("EQ-001", 1)]))])
}

fn proposed(c: &Case, commands: Vec<Command>) -> ProposalResult {
    let scene = c.scene().unwrap_or_else(|e| panic!("{}: {e:?}", c.id));
    EditSession::new()
        .propose_edit(&scene.history, commands)
        .unwrap_or_else(|e| panic!("{}: {e}", c.id))
}

/// A PolicyChoice case is only that if core offers the choice, and a
/// ReferenceSemantics case only if core asks when no dimension is named.
#[test]
fn the_constraint_cases_raise_the_ambiguity_they_are_tagged_with() {
    let mut seen = 0;
    for s in shipped() {
        for c in &s.cases {
            let policy = c.tags.contains(&Tag::PolicyChoice);
            let semantics = c.tags.contains(&Tag::ReferenceSemantics);
            if !policy && !semantics {
                continue;
            }
            let scene = c.scene().unwrap_or_else(|e| panic!("{}: {e:?}", c.id));
            let r = c
                .resolve(&scene)
                .unwrap_or_else(|e| panic!("{}: {e:?}", c.id));
            let Expected::Commands(_) = &r.expected else {
                assert!(semantics, "{}: a policy choice is never asked", c.id);
                assert_eq!(
                    r.expected,
                    Expected::Clarify(AmbiguityKind::ReferenceSemantics),
                    "{}",
                    c.id
                );
                continue;
            };
            let mut commands = r
                .full_commands()
                .unwrap_or_else(|e| panic!("{}: {e:?}", c.id));
            let expected = proposed(c, commands.clone());
            let absorbs = commands
                .iter()
                .any(|c| matches!(&c.action, Action::MoveWall(m) if !m.absorb.is_empty()));
            for command in &mut commands {
                match &mut command.action {
                    Action::MoveWall(m) => {
                        assert_eq!(m.edit.is_some(), semantics, "{}", c.id);
                        m.edit = None;
                        m.absorb.clear();
                    }
                    other => panic!("{}: {other:?}", c.id),
                }
            }
            let plain = proposed(c, commands);
            // Holding a wall in place moves less than the unqualified move.
            if absorbs {
                assert!(expected.consequences < plain.consequences, "{}", c.id);
            }
            let kinds: Vec<_> = plain.ambiguities.iter().map(|a| a.kind).collect();
            let want = if semantics {
                AmbiguityKind::ReferenceSemantics
            } else {
                AmbiguityKind::PolicyChoice
            };
            assert!(kinds.contains(&want), "{}: {kinds:?}", c.id);
            seen += 1;
        }
    }
    assert!(seen >= 8, "checked {seen}");
}

/// What the walls scene asks about, for the cases that expect a question.
#[test]
fn moving_a_wall_held_from_two_sides_asks_which_dimension_changes() {
    let scene = Scene::named("dims").unwrap_or_else(|e| panic!("{e:?}"));
    for (wall, axis_delta) in [("W-004", FT), ("W-006", -FT)] {
        let list = Case::resolve_labels(
            &json!([{"kind": "move_wall", "id": "00000000-0000-4000-8000-000000000000",
                "idempotency_key": "00000000-0000-4000-9000-000000000000", "args": {
                "wall": format!("@{wall}"),
                "reference": {"kind": "wall_center", "wall": format!("@{wall}")},
                "motion": {"kind": "delta", "delta": axis_delta},
                "edit": null, "absorb": []}}]),
            &scene,
        )
        .unwrap_or_else(|e| panic!("{e:?}"));
        let commands: Vec<Command> = serde_json::from_value(list).unwrap_or_else(|e| panic!("{e}"));
        let result = EditSession::new()
            .propose_edit(&scene.history, commands)
            .unwrap_or_else(|e| panic!("{wall}: {e}"));
        assert!(result.ambiguities.iter().any(|a| a.blocks_commit), "{wall}");
    }
}
