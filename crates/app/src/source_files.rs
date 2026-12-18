//! The app's source files, for the tests that check what ships.

use std::path::Path;

/// Every source file under `src`, in folders too, as (file name, code), each
/// cut at its test module. Test modules in files of their own (`tests`
/// folders, `tests.rs`, `*_tests.rs` files and folders) are left out: they do not ship.
pub(crate) fn shipped() -> Vec<(String, String)> {
    let mut sources = Vec::new();
    read(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("src"),
        &mut sources,
    );
    sources
}

fn read(dir: &Path, sources: &mut Vec<(String, String)>) {
    for entry in std::fs::read_dir(dir).unwrap_or_else(|e| panic!("{e}")) {
        let path = entry.unwrap_or_else(|e| panic!("{e}")).path();
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default();
        if path.is_dir() {
            if name != "tests" && !name.ends_with("_tests") {
                read(&path, sources);
            }
        } else if name != "tests.rs" && !name.ends_with("_tests.rs") {
            let code = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{e}"));
            // Only the part outside test modules ships.
            let code = code.split("#[cfg(test)]").next().unwrap_or("").to_string();
            sources.push((name, code));
        }
    }
}
