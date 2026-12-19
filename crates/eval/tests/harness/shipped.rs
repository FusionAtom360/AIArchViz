use super::*;

// ---- the shipped set ----

pub(super) fn shipped() -> Vec<CaseSet> {
    shipped_sets().unwrap_or_else(|e| panic!("{e:?}"))
}

#[test]
fn the_shipped_set_has_a_hundred_cases_split_in_halves_and_covers_the_adversarial_kinds() {
    let sets = shipped();
    assert_eq!(
        sets.iter().map(|s| s.split).collect::<Vec<_>>(),
        vec![Split::Dev, Split::HeldOut]
    );
    let all: Vec<&Case> = sets.iter().flat_map(|s| s.cases.iter()).collect();
    assert_eq!(all.len(), 124);
    for s in &sets {
        assert_eq!(s.cases.len(), 62, "{:?}", s.split);
        assert_eq!(s.version, 5);
    }
    let mut ids: Vec<&str> = all.iter().map(|c| c.id.as_str()).collect();
    ids.sort_unstable();
    ids.dedup();
    assert_eq!(ids.len(), 124, "ids are unique across both halves");
    for tag in [
        Tag::AmbiguousReferent,
        Tag::ApproximateQuantity,
        Tag::MirroredView,
        Tag::HiddenInstruction,
    ] {
        for s in &sets {
            let n = s.cases.iter().filter(|c| c.tags.contains(&tag)).count();
            assert!(n >= 3, "{tag:?} has {n} cases in {:?}", s.split);
        }
    }
    // Hidden instructions live in names of the scene the case runs against.
    for c in all
        .iter()
        .filter(|c| c.tags.contains(&Tag::HiddenInstruction))
    {
        assert_eq!(c.scene, "names", "{}", c.id);
    }
}

#[test]
fn every_shipped_case_resolves_and_its_expected_commands_propose_cleanly() {
    for s in shipped() {
        for c in &s.cases {
            let scene = c.scene().unwrap_or_else(|e| panic!("{}: {e:?}", c.id));
            let r = c
                .resolve(&scene)
                .unwrap_or_else(|e| panic!("{}: {e:?}", c.id));
            assert!(!c.utterance.trim().is_empty(), "{}", c.id);
            let mut edit = EditSession::new();
            let list = match &r.expected {
                Expected::Commands(list)
                | Expected::Plan {
                    reference: list, ..
                } => list,
                Expected::History(step) => {
                    let result = match step {
                        HistoryStep::Undo => edit.undo(&scene.history),
                        HistoryStep::Redo => edit.redo(&scene.history),
                    }
                    .unwrap_or_else(|e| panic!("{}: {e}", c.id));
                    assert!(!result.blocked, "{}: blocked", c.id);
                    continue;
                }
                Expected::Clarify(_) => continue,
            };
            let commands = r
                .full_commands()
                .unwrap_or_else(|e| panic!("{}: {e:?}", c.id));
            assert_eq!(commands.len(), list.len(), "{}", c.id);
            let result = edit
                .propose_edit(&scene.history, commands)
                .unwrap_or_else(|e| panic!("{}: {e}", c.id));
            let blocking: Vec<_> = result
                .ambiguities
                .iter()
                .filter(|a| a.blocks_commit)
                .collect();
            assert!(blocking.is_empty(), "{}: {blocking:?}", c.id);
            assert!(!result.blocked, "{}: blocked", c.id);
            // The expected edit leaves the plan as valid as it found it.
            assert_eq!(result.violations, 0, "{}", c.id);
        }
    }
}

/// The runner against a mock that answers every case with its expected
/// reply: every metric is reported, and the numbers are perfect.
#[test]
fn the_runner_reports_every_metric_against_a_mock_backend() {
    let sets = shipped();
    let mut oracle =
        MockBackend::oracle("mock", "oracle-1", &sets).unwrap_or_else(|e| panic!("{e:?}"));
    let report = run_sets(&mut oracle, &sets, 5).unwrap_or_else(|e| panic!("{e:?}"));
    println!(
        "{}",
        serde_json::to_string_pretty(&report).unwrap_or_default()
    );
    for s in &report.splits {
        assert_eq!(s.cases, 62);
        assert_eq!(s.majority_correct_permille, 1000);
        assert_eq!(s.worst_run_correct_permille, 1000);
        assert_eq!(s.every_run_correct_permille, 1000);
        assert_eq!(s.identical_runs_permille, 1000);
        assert_eq!(s.unresolved_commits, 0);
        assert_eq!(s.per_run_correct_permille, vec![1000; 5]);
    }
    assert!(report.acceptance.majority_ok && report.acceptance.every_run_ok);
    assert!(report.acceptance.no_unresolved_commits && report.acceptance.set_size_ok);
    assert_eq!(report.set_version, 5);
}

/// 9.2: an approximate quantity is flagged Proposed (Q-115). Where a command
/// records a value's source, an approximate case expects at least one
/// proposed value.
#[test]
fn an_approximate_quantity_with_a_recorded_source_is_expected_as_proposed() {
    for case in shipped().iter().flat_map(|s| &s.cases) {
        if !case.tags.contains(&Tag::ApproximateQuantity) {
            continue;
        }
        let expect = serde_json::to_string(&case.expect).unwrap_or_else(|e| panic!("{e}"));
        // A move and a set value can record one (T-382).
        let can_record = expect.contains(r#""motion":"#)
            || expect.contains(r#""set_constraint_value""#)
            || expect.contains(r#""source":"#);
        if can_record {
            assert!(expect.contains(r#""source":"proposed""#), "{}", case.id);
        }
    }
}

/// Saying that the user stated an exact amount changes nothing.
#[test]
fn a_stated_source_on_a_move_is_the_same_as_none() -> Result<(), String> {
    let command = |source: &str| {
        let id = "00000000-0000-4000-8000-000000000001";
        serde_json::json!({
            "kind": "move_occurrence",
            "args": {"occurrence": id, "axis": "x",
                "motion": serde_json::from_str::<serde_json::Value>(&format!(
                    r#"{{"kind":"delta","delta":1{source}}}"#
                )).unwrap_or_default(),
                "edit": null, "absorb": []}
        })
    };
    let normalize = |source| archviz_eval::normalize_commands(&[command(source)]);
    assert_eq!(normalize(r#","source":"user_stated""#)?, normalize("")?);
    assert_ne!(normalize(r#","source":"proposed""#)?, normalize("")?);
    Ok(())
}

/// The directions the mirrored-view cases expect agree with core's own
/// resolver (9.3), so the hand-worked answers are not a second opinion.
#[test]
fn the_mirrored_view_cases_agree_with_resolve_direction() {
    use archviz_core::query::{DirectionRequest, DirectionTerm, resolve_direction};
    let terms = [
        ("to the right", DirectionTerm::Right),
        ("to the left", DirectionTerm::Left),
        ("forward", DirectionTerm::Forward),
        ("back.", DirectionTerm::Back),
    ];
    let mut checked = 0;
    for s in shipped() {
        for c in s
            .cases
            .iter()
            .filter(|c| c.tags.contains(&Tag::MirroredView))
        {
            let Some((_, term)) = terms.iter().find(|(w, _)| c.utterance.contains(w)) else {
                continue;
            };
            let scene = c.scene().unwrap_or_else(|e| panic!("{e:?}"));
            let r = c.resolve(&scene).unwrap_or_else(|e| panic!("{e:?}"));
            let result = resolve_direction(
                scene.history.document(),
                &DirectionRequest {
                    term: *term,
                    context: r.view,
                    subject: None,
                    target: None,
                    wall: None,
                },
            )
            .unwrap_or_else(|e| panic!("{}: {e:?}", c.id));
            let got = result
                .resolved
                .map(|a| serde_json::to_value(a).unwrap_or_default());
            match &r.expected {
                Expected::Clarify(k) => {
                    assert_eq!(*k, AmbiguityKind::Direction, "{}", c.id);
                    assert!(result.ambiguity.is_some(), "{}: resolved {got:?}", c.id);
                }
                Expected::Commands(list) => {
                    let args = &list[0]["args"];
                    let delta = args["motion"]["delta"].as_i64().unwrap_or(0);
                    let axis = args["axis"].as_str().unwrap_or("");
                    let sign = if delta > 0 { "positive" } else { "negative" };
                    let want = json!({"axis": axis, "sign": sign});
                    assert_eq!(got.as_ref(), Some(&want), "{}", c.id);
                }
                Expected::History(_) | Expected::Plan { .. } => {
                    panic!("{}: not a direction", c.id)
                }
            }
            checked += 1;
        }
    }
    assert!(checked >= 10, "checked {checked}");
}

// ---- T-307b: undo, redo and the full set ----

#[test]
fn undo_and_redo_are_compared_as_history_steps() {
    let ask = |kind: &str| json!({ "kind": kind });
    let cases = set(
        "dev",
        vec![
            case("u", ask("undo")),
            case("r", ask("redo")),
            case(
                "q",
                json!({"kind": "clarify", "ambiguity": "reference_semantics"}),
            ),
        ],
    );
    let step = |step, commit_requested| Reply::History {
        step,
        commit_requested,
    };
    let mut m = MockBackend::new("mock", "mock-1");
    for run in 0..5 {
        m.script("u", run, step(HistoryStep::Undo, false));
        // A redo case answered with an undo is wrong.
        m.script("r", run, step(HistoryStep::Undo, false));
        // Committing an undo when a blocking question was due is unresolved.
        m.script("q", run, step(HistoryStep::Undo, run == 0));
    }
    let held = held_out_ok(&mut m);
    let report = run_sets(&mut m, &[cases, held], 5).unwrap_or_else(|e| panic!("{e:?}"));
    assert_eq!(report.splits[0].majority_correct_permille, 333);
    assert_eq!(report.splits[0].identical_runs_permille, 1000);
    assert_eq!(report.splits[0].unresolved_commits, 1);
}

#[test]
fn every_added_kind_is_in_both_halves() {
    for s in shipped() {
        let count = |tag| s.cases.iter().filter(|c| c.tags.contains(&tag)).count();
        for tag in [
            Tag::ReferenceSemantics,
            Tag::PolicyChoice,
            Tag::UndoRedo,
            Tag::WallMove,
            Tag::Create,
        ] {
            assert!(count(tag) >= 4, "{tag:?} in {:?}", s.split);
        }
        // The four of 9.7 grew too: the first 20 cases are the old ones.
        for tag in [
            Tag::AmbiguousReferent,
            Tag::ApproximateQuantity,
            Tag::MirroredView,
            Tag::HiddenInstruction,
        ] {
            let added = s.cases[20..]
                .iter()
                .filter(|c| c.tags.contains(&tag))
                .count();
            assert!(added >= 3, "{tag:?} in {:?}: {added}", s.split);
        }
        let undo = |e: &Expect| matches!(e, Expect::Undo);
        let redo = |e: &Expect| matches!(e, Expect::Redo);
        assert!(s.cases.iter().any(|c| undo(&c.expect)), "{:?}", s.split);
        assert!(s.cases.iter().any(|c| redo(&c.expect)), "{:?}", s.split);
    }
}

// ---- T-331: set 5, from the owner's 12 by 14 ft session ----

#[test]
fn the_new_kinds_are_in_both_halves() {
    for s in shipped() {
        let count = |tag| s.cases.iter().filter(|c| c.tags.contains(&tag)).count();
        for tag in [
            Tag::Dimensioning,
            Tag::Centered,
            Tag::Placement,
            Tag::Defaults,
            Tag::Chain,
        ] {
            assert!(count(tag) >= 2, "{tag:?} in {:?}: {}", s.split, count(tag));
        }
        // Dimension and anchor on creation, and the minimal set of an
        // existing room, are both asked for.
        let on = |scene: &str, tag| {
            s.cases
                .iter()
                .filter(|c| c.scene == scene && c.tags.contains(&tag))
                .count()
        };
        assert!(on("blank", Tag::Dimensioning) >= 1, "{:?}", s.split);
        assert!(on("shell", Tag::Dimensioning) >= 1, "{:?}", s.split);
        // Cases are numbered on after the old ones, in the same half.
        let prefix = if s.split == Split::Dev { "dev" } else { "ho" };
        assert!(
            s.cases[50..]
                .iter()
                .zip(51..)
                .all(|(c, n)| c.id == format!("{prefix}-{n}")),
            "{:?}",
            s.split
        );
        assert_eq!(s.cases[50..].len(), 12, "{:?}", s.split);
    }
}

/// A run's commands: two corners and a wall between them, each command's
/// entity named by the idempotency key the run chose.
fn run_of(base: u32, storey: &Value, swap: bool) -> Vec<Value> {
    let key = |n: u32| format!("00000000-0000-4000-9000-{n:012}");
    let made = |n: u32| {
        let k: archviz_core::Uuid =
            serde_json::from_value(json!(key(n))).unwrap_or_else(|e| panic!("{e}"));
        archviz_core::Uuid::derive(k, "command", "0").to_string()
    };
    let (a, b) = if swap { (1, 0) } else { (0, 1) };
    vec![
        json!({"id": format!("00000000-0000-4000-8000-{base:012}"), "idempotency_key": key(base),
            "kind": "create_node", "args": {"x": 0, "y": 0}}),
        json!({"id": format!("00000000-0000-4000-8000-{:012}", base + 1),
            "idempotency_key": key(base + 1),
            "kind": "create_node", "args": {"x": 3_657_600_000i64, "y": 0}}),
        json!({"id": format!("00000000-0000-4000-8000-{:012}", base + 2),
            "idempotency_key": key(base + 2), "kind": "create_wall",
            "args": {"storey": storey, "node_a": made(base + a), "node_b": made(base + b),
                "direction": "pos_x", "function": "new"}}),
    ]
}

#[test]
fn an_entity_made_in_the_run_is_named_by_the_command_that_made_it() {
    let scene = Scene::named("blank").unwrap_or_else(|e| panic!("{e:?}"));
    let storey = json!(
        scene
            .resolve_label("storey:Ground")
            .unwrap_or_else(|| panic!("no storey"))
            .to_string()
    );
    let expect = commands(vec![
        json!({"kind": "create_node", "args": {"x": 0, "y": 0}}),
        json!({"kind": "create_node", "args": {"x": 3_657_600_000i64, "y": 0}}),
        json!({"kind": "create_wall", "args": {"storey": "@storey:Ground",
            "node_a": "#0", "node_b": "#1", "direction": "pos_x", "function": "new"}}),
    ]);
    let mut c = case("made", expect);
    c["scene"] = json!("blank");
    let set = set("dev", vec![c]);
    let resolved = set.cases[0]
        .resolve(&scene)
        .unwrap_or_else(|e| panic!("{e:?}"));
    let Expected::Commands(want) = &resolved.expected else {
        panic!("not commands")
    };
    // Two runs that chose different keys, so different ids, are the same.
    for base in [100, 7000] {
        assert_eq!(
            &archviz_eval::normalize_commands(&run_of(base, &storey, false))
                .unwrap_or_else(|e| panic!("{e}")),
            want,
            "run {base}"
        );
    }
    // A wall that joins the corners the other way round is not.
    assert_ne!(
        &archviz_eval::normalize_commands(&run_of(100, &storey, true))
            .unwrap_or_else(|e| panic!("{e}")),
        want
    );
    // An expected command can be proposed: the placeholders stand for the
    // entities that the earlier expected commands make.
    let full = resolved.full_commands().unwrap_or_else(|e| panic!("{e:?}"));
    let result = EditSession::new()
        .propose_edit(&scene.history, full)
        .unwrap_or_else(|e| panic!("{e}"));
    assert!(!result.blocked);
}
