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

mod plan;
mod shipped;
use shipped::shipped;
