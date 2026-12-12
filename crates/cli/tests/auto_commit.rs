//! Auto-commit levels in the host (T-322, spec 9.4, DEC-42): the level is a
//! per-project setting, off for a project written before it, changed only
//! through `Shared::set_auto_commit` (the app), never by a tool.

use std::path::PathBuf;

use archviz_cli::host::Shared;
use archviz_cli::tools::{TOOLS, call, input_schema};
use archviz_cli::{Host, store};
use archviz_core::{AutoCommit, Uuid};
use serde_json::{Value, json};

struct Fixed(u128);

impl Host for Fixed {
    fn now_ms(&mut self) -> i64 {
        5000
    }
    fn new_uuid(&mut self) -> Uuid {
        self.0 += 1;
        Uuid::from_bytes(self.0.to_be_bytes())
    }
}

fn new_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("archviz-auto-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let new = archviz_cli::NewRequest {
        name: "Shop".to_string(),
        building: "Main".to_string(),
        project_id: Some(Uuid::from_bytes([1; 16])),
        building_id: Some(Uuid::from_bytes([2; 16])),
    };
    archviz_cli::new_project(&dir, new, &mut Fixed(100)).unwrap_or_else(|e| panic!("{e:?}"));
    dir
}

fn fresh(name: &str) -> (PathBuf, Shared) {
    let dir = new_dir(name);
    let project = store::open(&dir).unwrap_or_else(|e| panic!("{e:?}"));
    (dir, Shared::new(project, Box::new(Fixed(0))))
}

fn node(n: u32) -> Value {
    json!({
        "id": format!("00000000-0000-4000-8000-{n:012}"),
        "idempotency_key": format!("00000000-0000-4000-9000-{n:012}"),
        "kind": "create_node",
        "args": {"position": {"at": {"x": format!("{n} in"), "y": "0"}}}
    })
}

fn ok(r: Result<Value, archviz_cli::CliError>) -> Value {
    r.unwrap_or_else(|e| panic!("{e:?}"))
}

/// Done when: the default is off, and a project written before the setting
/// existed (no settings file) reads as off.
#[test]
fn a_project_with_no_setting_reads_as_off() {
    let (dir, shared) = fresh("default");
    assert!(!dir.join("settings.json").exists());
    assert_eq!(shared.project.auto_commit(), AutoCommit::Off);
    assert_eq!(shared.edit.auto_commit(), AutoCommit::Off);
}

/// The level belongs to the project: it survives a reopen and a copy, and a
/// file that does not name a level reads as off.
#[test]
fn the_level_is_kept_with_the_project() {
    let (dir, mut shared) = fresh("kept");
    shared
        .set_auto_commit(AutoCommit::AllButBlocked)
        .unwrap_or_else(|e| panic!("{e:?}"));
    assert_eq!(shared.edit.auto_commit(), AutoCommit::AllButBlocked);
    let copy = dir.with_extension("copy");
    let _ = std::fs::remove_dir_all(&copy);
    shared
        .project
        .copy_to(&copy)
        .unwrap_or_else(|e| panic!("{e:?}"));
    drop(shared);
    let reopened = Shared::new(
        store::open(&dir).unwrap_or_else(|e| panic!("{e:?}")),
        Box::new(Fixed(0)),
    );
    assert_eq!(reopened.edit.auto_commit(), AutoCommit::AllButBlocked);
    drop(reopened);
    let copied = store::open(&copy).unwrap_or_else(|e| panic!("{e:?}"));
    assert_eq!(copied.auto_commit(), AutoCommit::AllButBlocked);
    drop(copied);
    std::fs::write(
        dir.join("settings.json"),
        "{\"auto_commit\":\"everything\"}",
    )
    .unwrap_or_else(|e| panic!("{e}"));
    let odd = store::open(&dir).unwrap_or_else(|e| panic!("{e:?}"));
    assert_eq!(
        odd.auto_commit(),
        AutoCommit::Off,
        "an unknown level is off"
    );
}

/// Done when: the setting cannot be changed through any tool. Every tool is
/// called with every spelling of the setting; none moves it, none writes a
/// settings file, and no tool's schema or description offers it.
#[test]
fn no_tool_changes_the_setting() {
    let (dir, mut shared) = fresh("tools");
    let levels = ["unambiguous", "all_but_blocked"];
    for tool in TOOLS {
        let text = format!("{} {}", tool.name, tool.description).to_lowercase();
        assert!(
            !text.contains("auto_commit") && !text.contains("setting"),
            "{}",
            tool.name
        );
        if let Some(schema) = input_schema(tool.name) {
            let schema = schema.to_string();
            assert!(!schema.contains("auto_commit"), "{} schema", tool.name);
        }
        for level in levels {
            for key in [
                "auto_commit",
                "autoCommit",
                "level",
                "setting",
                "auto_commit_unambiguous",
            ] {
                let args = json!({ key: level });
                let _ = call(&mut shared, tool.name, args);
                let nested =
                    json!({"commands": [], "settings": {key: level}, "proposal_id": level});
                let _ = call(&mut shared, tool.name, nested);
            }
        }
    }
    assert_eq!(shared.edit.auto_commit(), AutoCommit::Off);
    assert_eq!(shared.project.auto_commit(), AutoCommit::Off);
    assert!(!dir.join("settings.json").exists());
}

/// Off asks, as 9.4 says; Unambiguous and AllButBlocked commit an
/// unambiguous proposal with no confirm, logged with its actor.
#[test]
fn a_level_commits_through_commit_proposal_and_the_host_records_it() {
    for (level, commits) in [
        (AutoCommit::Off, false),
        (AutoCommit::Unambiguous, true),
        (AutoCommit::AllButBlocked, true),
    ] {
        let (_dir, mut shared) = fresh(&format!("commit-{}", level.name()));
        shared
            .set_auto_commit(level)
            .unwrap_or_else(|e| panic!("{e:?}"));
        let p = ok(call(
            &mut shared,
            "propose_edit",
            json!({"commands": [node(1)]}),
        ));
        let id = p["proposal_id"].clone();
        let out = ok(call(
            &mut shared,
            "commit_proposal",
            json!({"proposal_id": id}),
        ));
        if commits {
            assert_eq!(out["status"], "committed", "{level:?}: {out}");
            assert_eq!(shared.project.history.version(), 1);
            let record = &shared.auto_commits[0];
            assert_eq!((record.sequence, record.actor.as_str()), (1, "mcp"));
            assert_eq!(record.level, level);
            assert_eq!(record.echo.len(), 1);
        } else {
            assert_eq!(out["status"], "pending_confirmation", "{level:?}: {out}");
            assert_eq!(shared.project.history.version(), 0);
            assert!(shared.auto_commits.is_empty());
        }
    }
}
