//! The timing step of `cargo xtask check` (T-106, T-198, T-508).
//!
//! The step runs four release tests of archviz-timing, one cargo run each:
//! `tests::solver_500_mixed_elements_under_50_ms`, the export and load tests
//! of the same 500 elements, and the export again with styled openings. Each
//! must run, pass and print a maximum time under its limit.

use archviz_timing::{EXPORT_LIMIT_MICROS, LIMIT_MICROS, LOAD_LIMIT_MICROS, PERF_PREFIX, PREFIX};
use std::path::Path;
use std::process::{Command, Stdio};

/// The solver test the step runs, as libtest names it.
pub const TEST: &str = "tests::solver_500_mixed_elements_under_50_ms";

/// The export test (T-508).
pub const EXPORT_TEST: &str = "perf::export_500_mixed_elements_under_budget";

/// The export test with styled openings (T-508, DEC-230).
pub const STYLED_EXPORT_TEST: &str = "perf::export_500_styled_elements_under_budget";

/// The load test (T-508).
pub const LOAD_TEST: &str = "perf::load_500_mixed_elements_under_budget";

/// Runs the timing tests in release and judges their output.
pub fn step(root: &Path) -> Result<(), String> {
    run(root, TEST, verdict)?;
    run(root, EXPORT_TEST, |ok, out| {
        perf_verdict(ok, out, EXPORT_LIMIT_MICROS, "export")
    })?;
    run(root, STYLED_EXPORT_TEST, |ok, out| {
        perf_verdict(ok, out, EXPORT_LIMIT_MICROS, "styled export")
    })?;
    run(root, LOAD_TEST, |ok, out| {
        perf_verdict(ok, out, LOAD_LIMIT_MICROS, "load")
    })
}

fn run(
    root: &Path,
    test: &str,
    judge: impl Fn(bool, &str) -> Result<String, String>,
) -> Result<(), String> {
    let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".to_string());
    let args = crate::release::args(&crate::release::Run::Test {
        name: test,
        nocapture: true,
    });
    let out = Command::new(cargo)
        .args(&args)
        .current_dir(root)
        .stderr(Stdio::inherit())
        .output()
        .map_err(|e| format!("could not run cargo {}: {e}", args.join(" ")))?;
    let stdout = String::from_utf8_lossy(&out.stdout);
    match judge(out.status.success(), &stdout) {
        Ok(line) => {
            println!("{line}");
            Ok(())
        }
        Err(e) => Err(format!("{e}\n--- test output ---\n{stdout}")),
    }
}

/// Passes only when the test exited successfully, exactly one test passed,
/// and the printed maximum is under the limit. Returns the timing line.
pub fn verdict(success: bool, stdout: &str) -> Result<String, String> {
    judge(success, stdout, PREFIX, LIMIT_MICROS, "solver")
}

/// [`verdict`] for the export and load tests, which print [`PERF_PREFIX`].
pub fn perf_verdict(
    success: bool,
    stdout: &str,
    limit: u128,
    what: &str,
) -> Result<String, String> {
    judge(success, stdout, PERF_PREFIX, limit, what)
}

fn judge(
    success: bool,
    stdout: &str,
    prefix: &str,
    limit: u128,
    what: &str,
) -> Result<String, String> {
    let line = stdout
        .lines()
        .map(str::trim)
        .find(|l| l.starts_with(prefix))
        .ok_or("the timing test printed no measurement; did it run?")?;
    let max = micros_after(line, "max ")
        .ok_or_else(|| format!("no maximum time in the timing line: {line}"))?;
    if max >= limit {
        return Err(format!(
            "{what} took {max} us, not under the {limit} us limit: {line}"
        ));
    }
    if !success {
        return Err(format!("the timing test failed: {line}"));
    }
    if !stdout.contains("test result: ok. 1 passed;") {
        return Err(format!("expected exactly one passing timing test: {line}"));
    }
    Ok(line.to_string())
}

/// The integer before " us" that follows `key` in `line`.
fn micros_after(line: &str, key: &str) -> Option<u128> {
    let rest = &line[line.find(key)? + key.len()..];
    let digits = rest.strip_suffix(rest.trim_start_matches(|c: char| c.is_ascii_digit()))?;
    let after = &rest[digits.len()..];
    if digits.is_empty() || !after.starts_with(" us") {
        return None;
    }
    digits.parse().ok()
}

#[cfg(test)]
mod tests {
    use super::{
        EXPORT_LIMIT_MICROS, LIMIT_MICROS, LOAD_LIMIT_MICROS, PERF_PREFIX, PREFIX, perf_verdict,
        verdict,
    };

    fn output(max: u128, result: &str) -> String {
        format!(
            "running 1 test\n{PREFIX} 250 walls, 125 openings, 125 occurrences, 1500 constraints, 10 runs: min 900 us, median 1200 us, max {max} us (limit 50000 us)\ntest tests::solver_500_mixed_elements_under_50_ms ... ok\n\ntest result: {result}\n"
        )
    }

    const OK: &str =
        "ok. 1 passed; 0 failed; 0 ignored; 0 measured; 7 filtered out; finished in 0.05s";
    const FAILED: &str =
        "FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 7 filtered out; finished in 0.60s";

    #[test]
    fn step_passes_a_run_under_the_bound() -> Result<(), String> {
        let line = verdict(true, &output(2_345, OK))?;
        assert!(line.starts_with(PREFIX) && line.contains("max 2345 us"));
        Ok(())
    }

    #[test]
    fn step_fails_at_or_over_the_bound() {
        for max in [LIMIT_MICROS, LIMIT_MICROS + 1, 612_000] {
            let e = verdict(false, &output(max, FAILED)).err();
            assert!(
                e.as_deref()
                    .is_some_and(|e| e.contains(&format!("solver took {max} us"))),
                "{e:?}"
            );
        }
        // Even if the test's own assert were lost, the step judges the number.
        assert!(verdict(true, &output(LIMIT_MICROS, OK)).is_err());
    }

    #[test]
    fn step_fails_when_the_test_fails() {
        assert!(verdict(false, &output(1_000, FAILED)).is_err());
    }

    #[test]
    fn step_fails_when_the_test_did_not_run() {
        let ignored = "running 1 test\ntest tests::solver_500_mixed_elements_under_50_ms ... ignored\n\ntest result: ok. 0 passed; 0 failed; 1 ignored\n";
        let filtered = "running 0 tests\n\ntest result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 8 filtered out\n";
        for stdout in [ignored, filtered, ""] {
            assert!(verdict(true, stdout).is_err(), "{stdout}");
        }
        let line_without_pass = output(1_000, "ok. 0 passed; 0 failed; 1 ignored");
        assert!(verdict(true, &line_without_pass).is_err());
    }

    #[test]
    fn step_fails_on_an_unreadable_time() {
        for bad in ["max us", "max 12ms", "max -3 us", "min 5 us"] {
            let stdout = format!("{PREFIX} {bad}\ntest result: {OK}\n");
            assert!(verdict(true, &stdout).is_err(), "{bad}");
        }
    }

    fn perf_output(max: u128, result: &str) -> String {
        format!(
            "running 1 test\n{PERF_PREFIX} export (scene package, dxf, glb, ifc), 10 runs: min 400000 us, median 450000 us, max {max} us (limit 1100000 us)\ntest perf::x ... ok\n\ntest result: {result}\n"
        )
    }

    /// T-508: the export and load tests are judged like the solver test.
    #[test]
    fn perf_step_passes_under_and_fails_at_or_over_its_limit() -> Result<(), String> {
        for (limit, what) in [(EXPORT_LIMIT_MICROS, "export"), (LOAD_LIMIT_MICROS, "load")] {
            let line = perf_verdict(true, &perf_output(limit - 1, OK), limit, what)?;
            assert!(line.starts_with(PERF_PREFIX));
            for max in [limit, limit + 1] {
                let e = perf_verdict(false, &perf_output(max, FAILED), limit, what).err();
                assert!(
                    e.as_deref()
                        .is_some_and(|e| e.contains(&format!("{what} took {max} us"))),
                    "{e:?}"
                );
            }
            // Even if the test's own assert were lost, the step judges the number.
            assert!(perf_verdict(true, &perf_output(limit, OK), limit, what).is_err());
        }
        Ok(())
    }

    #[test]
    fn perf_step_fails_when_the_test_failed_or_did_not_run() {
        let limit = EXPORT_LIMIT_MICROS;
        assert!(perf_verdict(false, &perf_output(1_000, FAILED), limit, "export").is_err());
        let ignored = "running 1 test\ntest perf::x ... ignored\n\ntest result: ok. 0 passed; 0 failed; 1 ignored\n";
        for stdout in [ignored, ""] {
            assert!(
                perf_verdict(true, stdout, limit, "export").is_err(),
                "{stdout}"
            );
        }
        let unreadable = format!("{PERF_PREFIX} max 12ms\ntest result: {OK}\n");
        assert!(perf_verdict(true, &unreadable, limit, "export").is_err());
    }
}
