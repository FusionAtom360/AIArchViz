//! The solver timing step of `cargo xtask check` (T-106, T-198).
//!
//! The step runs `tests::solver_500_mixed_elements_under_50_ms` of
//! archviz-timing in a release build and fails unless that one test ran, passed and printed a
//! maximum solve time under [`LIMIT_MICROS`].

use archviz_timing::{LIMIT_MICROS, PREFIX};
use std::path::Path;
use std::process::{Command, Stdio};

/// The test the step runs, as libtest names it.
pub const TEST: &str = "tests::solver_500_mixed_elements_under_50_ms";

/// Runs the timing test in release and judges its output.
pub fn step(root: &Path) -> Result<(), String> {
    let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".to_string());
    let args = crate::release::args(&crate::release::Run::Test {
        name: TEST,
        nocapture: true,
    });
    let out = Command::new(cargo)
        .args(&args)
        .current_dir(root)
        .stderr(Stdio::inherit())
        .output()
        .map_err(|e| format!("could not run cargo {}: {e}", args.join(" ")))?;
    let stdout = String::from_utf8_lossy(&out.stdout);
    match verdict(out.status.success(), &stdout) {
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
    let line = stdout
        .lines()
        .map(str::trim)
        .find(|l| l.starts_with(PREFIX))
        .ok_or("the timing test printed no measurement; did it run?")?;
    let max = micros_after(line, "max ")
        .ok_or_else(|| format!("no maximum time in the timing line: {line}"))?;
    if max >= LIMIT_MICROS {
        return Err(format!(
            "solver took {max} us, not under the {LIMIT_MICROS} us limit: {line}"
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
    use super::{LIMIT_MICROS, PREFIX, verdict};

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
}
