//! Which tests skipped themselves in a check (T-660).
//!
//! A test whose tool or file is missing prints a line that starts with
//! `SKIPPED: ` and says what it needs, then returns, so nextest counts it as
//! passed. `.config/nextest.toml` keeps every test's output in a JUnit report,
//! and the check reads that report to list those tests.

use std::collections::BTreeSet;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

/// The start of the line a test prints when it skips itself.
const MARK: &str = "SKIPPED: ";

/// One test that skipped itself, and what it needs.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Skip {
    /// The test binary and the test's name.
    pub test: String,
    pub needs: String,
}

/// Where nextest writes the report `.config/nextest.toml` asks for.
pub fn report_path(root: &Path) -> PathBuf {
    root.join("target/nextest/default/junit.xml")
}

/// The skips in a JUnit report, sorted and without repeats.
pub fn skips(junit: &str) -> Result<Vec<Skip>, String> {
    if !junit.contains("<testsuites") || !junit.trim_end().ends_with("</testsuites>") {
        return Err("not a whole JUnit report".to_string());
    }
    let mut found = BTreeSet::new();
    // Text in the report is escaped, so `<testcase ` only starts a test.
    for case in junit.split("<testcase ").skip(1) {
        let attribute = |name: &str| {
            let (_, rest) = case.split_once(name)?;
            Some(unescape(rest.split_once('"')?.0))
        };
        let (Some(name), Some(binary)) = (attribute("name=\""), attribute(" classname=\"")) else {
            return Err("a test case without a name".to_string());
        };
        for tag in ["system-out", "system-err"] {
            let text = case
                .split_once(&format!("<{tag}>"))
                .and_then(|(_, rest)| rest.split_once(&format!("</{tag}>")))
                .map_or("", |(text, _)| text);
            for needs in text.lines().filter_map(|l| l.strip_prefix(MARK)) {
                found.insert(Skip {
                    test: format!("{binary} {name}"),
                    needs: unescape(needs.trim_end()),
                });
            }
        }
    }
    Ok(found.into_iter().collect())
}

/// XML's five named characters, `&amp;` last so nothing is read twice.
fn unescape(text: &str) -> String {
    text.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&amp;", "&")
}

/// How many tests the skips are: one test may name two needs.
fn tests(skips: &[Skip]) -> usize {
    skips.iter().map(|s| &s.test).collect::<BTreeSet<_>>().len()
}

/// The list the check ends with.
pub fn list(skips: &[Skip]) -> String {
    let count = match tests(skips) {
        0 => return "xtask check: no test skipped itself".to_string(),
        1 => "1 test skipped itself".to_string(),
        n => format!("{n} tests skipped themselves"),
    };
    let lines: String = skips
        .iter()
        .map(|s| format!("\n  {}: {}", s.test, s.needs))
        .collect();
    format!("xtask check: {count} and proved nothing:{lines}")
}

/// Runs the check's steps and reads the report they leave at `report`.
/// Returns the list to print, when the tests ran, and the check's result.
pub fn around(
    report: &Path,
    require: bool,
    steps: impl FnOnce() -> Result<(), String>,
) -> (Option<String>, Result<(), String>) {
    // Never read an earlier run's report as this one's.
    match std::fs::remove_file(report) {
        Err(e) if e.kind() != ErrorKind::NotFound => {
            let e = format!("could not remove {}: {e}", report.display());
            return (None, Err(e));
        }
        _ => {}
    }
    let result = steps();
    let found = std::fs::read_to_string(report)
        .map_err(|e| e.to_string())
        .and_then(|text| skips(&text));
    match found {
        Ok(found) => {
            let failed = require && !found.is_empty();
            let result = result.and_then(|()| {
                if failed {
                    Err(format!(
                        "xtask check: --require-proofs: {} test(s) skipped, listed above",
                        tests(&found)
                    ))
                } else {
                    Ok(())
                }
            });
            (Some(list(&found)), result)
        }
        // A step that failed may have stopped before the tests.
        Err(e) => {
            let result = result.and_then(|()| {
                Err(format!(
                    "xtask check: cannot tell which tests skipped: {}: {e}",
                    report.display()
                ))
            });
            (None, result)
        }
    }
}

/// Reads the arguments after `check`: true for `--require-proofs`.
pub fn parse_args(args: &[String]) -> Result<bool, String> {
    let mut require = false;
    for arg in args {
        match arg.as_str() {
            "--require-proofs" => require = true,
            other => return Err(format!("xtask check: unknown argument `{other}`")),
        }
    }
    Ok(require)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A report as nextest writes it: one test that ran, and, when `skipped`,
    /// two that skipped themselves.
    fn junit(skipped: bool) -> String {
        let skips = if skipped {
            "        <testcase name=\"convert::tests::real_step\" classname=\"archviz-converters\" time=\"0.01\">
            <system-out>running 1 test</system-out>
            <system-err>SKIPPED: set ARCHVIZ_G9_STEP to the G-9 STEP file to run S-4
</system-err>
        </testcase>
        <testcase name=\"a_model\" classname=\"archviz-converters::it\" time=\"0.01\">
            <system-err>SKIPPED: FreeCAD (C:\\a &amp; b) isn&apos;t installed
SKIPPED: FreeCAD (C:\\a &amp; b) isn&apos;t installed
</system-err>
        </testcase>
"
        } else {
            ""
        };
        format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>
<testsuites name=\"nextest-run\" tests=\"3\">
    <testsuite name=\"archviz-converters\">
        <testcase name=\"ran\" classname=\"archviz-converters\" time=\"0.01\">
            <system-out>a file was skipped: [\"x\"]</system-out>
            <system-err>note: not SKIPPED: at all</system-err>
        </testcase>
        <testcase name=\"quiet\" classname=\"archviz-converters\" time=\"0.01\"/>
{skips}    </testsuite>
</testsuites>
"
        )
    }

    fn skip(test: &str, needs: &str) -> Skip {
        Skip {
            test: test.to_string(),
            needs: needs.to_string(),
        }
    }

    #[test]
    fn a_report_names_each_skipped_test_with_what_it_needs() {
        assert_eq!(
            skips(&junit(true)).unwrap(),
            [
                skip(
                    "archviz-converters convert::tests::real_step",
                    "set ARCHVIZ_G9_STEP to the G-9 STEP file to run S-4"
                ),
                skip(
                    "archviz-converters::it a_model",
                    "FreeCAD (C:\\a & b) isn't installed"
                ),
            ]
        );
        assert_eq!(skips(&junit(false)).unwrap(), []);
    }

    #[test]
    fn a_report_that_is_cut_off_or_is_not_one_is_refused() {
        let whole = junit(true);
        assert!(skips(&whole[..whole.len() / 2]).is_err());
        assert!(skips("").is_err());
    }

    #[test]
    fn the_list_counts_the_tests_and_says_so_when_there_are_none() {
        let text = list(&skips(&junit(true)).unwrap());
        assert!(text.contains("2 tests skipped themselves"), "{text}");
        assert!(
            text.contains("  archviz-converters convert::tests::real_step: set ARCHVIZ_G9_STEP")
        );
        assert!(list(&[]).contains("no test skipped itself"));
    }

    struct Report(PathBuf);

    impl Report {
        fn new(tag: &str) -> Report {
            let dir =
                std::env::temp_dir().join(format!("archviz-proofs-{tag}-{}", std::process::id()));
            std::fs::create_dir_all(&dir).unwrap();
            Report(dir.join("junit.xml"))
        }

        /// Stand-in steps that write `text` as the tests' report.
        fn run(
            &self,
            text: Option<String>,
            require: bool,
            result: Result<(), String>,
        ) -> (Option<String>, Result<(), String>) {
            around(&self.0, require, || {
                if let Some(text) = text {
                    std::fs::write(&self.0, text).unwrap();
                }
                result
            })
        }
    }

    impl Drop for Report {
        fn drop(&mut self) {
            if let Some(dir) = self.0.parent() {
                let _ = std::fs::remove_dir_all(dir);
            }
        }
    }

    #[test]
    fn without_the_option_skips_are_listed_and_the_check_passes() {
        let (text, result) = Report::new("plain").run(Some(junit(true)), false, Ok(()));
        assert_eq!(result, Ok(()));
        assert!(text.unwrap().contains("2 tests skipped themselves"));
    }

    #[test]
    fn with_the_option_a_skip_fails_the_check() {
        let report = Report::new("require");
        let (text, result) = report.run(Some(junit(true)), true, Ok(()));
        assert!(result.unwrap_err().contains("--require-proofs"));
        assert!(text.unwrap().contains("a_model"));
        let (text, result) = report.run(Some(junit(false)), true, Ok(()));
        assert_eq!(result, Ok(()));
        assert!(text.unwrap().contains("no test skipped itself"));
    }

    #[test]
    fn a_failed_step_keeps_its_own_error_and_still_lists_the_skips() {
        let (text, result) =
            Report::new("failed").run(Some(junit(true)), true, Err("clippy".into()));
        assert_eq!(result, Err("clippy".to_string()));
        assert!(text.unwrap().contains("a_model"));
    }

    /// An earlier run's report is never read as this run's.
    #[test]
    fn a_report_left_by_an_earlier_run_is_not_read() {
        let report = Report::new("stale");
        std::fs::write(&report.0, junit(false)).unwrap();
        let (text, result) = report.run(None, false, Err("fmt".into()));
        assert_eq!((text, result), (None, Err("fmt".to_string())));
        std::fs::write(&report.0, junit(false)).unwrap();
        let (_, result) = report.run(None, true, Ok(()));
        assert!(result.unwrap_err().contains("junit.xml"));
    }

    #[test]
    fn nextest_is_told_to_keep_every_tests_output() {
        let path = crate::workspace_root().join(".config/nextest.toml");
        let text = std::fs::read_to_string(&path).unwrap_or_default();
        for line in [
            "[profile.default.junit]",
            "path = \"junit.xml\"",
            "store-success-output = true",
        ] {
            assert!(text.lines().any(|l| l == line), "no `{line}`");
        }
    }

    #[test]
    fn check_takes_the_option_and_nothing_else() {
        let args = |a: &[&str]| parse_args(&a.iter().map(|s| s.to_string()).collect::<Vec<_>>());
        assert_eq!(args(&[]), Ok(false));
        assert_eq!(args(&["--require-proofs"]), Ok(true));
        assert!(args(&["--fast"]).is_err());
    }

    /// `cargo xtask package` runs the check with `--require-proofs` before it
    /// builds anything, and stops when that fails.
    #[test]
    fn package_stops_when_the_proofs_fail() {
        let root = std::env::temp_dir().join(format!("archviz-proofs-pkg-{}", std::process::id()));
        let viewer = root.join("target/ue/Windows");
        std::fs::create_dir_all(&viewer).unwrap();
        std::fs::write(viewer.join("ArchVizHost.exe"), "stand-in").unwrap();
        let got = crate::package::build(&root, || Err("a test skipped itself".to_string()));
        let made = root.join("target/package").exists();
        let _ = std::fs::remove_dir_all(&root);
        assert_eq!(got, Err("a test skipped itself".to_string()));
        assert!(!made);
    }
}
