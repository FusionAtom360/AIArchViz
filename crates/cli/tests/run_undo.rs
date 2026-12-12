//! An agent run is one undo step (T-323, spec 8.4, 9.4, DEC-42): commits an
//! agent makes in one exchange with auto-commit on share a group, and the
//! group is in the log.

use std::path::PathBuf;

use archviz_cli::host::Shared;
use archviz_cli::tools::{Client, call_from};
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

fn fresh(name: &str, level: AutoCommit) -> (PathBuf, Shared) {
    let dir = std::env::temp_dir().join(format!("archviz-run-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let new = archviz_cli::NewRequest {
        name: "Shop".to_string(),
        building: "Main".to_string(),
        project_id: Some(Uuid::from_bytes([1; 16])),
        building_id: Some(Uuid::from_bytes([2; 16])),
    };
    archviz_cli::new_project(&dir, new, &mut Fixed(100)).unwrap_or_else(|e| panic!("{e:?}"));
    let project = store::open(&dir).unwrap_or_else(|e| panic!("{e:?}"));
    let mut shared = Shared::new(project, Box::new(Fixed(0)));
    shared
        .set_auto_commit(level)
        .unwrap_or_else(|e| panic!("{e:?}"));
    (dir, shared)
}

fn node(n: u32) -> Value {
    json!({
        "id": format!("00000000-0000-4000-8000-{n:012}"),
        "idempotency_key": format!("00000000-0000-4000-9000-{n:012}"),
        "kind": "create_node",
        "args": {"position": {"at": {"x": format!("{n} in"), "y": "0"}}}
    })
}

fn tool(shared: &mut Shared, client: Client, name: &str, args: Value) -> Value {
    call_from(shared, client, name, args).unwrap_or_else(|e| panic!("{name}: {e:?}"))
}

/// The agent proposes and commits one node; true when it committed.
fn agent_node(shared: &mut Shared, n: u32) -> bool {
    let p = tool(
        shared,
        Client::Agent,
        "propose_edit",
        json!({"commands": [node(n)]}),
    );
    let out = tool(
        shared,
        Client::Agent,
        "commit_proposal",
        json!({"proposal_id": p["proposal_id"]}),
    );
    out["status"] == "committed"
}

/// Done when: three commits of one exchange undo in one step and redo in
/// one step; the commit of a later exchange is its own step.
#[test]
fn an_exchange_is_one_undo_step_and_the_next_is_another() {
    let (_dir, mut shared) = fresh("steps", AutoCommit::AllButBlocked);
    let start = shared.project.history.document().clone();
    shared.edit.user_spoke();
    for n in 1..=3 {
        assert!(agent_node(&mut shared, n));
    }
    let after = shared.project.history.document().clone();
    assert_eq!(shared.project.history.peek_undo_count(), 3);
    shared.edit.user_spoke();
    assert!(agent_node(&mut shared, 4));
    assert_eq!(
        shared.project.history.peek_undo_count(),
        1,
        "later exchange"
    );

    let history = &mut shared.project.history;
    let log = |h: &mut archviz_core::History, event| {
        let entry = archviz_core::LogEntry {
            sequence: h.version() + 1,
            timestamp_ms: 0,
            actor: "user".to_string(),
            event,
        };
        h.apply_entry(&entry).unwrap_or_else(|e| panic!("{e}"));
    };
    log(history, archviz_core::Event::Undo);
    assert_eq!(history.peek_undo_count(), 3);
    log(history, archviz_core::Event::Undo);
    assert_eq!(*history.document(), start, "three commits in one step");
    log(history, archviz_core::Event::Redo);
    assert_eq!(history.peek_undo_count(), 3);
    assert_eq!(*history.document(), after);
}

/// A user's own commit between two agent commits splits the group, and the
/// group survives a reopen (it is in log.jsonl).
#[test]
fn a_user_commit_splits_the_run_and_the_group_is_in_the_log() {
    let (dir, mut shared) = fresh("split", AutoCommit::AllButBlocked);
    shared.edit.user_spoke();
    assert!(agent_node(&mut shared, 1));
    // The user's confirmed edit: not made by the level.
    let p = tool(
        &mut shared,
        Client::Mcp,
        "propose_edit",
        json!({"commands": [node(2)]}),
    );
    shared
        .set_auto_commit(AutoCommit::Off)
        .unwrap_or_else(|e| panic!("{e:?}"));
    shared
        .confirm(
            serde_json::from_value::<Uuid>(p["proposal_id"].clone())
                .unwrap_or_else(|e| panic!("{e}: {p}")),
        )
        .unwrap_or_else(|e| panic!("{e:?}"));
    tool(
        &mut shared,
        Client::Agent,
        "commit_proposal",
        json!({"proposal_id": p["proposal_id"]}),
    );
    shared
        .set_auto_commit(AutoCommit::AllButBlocked)
        .unwrap_or_else(|e| panic!("{e:?}"));
    assert!(agent_node(&mut shared, 3));
    assert_eq!(shared.project.history.version(), 3);
    assert_eq!(shared.project.history.peek_undo_count(), 1);
    drop(shared);
    let reopened = store::open(&dir).unwrap_or_else(|e| panic!("{e:?}"));
    assert_eq!(reopened.history.version(), 3);
    assert_eq!(reopened.history.peek_undo_count(), 1);
    let log = std::fs::read_to_string(dir.join("log.jsonl")).unwrap_or_else(|e| panic!("{e}"));
    let lines: Vec<&str> = log.lines().collect();
    assert!(lines[0].contains("\"group\""), "{}", lines[0]);
    assert!(!lines[1].contains("\"group\""), "{}", lines[1]);
    let group = |line: &str| {
        serde_json::from_str::<Value>(line)
            .unwrap_or_else(|e| panic!("{e}"))
            .pointer("/event/group")
            .cloned()
    };
    assert!(group(lines[0]).is_some());
    assert_eq!(group(lines[0]), group(lines[2]), "one exchange, one group");
}
