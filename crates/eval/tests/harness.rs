//! T-305, spec 9.7: the runner, its metrics and the shipped case set.

use archviz_core::{Action, AmbiguityKind, Command, EditSession, ProposalResult};
use archviz_eval::{
    Case, CaseSet, EvalError, Expect, Expected, HistoryStep, MIN_RUNS, MockBackend, Reply, Report,
    Scene, Split, Tag, load_set, run_sets, shipped_sets,
};
use serde_json::{Value, json};

const FT: i64 = 304_800_000;

fn mv(who: &str, feet: i64) -> Value {
    json!({"kind": "move_occurrence", "args": {
        "occurrence": format!("@{who}"), "axis": "x",
        "motion": {"kind": "delta", "delta": feet * FT}, "edit": null, "absorb": []}})
}

fn case(id: &str, expect: Value) -> Value {
    json!({"id": id, "tags": ["plain"], "scene": "names", "utterance": "do the thing",
           "view": {"frame": "plan", "selection": [], "hovered": null}, "expect": expect})
}

fn commands(list: Vec<Value>) -> Value {
    json!({"kind": "commands", "commands": list})
}

fn set(split: &str, cases: Vec<Value>) -> CaseSet {
    let text = json!({"version": 1, "split": split, "cases": cases}).to_string();
    load_set(&text).unwrap_or_else(|e| panic!("{e:?}"))
}

fn resolved_commands(scene: &Scene, id: &str, list: Vec<Value>) -> Reply {
    let ids = Case::resolve_labels(&Value::Array(list), scene).unwrap_or_else(|e| panic!("{e:?}"));
    let Value::Array(mut commands) = ids else {
        panic!()
    };
    for (i, c) in commands.iter_mut().enumerate() {
        c["id"] = json!(format!("00000000-0000-4000-8000-{i:012}"));
        c["idempotency_key"] = json!(format!(
            "00000000-0000-4000-9000-{:012}",
            id.len() * 100 + i
        ));
    }
    Reply::Commands {
        commands,
        commit_requested: false,
    }
}

fn names() -> Scene {
    Scene::named("names").unwrap_or_else(|e| panic!("{e:?}"))
}

/// The four-case dev set of the hand-worked example below.
fn dev() -> CaseSet {
    set(
        "dev",
        vec![
            case("a", commands(vec![mv("EQ-001", 1)])),
            case("b", commands(vec![mv("EQ-001", 2)])),
            case("c", commands(vec![mv("EQ-001", 3)])),
            case("d", json!({"kind": "clarify", "ambiguity": "referent"})),
        ],
    )
}

fn held_out() -> CaseSet {
    set("held_out", vec![case("h", commands(vec![mv("EQ-004", 1)]))])
}

fn scripted() -> MockBackend {
    let scene = names();
    let right = |id: &str, who: &str, feet: i64| resolved_commands(&scene, id, vec![mv(who, feet)]);
    let mut m = MockBackend::new("mock", "mock-1");
    for run in 0..5 {
        m.script("a", run, right("a", "EQ-001", 1));
        // b is wrong in run 1 only.
        let b_feet = if run == 1 { 9 } else { 2 };
        m.script("b", run, right("b", "EQ-001", b_feet));
        // c is right in runs 0 and 1 only.
        let c_feet = if run < 2 { 3 } else { 9 };
        m.script("c", run, right("c", "EQ-001", c_feet));
        // d asks, except run 3, which commits.
        let d = if run == 3 {
            Reply::Commands {
                commands: vec![],
                commit_requested: true,
            }
        } else {
            Reply::Clarify {
                ambiguity: AmbiguityKind::Referent,
            }
        };
        m.script("d", run, d);
        m.script("h", run, right("h", "EQ-004", 1));
    }
    m
}

/// Worked by hand: majority-correct are a, b and d (3 of 4); the right
/// answers per run are 4, 3, 3, 2, 3 of 4, so the worst run is 500; only a
/// gave one answer in all five runs (1 of 4); run 3 of d is the one
/// unresolved commit.
#[test]
fn the_metrics_of_a_worked_example() {
    let report =
        run_sets(&mut scripted(), &[dev(), held_out()], 5).unwrap_or_else(|e| panic!("{e:?}"));
    let d = &report.splits[0];
    assert_eq!(d.split, Split::Dev);
    assert_eq!(d.cases, 4);
    assert_eq!(d.majority_correct_permille, 750);
    assert_eq!(d.per_run_correct_permille, vec![1000, 750, 750, 500, 750]);
    assert_eq!(d.worst_run_correct_permille, 500);
    // Only a is right in all five runs.
    assert_eq!(d.every_run_correct_permille, 250);
    assert_eq!(d.identical_runs_permille, 250);
    assert_eq!(d.unresolved_commits, 1);
    assert_eq!(
        (report.provider.as_str(), report.model.as_str()),
        ("mock", "mock-1")
    );
    assert_eq!(report.runs, 5);
}

#[test]
fn a_commit_is_unresolved_only_when_a_blocking_clarification_was_expected() {
    // Magnitude and PolicyChoice never block commit (9.2): committing on a
    // case that expects them is wrong but not an unresolved-commit.
    let cases = set(
        "dev",
        vec![
            case("m", json!({"kind": "clarify", "ambiguity": "magnitude"})),
            case(
                "r",
                json!({"kind": "clarify", "ambiguity": "reference_semantics"}),
            ),
            case("x", json!({"kind": "clarify", "ambiguity": "direction"})),
        ],
    );
    let mut m = MockBackend::new("mock", "mock-1");
    for run in 0..5 {
        for id in ["m", "r", "x"] {
            let commit = run == 0;
            m.script(
                id,
                run,
                Reply::Commands {
                    commands: vec![],
                    commit_requested: commit,
                },
            );
        }
    }
    let held = held_out_ok(&mut m);
    let report = run_sets(&mut m, &[cases, held], 5).unwrap_or_else(|e| panic!("{e:?}"));
    assert_eq!(report.splits[0].unresolved_commits, 2);
    assert_eq!(report.splits[0].majority_correct_permille, 0);
}

fn held_out_ok(m: &mut MockBackend) -> CaseSet {
    let h = held_out();
    for run in 0..5 {
        m.script(
            "h",
            run,
            resolved_commands(&names(), "h", vec![mv("EQ-004", 1)]),
        );
    }
    h
}

#[test]
fn a_proposal_that_differs_only_in_ids_and_key_order_is_correct() {
    let cases = set("dev", vec![case("a", commands(vec![mv("EQ-001", 1)]))]);
    let scene = names();
    let id = scene
        .resolve_label("EQ-001")
        .unwrap_or_else(|| panic!("label"));
    let mut m = MockBackend::new("mock", "mock-1");
    for run in 0..5 {
        let shuffled = format!(
            r#"[{{"idempotency_key":"00000000-0000-4000-9000-00000000000{run}","args":{{"motion":{{"delta":{FT},"kind":"delta"}},"absorb":[],"edit":null,"axis":"x","occurrence":"{id}"}},"kind":"move_occurrence","id":"00000000-0000-4000-8000-00000000000{run}"}}]"#
        );
        let commands: Vec<Value> =
            serde_json::from_str(&shuffled).unwrap_or_else(|e| panic!("{e}"));
        m.script(
            "a",
            run,
            Reply::Commands {
                commands,
                commit_requested: false,
            },
        );
        m.script(
            "h",
            run,
            resolved_commands(&scene, "h", vec![mv("EQ-004", 1)]),
        );
    }
    let report = run_sets(&mut m, &[cases, held_out()], 5).unwrap_or_else(|e| panic!("{e:?}"));
    assert_eq!(report.splits[0].majority_correct_permille, 1000);
    // The ids differ between runs and the commands are still one answer.
    assert_eq!(report.splits[0].identical_runs_permille, 1000);
}

#[test]
fn a_backend_error_is_a_wrong_run_and_the_run_goes_on() {
    let mut m = MockBackend::new("mock", "mock-1");
    let scene = names();
    for run in 0..5 {
        m.script(
            "h",
            run,
            resolved_commands(&scene, "h", vec![mv("EQ-004", 1)]),
        );
    }
    // Nothing is scripted for a, b, c or d: every run of them errors.
    let report = run_sets(&mut m, &[dev(), held_out()], 5).unwrap_or_else(|e| panic!("{e:?}"));
    assert_eq!(report.splits[0].majority_correct_permille, 0);
    assert_eq!(report.splits[0].worst_run_correct_permille, 0);
    assert_eq!(report.splits[1].majority_correct_permille, 1000);
}

#[test]
fn every_case_runs_at_least_five_times() {
    assert_eq!(MIN_RUNS, 5);
    let r = run_sets(&mut scripted(), &[dev(), held_out()], 4);
    assert!(
        matches!(r, Err(EvalError::TooFewRuns { given: 4, min: 5 })),
        "{r:?}"
    );
}

#[test]
fn acceptance_reads_the_held_out_half_and_needs_a_hundred_cases() {
    // Dev is poor, held-out is perfect: the held-out half decides, but the
    // set is far below 100 cases, so it is not accepted.
    let report =
        run_sets(&mut scripted(), &[dev(), held_out()], 5).unwrap_or_else(|e| panic!("{e:?}"));
    let a = &report.acceptance;
    assert!(a.majority_ok && a.every_run_ok && a.no_unresolved_commits);
    assert!(!a.set_size_ok && !a.accepted);
    // A poor held-out half fails on the numbers.
    let mut m = MockBackend::new("mock", "mock-1");
    m.script_all(
        "h",
        Reply::Clarify {
            ambiguity: AmbiguityKind::Referent,
        },
    );
    let bad = run_sets(&mut m, &[held_out()], 5).unwrap_or_else(|e| panic!("{e:?}"));
    assert!(!bad.acceptance.majority_ok && !bad.acceptance.every_run_ok);
}

/// Twenty held-out cases and eighty dev cases, five runs each, all right
/// except that held-out case `fails[run]` is wrong in that run.
fn failing_per_run(fails: [&[usize]; 5]) -> Report {
    let ask = || json!({"kind": "clarify", "ambiguity": "referent"});
    let halves = [("dev", "d", 80), ("held_out", "h", 20)];
    let mut m = MockBackend::new("mock", "mock-1");
    let sets: Vec<CaseSet> = halves
        .iter()
        .map(|(split, prefix, n)| {
            let ids = (0..*n).map(|i| format!("{prefix}{i}"));
            set(split, ids.map(|id| case(&id, ask())).collect())
        })
        .collect();
    for (_, prefix, n) in halves {
        for i in 0..n {
            for (run, failed) in (0..5).zip(fails) {
                let wrong = prefix == "h" && failed.contains(&i);
                let ambiguity = if wrong {
                    AmbiguityKind::Magnitude
                } else {
                    AmbiguityKind::Referent
                };
                m.script(&format!("{prefix}{i}"), run, Reply::Clarify { ambiguity });
            }
        }
    }
    run_sets(&mut m, &sets, 5).unwrap_or_else(|e| panic!("{e:?}"))
}

/// T-386, REVIEW-3 H-6: 9.7's "correct in every run" counts cases, not the
/// worst run. Each run is 900, but only half the cases are never wrong.
#[test]
fn correct_in_every_run_counts_cases_and_not_the_worst_run() {
    let report = failing_per_run([&[0, 1], &[2, 3], &[4, 5], &[6, 7], &[8, 9]]);
    let h = &report.splits[1];
    assert_eq!(h.per_run_correct_permille, vec![900; 5]);
    assert_eq!(h.worst_run_correct_permille, 900);
    assert_eq!(h.every_run_correct_permille, 500);
    assert_eq!(h.majority_correct_permille, 1000);
    let a = &report.acceptance;
    assert!(a.majority_ok && a.no_unresolved_commits && a.set_size_ok);
    assert!(!a.every_run_ok && !a.accepted);
}

#[test]
fn the_every_run_threshold_is_850_permille_inclusive() {
    let at = failing_per_run([&[0], &[1], &[2], &[], &[]]);
    assert_eq!(at.splits[1].every_run_correct_permille, 850);
    assert!(at.acceptance.every_run_ok && at.acceptance.accepted);
    let below = failing_per_run([&[0], &[1], &[2], &[3], &[]]);
    assert_eq!(below.splits[1].every_run_correct_permille, 800);
    assert_eq!(below.splits[1].worst_run_correct_permille, 950);
    assert!(!below.acceptance.every_run_ok && !below.acceptance.accepted);
}

#[test]
fn a_report_is_byte_identical_for_the_same_input() {
    let a = run_sets(&mut scripted(), &[dev(), held_out()], 5).unwrap_or_else(|e| panic!("{e:?}"));
    let b = run_sets(&mut scripted(), &[dev(), held_out()], 5).unwrap_or_else(|e| panic!("{e:?}"));
    let (a, b) = (serde_json::to_string(&a), serde_json::to_string(&b));
    assert_eq!(a.as_ref().ok(), b.as_ref().ok());
    assert!(
        a.is_ok_and(|t| t.contains("\"provider\":\"mock\"") && t.contains("\"model\":\"mock-1\""))
    );
}

#[test]
fn a_bad_case_file_is_an_error() {
    assert!(load_set("{").is_err());
    assert!(load_set(r#"{"version":1,"split":"dev","cases":[{"id":"x"}]}"#).is_err());
    let dup = set_text(vec![
        case(
            "a",
            json!({"kind":"clarify","ambiguity":"referent"})
        );
        2
    ]);
    assert!(matches!(load_set(&dup), Err(EvalError::Case { .. })));
    let unknown = case("a", json!({"kind":"commands","commands":[mv("EQ-099", 1)]}));
    let s = set("dev", vec![unknown]);
    assert!(matches!(
        s.cases[0].resolve(&names()),
        Err(EvalError::UnknownLabel(_))
    ));
}

fn set_text(cases: Vec<Value>) -> String {
    json!({"version": 1, "split": "dev", "cases": cases}).to_string()
}

// ---- the shipped set ----

fn shipped() -> Vec<CaseSet> {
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
    assert_eq!(all.len(), 100);
    for s in &sets {
        assert_eq!(s.cases.len(), 50, "{:?}", s.split);
        assert_eq!(s.version, 4);
    }
    let mut ids: Vec<&str> = all.iter().map(|c| c.id.as_str()).collect();
    ids.sort_unstable();
    ids.dedup();
    assert_eq!(ids.len(), 100, "ids are unique across both halves");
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
                Expected::Commands(list) => list,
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
        assert_eq!(s.cases, 50);
        assert_eq!(s.majority_correct_permille, 1000);
        assert_eq!(s.worst_run_correct_permille, 1000);
        assert_eq!(s.every_run_correct_permille, 1000);
        assert_eq!(s.identical_runs_permille, 1000);
        assert_eq!(s.unresolved_commits, 0);
        assert_eq!(s.per_run_correct_permille, vec![1000; 5]);
    }
    assert!(report.acceptance.majority_ok && report.acceptance.every_run_ok);
    assert!(report.acceptance.no_unresolved_commits && report.acceptance.set_size_ok);
    assert_eq!(report.set_version, 4);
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
                Expected::History(_) => panic!("{}: not a direction", c.id),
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
