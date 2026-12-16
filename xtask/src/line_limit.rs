//! The line limit on source files (T-520a). A file over `LIMIT` lines fails
//! `cargo xtask check` unless the committed baseline lists it; a listed file
//! fails if it grew, or if it no longer needs listing, so the list only shrinks.

use std::collections::{BTreeMap, BTreeSet};
use std::io::ErrorKind;
use std::path::Path;
use std::process::Command;

const LIMIT: usize = 500;
/// Relative to the workspace root.
const BASELINE: &str = "xtask/line-limit-baseline.txt";
const SOURCES: [&str; 5] = ["*.rs", "*.cpp", "*.h", "*.cs", "*.py"];

/// Runs the gate on the repository at `root`.
pub fn check(root: &Path) -> Result<(), String> {
    let path = root.join(BASELINE);
    let text = std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    let found = findings(&source_files(root)?, &parse_baseline(&text)?);
    if found.is_empty() {
        return Ok(());
    }
    Err(found.join("\n"))
}

/// Each source file that is tracked, or new and not ignored, with its lines.
fn source_files(root: &Path) -> Result<BTreeMap<String, usize>, String> {
    let output = Command::new("git")
        .args(["ls-files", "-z", "--cached", "--others"])
        .args(["--exclude-standard", "--"])
        .args(SOURCES)
        .current_dir(root)
        .output()
        .map_err(|e| format!("could not run git ls-files: {e}"))?;
    if !output.status.success() {
        let error = String::from_utf8_lossy(&output.stderr);
        return Err(format!(
            "git ls-files exited with {}\n{error}",
            output.status
        ));
    }
    let listed = String::from_utf8(output.stdout).map_err(|e| e.to_string())?;
    let mut files = BTreeMap::new();
    for path in listed.split('\0').filter(|p| !p.is_empty()) {
        match std::fs::read(root.join(path)) {
            Ok(bytes) => {
                files.insert(path.to_string(), count_lines(&bytes));
            }
            // Deleted but not yet staged.
            Err(e) if e.kind() == ErrorKind::NotFound => {}
            Err(e) => return Err(format!("{path}: {e}")),
        }
    }
    Ok(files)
}

fn count_lines(bytes: &[u8]) -> usize {
    bytes.split_inclusive(|b| *b == b'\n').count()
}

/// Reads `<lines> <path>` lines into path to lines.
fn parse_baseline(text: &str) -> Result<BTreeMap<String, usize>, String> {
    let mut baseline = BTreeMap::new();
    for (index, line) in text.lines().enumerate() {
        let bad = |why: &str| format!("{BASELINE}:{}: {why}: `{line}`", index + 1);
        let (count, path) = line
            .split_once(' ')
            .ok_or_else(|| bad("expected `<lines> <path>`"))?;
        let count = count.parse().map_err(|_| bad("not a line count"))?;
        if baseline.insert(path.to_string(), count).is_some() {
            return Err(bad("path listed twice"));
        }
    }
    Ok(baseline)
}

/// What is wrong with `files` (path to lines) against `baseline`, in path order.
fn findings(files: &BTreeMap<String, usize>, baseline: &BTreeMap<String, usize>) -> Vec<String> {
    let paths: BTreeSet<&String> = files.keys().chain(baseline.keys()).collect();
    paths
        .into_iter()
        .filter_map(|path| match (files.get(path), baseline.get(path)) {
            (Some(&now), None) if now > LIMIT => Some(format!(
                "{path}: {now} lines, over the limit of {LIMIT}; split it"
            )),
            (Some(&now), Some(_)) if now <= LIMIT => Some(format!(
                "{path}: {now} lines, within the limit; remove it from {BASELINE}"
            )),
            (Some(&now), Some(&was)) if now > was => Some(format!(
                "{path}: grew from {was} to {now} lines; put new code in a new file"
            )),
            (None, Some(_)) => Some(format!("{path}: gone; remove it from {BASELINE}")),
            _ => None,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn map(entries: &[(&str, usize)]) -> BTreeMap<String, usize> {
        entries.iter().map(|(p, n)| (p.to_string(), *n)).collect()
    }

    #[test]
    fn passes_at_the_limit_and_for_listed_files_that_did_not_grow() {
        let files = map(&[("a.rs", 500), ("b.rs", 700), ("c.rs", 600)]);
        let baseline = map(&[("b.rs", 700), ("c.rs", 650)]);
        assert_eq!(findings(&files, &baseline), Vec::<String>::new());
    }

    #[test]
    fn fails_on_an_unlisted_file_over_the_limit() {
        let found = findings(&map(&[("a.rs", 501)]), &map(&[]));
        assert_eq!(found.len(), 1, "{found:?}");
        assert!(found[0].contains("a.rs: 501 lines"), "{found:?}");
    }

    #[test]
    fn fails_on_a_listed_file_that_grew() {
        let found = findings(&map(&[("a.rs", 701)]), &map(&[("a.rs", 700)]));
        assert_eq!(found.len(), 1, "{found:?}");
        assert!(found[0].contains("grew from 700 to 701"), "{found:?}");
    }

    #[test]
    fn fails_on_a_listed_file_now_within_the_limit_or_gone() {
        let baseline = map(&[("gone.rs", 700), ("small.rs", 700)]);
        let found = findings(&map(&[("small.rs", 500)]), &baseline);
        assert_eq!(found.len(), 2, "{found:?}");
        assert!(found[0].starts_with("gone.rs: ") && found[0].contains("gone"));
        assert!(found[1].starts_with("small.rs: 500 lines"), "{found:?}");
    }

    #[test]
    fn counts_lines_with_or_without_a_final_newline() {
        assert_eq!(count_lines(b""), 0);
        assert_eq!(count_lines(b"a\nb\n"), 2);
        assert_eq!(count_lines(b"a\r\nb"), 2);
    }

    #[test]
    fn reads_the_baseline_and_rejects_a_bad_line() -> Result<(), String> {
        let read = parse_baseline("700 a.rs\r\n600 dir/b c.py\n")?;
        assert_eq!(read, map(&[("a.rs", 700), ("dir/b c.py", 600)]));
        for bad in ["a.rs", "many a.rs", "700 a.rs\n800 a.rs\n"] {
            assert!(parse_baseline(bad).is_err(), "{bad:?}");
        }
        Ok(())
    }

    fn git(dir: &Path, args: &[&str]) -> Result<(), String> {
        let status = Command::new("git")
            .args(args)
            .current_dir(dir)
            .status()
            .map_err(|e| e.to_string())?;
        status
            .success()
            .then_some(())
            .ok_or(format!("git {args:?}"))
    }

    /// The whole gate on a small repository: which files it reads, then a pass
    /// and a failure.
    #[test]
    fn reads_source_files_that_git_does_not_ignore() -> Result<(), String> {
        let root = std::env::temp_dir().join(format!("xtask-line-limit-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let write = |path: &str, lines: usize| {
            let path = root.join(path);
            let dir = path.parent().ok_or("no parent")?;
            std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
            std::fs::write(path, "x\n".repeat(lines)).map_err(|e| e.to_string())
        };
        write("xtask/line-limit-baseline.txt", 0)?;
        write("src/small.rs", 500)?;
        write("notes.md", 900)?;
        write("target/ignored.rs", 900)?;
        std::fs::write(root.join(".gitignore"), "target/\n").map_err(|e| e.to_string())?;
        git(&root, &["init", "--quiet"])?;
        git(&root, &["add", "."])?;
        check(&root)?;

        // Not yet added, so the gate sees a new file before it is committed.
        for extension in ["rs", "cpp", "h", "cs", "py"] {
            write(&format!("src/new.{extension}"), 501)?;
        }
        let error = check(&root).err().ok_or("the gate passed")?;
        for extension in ["rs", "cpp", "h", "cs", "py"] {
            assert!(
                error.contains(&format!("src/new.{extension}: 501")),
                "{error}"
            );
        }
        assert!(
            !error.contains("notes.md") && !error.contains("target/"),
            "{error}"
        );
        std::fs::remove_dir_all(&root).map_err(|e| e.to_string())
    }
}
