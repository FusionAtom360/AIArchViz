//! The one release build behind the timing and overflow steps (T-241).
//!
//! `cargo xtask check` first builds the release test binaries for both steps
//! in a single cargo invocation, so cargo compiles them in parallel. The two
//! steps then run their one test with the same package selection, so feature
//! unification matches and nothing is rebuilt. Build and run arguments both
//! come from [`args`].

use std::path::Path;
use std::process::Command;

/// The packages and targets both steps select: the solver timing test lives
/// in archviz-timing's library, the overflow test in archviz-core's.
const SELECTION: [&str; 6] = [
    "-p",
    "archviz-timing",
    "-p",
    "archviz-core",
    "--lib",
    "--locked",
];

/// What one cargo invocation does with the selected release test binaries.
pub enum Run<'a> {
    /// Build them and run nothing.
    Build,
    /// Run only the named test, with its output shown when `nocapture`.
    Test { name: &'a str, nocapture: bool },
}

/// The cargo arguments for a build or for one test run.
pub fn args(run: &Run) -> Vec<String> {
    let mut args: Vec<String> = ["test", "--release"].map(String::from).to_vec();
    args.extend(SELECTION.map(String::from));
    match run {
        Run::Build => args.push("--no-run".to_string()),
        Run::Test { name, nocapture } => {
            args.extend(["--", "--exact", name].map(String::from));
            if *nocapture {
                args.push("--nocapture".to_string());
            }
        }
    }
    args
}

/// Builds the release test binaries for the timing and overflow steps.
pub fn build(root: &Path) -> Result<(), String> {
    let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".to_string());
    let args = args(&Run::Build);
    let status = Command::new(cargo)
        .args(&args)
        .current_dir(root)
        .status()
        .map_err(|e| format!("could not run cargo {}: {e}", args.join(" ")))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("cargo {} exited with {status}", args.join(" ")))
    }
}

#[cfg(test)]
mod tests {
    use super::{Run, SELECTION, args};

    /// Everything before `--`, which is what cargo uses to pick and build targets.
    fn cargo_part(args: &[String]) -> Vec<String> {
        args.iter().take_while(|a| *a != "--").cloned().collect()
    }

    #[test]
    fn build_selects_both_packages_in_release_without_running() {
        let a = args(&Run::Build);
        assert_eq!(&a[..2], ["test", "--release"]);
        assert!(a.contains(&"--no-run".to_string()));
        assert!(!a.contains(&"--".to_string()));
        for needle in ["archviz-timing", "archviz-core", "--lib", "--locked"] {
            assert!(a.contains(&needle.to_string()), "{needle} missing: {a:?}");
        }
        // T-521: selecting xtask would compile archviz-cli in release.
        for unwanted in ["archviz-xtask", "archviz-cli", "--bins", "--workspace"] {
            assert!(!a.contains(&unwanted.to_string()), "{unwanted} in {a:?}");
        }
    }

    /// Same package selection, so feature unification matches and nothing rebuilds.
    #[test]
    fn every_run_has_the_build_selection() {
        let build = args(&Run::Build);
        let selection = |a: &[String]| -> Vec<String> {
            cargo_part(a)
                .into_iter()
                .filter(|x| x != "--no-run")
                .collect()
        };
        for nocapture in [false, true] {
            let run = args(&Run::Test {
                name: "a::b",
                nocapture,
            });
            assert_eq!(selection(&run), selection(&build));
        }
        for s in SELECTION {
            assert!(build.contains(&s.to_string()));
        }
    }

    #[test]
    fn a_run_names_exactly_one_test() {
        let a = args(&Run::Test {
            name: "tests::x",
            nocapture: true,
        });
        let tail: Vec<&str> = a
            .iter()
            .skip_while(|x| *x != "--")
            .map(String::as_str)
            .collect();
        assert_eq!(tail, ["--", "--exact", "tests::x", "--nocapture"]);
        let quiet = args(&Run::Test {
            name: "o::t",
            nocapture: false,
        });
        assert!(!quiet.contains(&"--nocapture".to_string()));
    }
}
