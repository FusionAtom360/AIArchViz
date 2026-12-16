//! `cargo xtask golden`.

use std::process::Command;

use crate::{fixtures, step, workspace_root};

/// Regenerates every golden file. Review the diff by hand before committing.
pub fn golden() -> Result<(), String> {
    let root = workspace_root();
    step("schemas/document.schema.json", || {
        let schema = archviz_core::document_schema_json().map_err(|e| e.to_string())?;
        let path = root.join("schemas").join("document.schema.json");
        std::fs::write(&path, schema).map_err(|e| format!("{}: {e}", path.display()))
    })?;
    step("schemas/scene.schema.json", || {
        let schema = archviz_export::scene_schema_json().map_err(|e| e.to_string())?;
        let path = root.join("schemas").join("scene.schema.json");
        std::fs::write(&path, schema).map_err(|e| format!("{}: {e}", path.display()))
    })?;
    step("schemas/cli/*.schema.json", || {
        let dir = root.join("schemas").join("cli");
        std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        for (name, text) in archviz_cli::schemas()? {
            let path = dir.join(name);
            std::fs::write(&path, text).map_err(|e| format!("{}: {e}", path.display()))?;
        }
        Ok(())
    })?;
    step("fixtures/*/commands.txt", || {
        for (name, text) in fixtures::all()? {
            let dir = root.join("fixtures").join(name);
            std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
            let path = dir.join("commands.txt");
            std::fs::write(&path, text).map_err(|e| format!("{}: {e}", path.display()))?;
        }
        Ok(())
    })?;
    step(
        "insta snapshots (archviz-core, archviz-cli, archviz-export)",
        || {
            let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".to_string());
            let status = Command::new(cargo)
                .args([
                    "test",
                    "-p",
                    "archviz-core",
                    "-p",
                    "archviz-cli",
                    "-p",
                    "archviz-export",
                    "--locked",
                ])
                .env("INSTA_UPDATE", "always")
                .current_dir(&root)
                .status()
                .map_err(|e| format!("could not run cargo test: {e}"))?;
            if status.success() {
                Ok(())
            } else {
                Err(format!("cargo test exited with {status}"))
            }
        },
    )?;
    println!("xtask golden: done; review `git diff` before committing");
    Ok(())
}
