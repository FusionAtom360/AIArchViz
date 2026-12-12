//! Helpers shared by the agent tests.

#![allow(dead_code)]

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use archviz_agent::{Agent, AgentBackend, HostTools, Tools};
use archviz_cli::host::Shared;
use archviz_cli::{Host, store};
use archviz_core::{Uuid, ViewContext, ViewFrame};
use archviz_eval::Scene;

const INCH: i64 = 25_400_000;

/// A fixed clock and counted ids.
struct TestHost(u8);

impl Host for TestHost {
    fn now_ms(&mut self) -> i64 {
        0
    }

    fn new_uuid(&mut self) -> Uuid {
        self.0 += 1;
        Uuid::from_bytes([self.0; 16])
    }
}

/// A fresh, empty folder under the system temp directory.
pub fn temp(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("archviz-agent-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap_or_else(|e| panic!("{e}"));
    dir
}

/// A project holding the evaluation scene `scene`, as the app would hold it,
/// with the user looking through `view`.
pub fn project(dir: &Path, scene: &str, view: Option<ViewContext>) -> Arc<Mutex<Shared>> {
    let scene = Scene::named(scene).unwrap_or_else(|e| panic!("{e:?}"));
    store::create(dir, scene.history.document()).unwrap_or_else(|e| panic!("{e:?}"));
    let project = store::open(dir).unwrap_or_else(|e| panic!("{e:?}"));
    let mut shared = Shared::new(project, Box::new(TestHost(0)));
    // Tests that confirm do so themselves; none waits for a user (T-324).
    shared
        .set_confirm_wait(std::time::Duration::ZERO)
        .unwrap_or_else(|e| panic!("{e:?}"));
    shared.view = view;
    Arc::new(Mutex::new(shared))
}

/// Every byte of every file under `dir`, as lossy text.
pub fn all_files(dir: &Path) -> String {
    let mut out = String::new();
    for entry in std::fs::read_dir(dir).unwrap_or_else(|e| panic!("{e}")) {
        let path = entry.unwrap_or_else(|e| panic!("{e}")).path();
        if path.is_dir() {
            out.push_str(&all_files(&path));
        } else {
            // A file held under an exclusive lock cannot be read.
            out.push_str(&String::from_utf8_lossy(
                &std::fs::read(&path).unwrap_or_default(),
            ));
        }
    }
    out
}

type Positions = BTreeMap<String, (i64, i64)>;

/// Each item's center, by label.
fn positions(shared: &Arc<Mutex<Shared>>) -> Positions {
    let shared = shared.lock().unwrap_or_else(|e| panic!("{e}"));
    shared
        .project
        .history
        .document()
        .occurrences
        .values()
        .map(|o| {
            (
                o.label.to_string(),
                (o.center.x.nanometers(), o.center.y.nanometers()),
            )
        })
        .collect()
}

fn version(shared: &Arc<Mutex<Shared>>) -> u64 {
    let shared = shared.lock().unwrap_or_else(|e| panic!("{e}"));
    shared.project.history.version()
}

fn say(agent: &mut Agent, tools: &mut dyn Tools, text: &str) -> String {
    println!("You: {text}");
    let reply = agent
        .send(text, tools)
        .unwrap_or_else(|e| panic!("{text}: {e}"));
    println!("Assistant: {reply}");
    reply
}

/// Plays the user pressing Confirm in the app on the one pending proposal:
/// confirms and commits it, and returns the note the app sends with the next
/// message.
fn confirm_pending(shared: &Arc<Mutex<Shared>>, tools: &mut dyn Tools) -> String {
    let id = {
        let mut shared = shared.lock().unwrap_or_else(|e| panic!("{e}"));
        let pending: Vec<_> = shared
            .pending_proposals()
            .into_iter()
            .filter(|p| !p.stale)
            .collect();
        assert_eq!(pending.len(), 1, "one proposal to confirm: {pending:?}");
        let p = &pending[0];
        println!("  [user confirms: {}]", p.echo.join(" "));
        shared.edit.confirm(p.id).unwrap_or_else(|e| panic!("{e}"));
        p.id.to_string()
    };
    let out = tools.call("commit_proposal", &format!(r#"{{"proposal_id":"{id}"}}"#));
    assert!(out.contains("committed"), "{out}");
    format!("[From the app: the user confirmed proposal {id} and it is committed.]")
}

/// T-306's conversation on the `names` scene, whatever the backend: three
/// edits the user confirms, then one that could mean either of two items.
pub fn three_edits_and_a_question(backend: Box<dyn AgentBackend>, name: &str) -> Agent {
    let dir = temp(name);
    let view = ViewContext {
        frame: ViewFrame::Plan,
        selection: Vec::new(),
        hovered: None,
    };
    let shared = project(&dir, "names", Some(view));
    let mut tools = HostTools::new(&shared);
    let mut agent = Agent::new(backend);

    let mut note = String::new();
    for (request, label, dx, dy) in [
        ("Move the lathe 2 feet north.", "EQ-004", 0, 24 * INCH),
        ("Move the workbench 3 feet west.", "EQ-003", -36 * INCH, 0),
        ("Move the lathe about 6 inches east.", "EQ-004", 6 * INCH, 0),
    ] {
        let before = positions(&shared);
        let v = version(&shared);
        say(&mut agent, &mut tools, &format!("{note}\n{request}"));
        assert_eq!(version(&shared), v, "nothing commits without the user");
        note = confirm_pending(&shared, &mut tools);
        assert_eq!(version(&shared), v + 1, "{request} was not committed");
        let mut expected = before;
        let at = expected
            .get_mut(label)
            .unwrap_or_else(|| panic!("no {label}"));
        *at = (at.0 + dx, at.1 + dy);
        assert_eq!(positions(&shared), expected, "{request}");
        println!("  [checked: {label} moved by ({dx}, {dy}) nm, nothing else moved]");
    }

    let v = version(&shared);
    let ambiguous = format!("{note}\nMove the shelf unit 1 foot south.");
    let reply = say(&mut agent, &mut tools, &ambiguous);
    assert!(reply.contains('?'), "no question: {reply}");
    assert_eq!(version(&shared), v);
    let pending = shared
        .lock()
        .unwrap_or_else(|e| panic!("{e}"))
        .pending_proposals();
    assert!(
        pending.iter().all(|p| p.stale),
        "it proposed without asking: {pending:?}"
    );

    // Every key starts "sk-"; none is in the project or the conversation.
    assert!(!all_files(&dir).contains("sk-"));
    assert!(!format!("{:?}", agent.history()).contains("sk-"));
    agent
}

/// Every file under `dir` with its bytes. A file that cannot be read fails the
/// test, so close the project first.
pub fn files(dir: &Path) -> Vec<(PathBuf, Vec<u8>)> {
    let mut out = Vec::new();
    for entry in std::fs::read_dir(dir).unwrap_or_else(|e| panic!("{e}")) {
        let path = entry.unwrap_or_else(|e| panic!("{e}")).path();
        if path.is_dir() {
            out.extend(files(&path));
        } else {
            let bytes = std::fs::read(&path).unwrap_or_else(|e| panic!("{e}"));
            out.push((path, bytes));
        }
    }
    out
}
