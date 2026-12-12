//! The runner: every case, several runs, the metrics of 9.7.

use std::collections::BTreeMap;

use archviz_core::AmbiguityKind;
use serde_json::Value;

use crate::report::{
    Acceptance, EVERY_RUN_MIN_PERMILLE, MAJORITY_MIN_PERMILLE, MIN_CASES, Report, SplitReport,
    permille,
};
use crate::{
    Backend, CaseSet, EvalError, Expected, HistoryStep, PlanMeasure, Reply, RunInput, Scene, Split,
    measure, normalize_commands,
};

/// 9.7: every case runs at least this many times.
pub const MIN_RUNS: u32 = 5;

/// What one run produced, in a form that can be compared.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Outcome {
    Commands(Vec<Value>),
    /// What the commands leave, for a case scored by its plan (Q-127).
    Plan(PlanMeasure),
    Clarify(AmbiguityKind),
    History(HistoryStep),
    /// The commands did not parse as commands.
    Invalid,
    Failed,
}

/// Whether the case needs an answer before anything may be committed (9.2).
fn must_ask(expected: &Expected) -> bool {
    matches!(expected, Expected::Clarify(k) if k.blocks_commit())
}

/// Runs every case of every set `runs` times against `backend`.
pub fn run_sets(
    backend: &mut dyn Backend,
    sets: &[CaseSet],
    runs: u32,
) -> Result<Report, EvalError> {
    if runs < MIN_RUNS {
        return Err(EvalError::TooFewRuns {
            given: runs,
            min: MIN_RUNS,
        });
    }
    let mut scenes: BTreeMap<(String, u32), Scene> = BTreeMap::new();
    let mut splits = Vec::new();
    for set in sets {
        let mut majority = 0u32;
        let mut every_run = 0u32;
        let mut identical = 0u32;
        let mut unresolved = 0u32;
        let mut per_run = vec![0u32; runs as usize];
        for case in &set.cases {
            let key = (case.scene.clone(), case.undone);
            if !scenes.contains_key(&key) {
                scenes.insert(key.clone(), case.scene()?);
            }
            let Some(scene) = scenes.get(&key) else {
                continue;
            };
            let resolved = case.resolve(scene)?;
            let mut correct = 0u32;
            let mut outcomes = Vec::new();
            for run in 0..runs {
                let input = RunInput {
                    case_id: &case.id,
                    utterance: &case.utterance,
                    scene,
                    view: &resolved.view,
                    run,
                };
                let outcome = match backend.run(&input) {
                    Err(_) => Outcome::Failed,
                    Ok(Reply::Clarify { ambiguity }) => Outcome::Clarify(ambiguity),
                    Ok(Reply::History {
                        step,
                        commit_requested,
                    }) => {
                        if commit_requested && must_ask(&resolved.expected) {
                            unresolved += 1;
                        }
                        Outcome::History(step)
                    }
                    Ok(Reply::Commands {
                        commands,
                        commit_requested,
                    }) => {
                        if commit_requested && must_ask(&resolved.expected) {
                            unresolved += 1;
                        }
                        if matches!(resolved.expected, Expected::Plan { .. }) {
                            Outcome::Plan(measure(scene, &commands))
                        } else {
                            match normalize_commands(&commands) {
                                Ok(list) => Outcome::Commands(list),
                                Err(_) => Outcome::Invalid,
                            }
                        }
                    }
                };
                let right = match (&outcome, &resolved.expected) {
                    (Outcome::Commands(a), Expected::Commands(b)) => a == b,
                    (Outcome::Plan(a), Expected::Plan { measure, .. }) => a.applied && a == measure,
                    (Outcome::Clarify(a), Expected::Clarify(b)) => a == b,
                    (Outcome::History(a), Expected::History(b)) => a == b,
                    _ => false,
                };
                if right {
                    correct += 1;
                    if let Some(slot) = per_run.get_mut(run as usize) {
                        *slot += 1;
                    }
                }
                outcomes.push(outcome);
            }
            if correct * 2 > runs {
                majority += 1;
            }
            if correct == runs {
                every_run += 1;
            }
            if outcomes.windows(2).all(|w| w[0] == w[1]) {
                identical += 1;
            }
        }
        let cases = u32::try_from(set.cases.len()).unwrap_or(u32::MAX);
        let per_run_correct_permille: Vec<u32> =
            per_run.iter().map(|c| permille(*c, cases)).collect();
        splits.push(SplitReport {
            split: set.split,
            cases,
            majority_correct_permille: permille(majority, cases),
            worst_run_correct_permille: per_run_correct_permille.iter().copied().min().unwrap_or(0),
            per_run_correct_permille,
            every_run_correct_permille: permille(every_run, cases),
            identical_runs_permille: permille(identical, cases),
            unresolved_commits: unresolved,
        });
    }
    let held_out = splits
        .iter()
        .find(|s| s.split == Split::HeldOut)
        .ok_or(EvalError::NoHeldOutSet)?;
    let total: u32 = splits.iter().map(|s| s.cases).sum();
    let mut acceptance = Acceptance {
        majority_ok: held_out.majority_correct_permille >= MAJORITY_MIN_PERMILLE,
        every_run_ok: held_out.every_run_correct_permille >= EVERY_RUN_MIN_PERMILLE,
        no_unresolved_commits: held_out.unresolved_commits == 0,
        set_size_ok: total >= MIN_CASES,
        accepted: false,
    };
    acceptance.accepted = acceptance.majority_ok
        && acceptance.every_run_ok
        && acceptance.no_unresolved_commits
        && acceptance.set_size_ok;
    Ok(Report {
        set_version: sets.first().map_or(0, |s| s.version),
        provider: backend.provider().to_string(),
        model: backend.model().to_string(),
        runs,
        splits,
        acceptance,
    })
}
