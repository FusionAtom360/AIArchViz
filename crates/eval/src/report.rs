//! The report 9.7 asks for.

use serde::Serialize;

use crate::Split;

/// The v1 acceptance thresholds of 9.7, in permille.
pub(crate) const MAJORITY_MIN_PERMILLE: u32 = 950;
pub(crate) const EVERY_RUN_MIN_PERMILLE: u32 = 850;
/// 9.7: at least 100 requests.
pub(crate) const MIN_CASES: u32 = 100;

/// One half of the set.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SplitReport {
    pub split: Split,
    pub cases: u32,
    /// Cases correct in more than half of their runs.
    pub majority_correct_permille: u32,
    /// For each run index, the cases correct in that run.
    pub per_run_correct_permille: Vec<u32>,
    /// The lowest of `per_run_correct_permille`.
    pub worst_run_correct_permille: u32,
    /// Cases correct in every one of their runs: 9.7's "correct in every
    /// run". At most the worst run, since different runs can fail different
    /// cases.
    pub every_run_correct_permille: u32,
    /// Cases whose runs all produced the same resolved commands (or the same
    /// clarification, or all failed alike).
    pub identical_runs_permille: u32,
    /// Replies that asked to commit a request that needed a Referent,
    /// Direction or ReferenceSemantics answer first, over every run.
    pub unresolved_commits: u32,
}

/// 9.7's v1 acceptance, read on the held-out half only.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Acceptance {
    /// At least 95% of cases correct in a majority of runs.
    pub majority_ok: bool,
    /// At least 85% correct in every run.
    pub every_run_ok: bool,
    /// Zero unresolved commits in any run.
    pub no_unresolved_commits: bool,
    /// The whole set has at least 100 cases.
    pub set_size_ok: bool,
    pub accepted: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Report {
    pub set_version: u32,
    /// Results are recorded per provider and per pinned model (9.7).
    pub provider: String,
    pub model: String,
    pub runs: u32,
    pub splits: Vec<SplitReport>,
    pub acceptance: Acceptance,
}

pub(crate) fn permille(part: u32, whole: u32) -> u32 {
    if whole == 0 {
        0
    } else {
        // part <= whole <= u32::MAX / 1000 in any realistic set; widen anyway.
        u32::try_from(u64::from(part) * 1000 / u64::from(whole)).unwrap_or(1000)
    }
}
