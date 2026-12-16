//! The test step of `cargo xtask check` (T-521): the workspace's tests under
//! cargo-nextest, then the doc tests, which nextest does not run.

/// The cargo invocations of the step, in the order they run.
pub const RUNS: [&[&str]; 2] = [
    &["nextest", "run", "--workspace", "--locked"],
    &["test", "--doc", "--workspace", "--locked"],
];

#[cfg(test)]
mod tests {
    use super::RUNS;

    #[test]
    fn the_test_step_runs_nextest_and_then_the_doc_tests() {
        let runs: Vec<String> = RUNS.iter().map(|a| a.join(" ")).collect();
        assert_eq!(
            runs,
            [
                "nextest run --workspace --locked",
                "test --doc --workspace --locked",
            ]
        );
    }
}
