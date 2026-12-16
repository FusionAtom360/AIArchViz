//! T-521: each crate's integration tests are one binary, `tests/it.rs`, with
//! the other files in `tests/` as its modules. Cargo no longer finds a new
//! file by itself, so this fails on one that `it.rs` does not declare.

use std::path::Path;

/// What is wrong with the integration tests of the crate at `dir`.
fn problems(dir: &Path) -> Result<Vec<String>, String> {
    let read =
        |path: &Path| std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()));
    let tests = dir.join("tests");
    let mut modules = Vec::new();
    let Ok(entries) = std::fs::read_dir(&tests) else {
        return Ok(Vec::new());
    };
    for entry in entries {
        let path = entry.map_err(|e| e.to_string())?.path();
        if path.extension().is_some_and(|e| e == "rs") {
            let stem = path.file_stem().unwrap_or_default();
            modules.push(stem.to_string_lossy().into_owned());
        }
    }
    modules.sort_unstable();
    modules.retain(|m| m != "it");
    let manifest = read(&dir.join("Cargo.toml"))?;
    let mut found = Vec::new();
    for needle in ["autotests = false", "[[test]]", "path = \"tests/it.rs\""] {
        if !manifest.lines().any(|l| l.trim() == needle) {
            found.push(format!("{}: Cargo.toml has no `{needle}`", dir.display()));
        }
    }
    let root = read(&tests.join("it.rs"))?;
    for module in modules {
        let declaration = format!("mod {module};");
        if !root.lines().any(|l| l.trim() == declaration) {
            found.push(format!("{}: it.rs has no `{declaration}`", tests.display()));
        }
    }
    Ok(found)
}

#[cfg(test)]
mod tests {
    use super::problems;

    #[test]
    fn every_integration_test_file_is_a_module_of_one_binary() -> Result<(), String> {
        let crates = crate::workspace_root().join("crates");
        let mut found = Vec::new();
        for entry in std::fs::read_dir(crates).map_err(|e| e.to_string())? {
            found.extend(problems(&entry.map_err(|e| e.to_string())?.path())?);
        }
        assert!(found.is_empty(), "{}", found.join("\n"));
        Ok(())
    }
}
