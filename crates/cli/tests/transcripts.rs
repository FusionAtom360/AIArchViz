//! Golden transcripts of the `archviz` binary, and the project lock (T-117).

use std::fmt::Write as _;
use std::fs::{File, OpenOptions};
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// `text` with the folder's path (as it appears inside JSON) replaced by
/// `<dir>`, so transcripts do not depend on where tests run.
fn redact(text: &str, dir: &Path) -> String {
    let quoted = serde_json::to_string(&dir.display().to_string()).unwrap_or_default();
    text.replace(quoted.trim_matches('"'), "<dir>")
}

/// Runs `archviz <sub> <dir>` with `stdin`; returns (stdout with the folder
/// path redacted, exit status).
fn archviz(sub: &str, dir: &Path, stdin: &str) -> (String, i32) {
    let mut child = Command::new(env!("CARGO_BIN_EXE_archviz"))
        .arg(sub)
        .arg(dir)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap_or_else(|e| panic!("spawn: {e}"));
    if let Some(mut input) = child.stdin.take() {
        let _ = input.write_all(stdin.as_bytes());
    }
    let out = child
        .wait_with_output()
        .unwrap_or_else(|e| panic!("wait: {e}"));
    (
        redact(String::from_utf8_lossy(&out.stdout).trim_end(), dir),
        out.status.code().unwrap_or(-1),
    )
}

fn fresh_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("archviz-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

/// Records each step as `$ archviz <sub>`, `< stdin`, `> stdout`, `= status`.
struct Transcript {
    dir: PathBuf,
    text: String,
}

impl Transcript {
    fn step(&mut self, sub: &str, stdin: &str) -> String {
        let (out, status) = archviz(sub, &self.dir, stdin);
        let _ = writeln!(
            self.text,
            "$ archviz {sub}\n< {}\n> {out}\n= {status}\n",
            stdin.trim()
        );
        out
    }
}

const PROJECT: &str = "11111111-1111-4111-8111-111111111111";
const BUILDING: &str = "22222222-2222-4222-8222-222222222222";

fn command(n: u8, kind: &str, args: &str) -> String {
    format!(
        r#"{{"id":"00000000-0000-4000-8000-0000000000{n:02}","idempotency_key":"00000000-0000-4000-9000-0000000000{n:02}","kind":"{kind}","args":{args}}}"#
    )
}

fn json(text: &str) -> serde_json::Value {
    serde_json::from_str(text).unwrap_or(serde_json::Value::Null)
}

#[test]
fn golden_transcript() {
    let mut t = Transcript {
        dir: fresh_dir("transcript"),
        text: String::new(),
    };
    let new = format!(
        r#"{{"name":"Shop","building":"Main","project_id":"{PROJECT}","building_id":"{BUILDING}"}}"#
    );
    t.step("new", &new);
    t.step("new", &new);
    let storey = command(
        1,
        "set_storey",
        r#"{"storey":null,"name":"Ground","elevation":{"value":0,"source":"user_stated"},"floor_to_floor":{"value":3048000000,"source":"user_stated"},"default_ceiling_height":{"value":2743200000,"source":"proposed"}}"#,
    );
    let node = command(2, "create_node", r#"{"x":0,"y":0}"#);
    t.step("apply", &format!(r#"{{"action":{{"kind":"commands","commands":[{storey},{node}]}},"timestamp_ms":1000,"actor":"user"}}"#));
    let feet = command(3, "set_project_units", r#"{"default_unit":"feet"}"#);
    let action = format!(r#"{{"kind":"commands","commands":[{feet}]}}"#);
    let proposal = t.step("propose", &format!(r#"{{"action":{action}}}"#));
    let id = json(&proposal)["result"]["proposal_id"]
        .as_str()
        .unwrap_or_default()
        .to_string();
    let commit = format!(
        r#"{{"proposal_id":"{id}","base_version":1,"action":{action},"timestamp_ms":2000,"actor":"user"}}"#
    );
    t.step("commit", &commit);
    t.step("commit", &commit);
    t.step("query", r#"{"collection":"storeys"}"#);
    t.step(
        "query",
        r#"{"collection":"walls","id":"99999999-9999-4999-8999-999999999999"}"#,
    );
    t.step("solve", "");
    t.step("validate", "");
    t.step("required-parameters", "");
    t.step("undo", r#"{"timestamp_ms":3000,"actor":"user"}"#);
    t.step("query", r#"{"collection":"project"}"#);
    t.step("validate", "{not json");
    t.step("teleport", "");
    let log = std::fs::read_to_string(t.dir.join("log.jsonl")).unwrap_or_default();
    let _ = writeln!(t.text, "log.jsonl:\n{log}");
    let empty = fresh_dir("not-a-project");
    let (out, status) = archviz("validate", &empty, "");
    let _ = writeln!(
        t.text,
        "$ archviz validate <empty folder>\n> {out}\n= {status}"
    );
    let _ = std::fs::remove_dir_all(&t.dir);
    insta::assert_snapshot!(t.text);
}

fn hold_lock(dir: &Path) -> File {
    let file = OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(dir.join("project.lock"))
        .unwrap_or_else(|e| panic!("open lock: {e}"));
    file.try_lock().unwrap_or_else(|e| panic!("lock: {e}"));
    file
}

/// Done when: a second process receives the lock error.
#[test]
fn a_second_process_receives_the_lock_error() {
    let dir = fresh_dir("lock");
    let new = format!(
        r#"{{"name":"Shop","building":"Main","project_id":"{PROJECT}","building_id":"{BUILDING}"}}"#
    );
    assert_eq!(archviz("new", &dir, &new).1, 0);
    // This test process holds the project open, as a host would.
    let held = hold_lock(&dir);
    let (out, status) = archviz("validate", &dir, "");
    assert_eq!(status, 5, "{out}");
    assert_eq!(json(&out)["error"]["code"], "LOCKED");
    assert_eq!(json(&out)["ok"], false);
    drop(held);
    // Once released, the project opens again.
    let (out, status) = archviz("validate", &dir, "");
    assert_eq!(status, 0, "{out}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// T-212: `redo` beside `undo` reapplies what undo reverted, byte for byte,
/// records a Redo event, and with nothing to redo changes nothing and says
/// why.
#[test]
fn redo_reapplies_what_undo_reverted() {
    let dir = fresh_dir("redo");
    let new = format!(
        r#"{{"name":"Shop","building":"Main","project_id":"{PROJECT}","building_id":"{BUILDING}"}}"#
    );
    assert_eq!(archviz("new", &dir, &new).1, 0);
    let (genesis, _) = archviz("query", &dir, "");
    let (out, status) = archviz("redo", &dir, "");
    assert_eq!(status, 11, "{out}");
    assert_eq!(json(&out)["error"]["message"], "nothing to redo");
    let node = command(1, "create_node", r#"{"x":0,"y":0}"#);
    let apply = format!(
        r#"{{"action":{{"kind":"commands","commands":[{node}]}},"timestamp_ms":1000,"actor":"user"}}"#
    );
    assert_eq!(archviz("apply", &dir, &apply).1, 0);
    let (committed, _) = archviz("query", &dir, "");
    assert_ne!(committed, genesis);
    let (out, status) = archviz("undo", &dir, r#"{"timestamp_ms":2000,"actor":"user"}"#);
    assert_eq!(status, 0, "{out}");
    assert_eq!(archviz("query", &dir, "").0, genesis);
    let (out, status) = archviz("redo", &dir, r#"{"timestamp_ms":3000,"actor":"user"}"#);
    assert_eq!(status, 0, "{out}");
    assert_eq!(json(&out)["result"]["version"], 3);
    assert_eq!(json(&out)["result"]["entry"]["event"]["kind"], "redo");
    assert_eq!(json(&out)["result"]["entry"]["timestamp_ms"], 3000);
    assert_eq!(json(&out)["result"]["proposal"]["echo"][0], "Redo commit 1");
    assert_eq!(archviz("query", &dir, "").0, committed, "byte for byte");
    let log = std::fs::read_to_string(dir.join("log.jsonl")).unwrap_or_default();
    let (out, status) = archviz("redo", &dir, "");
    assert_eq!(status, 11, "{out}");
    assert_eq!(json(&out)["error"]["code"], "NOTHING_TO_UNDO");
    assert_eq!(
        std::fs::read_to_string(dir.join("log.jsonl")).unwrap_or_default(),
        log,
        "a refused redo writes nothing"
    );
    assert_eq!(archviz("query", &dir, "").0, committed);
    let _ = std::fs::remove_dir_all(&dir);
}

/// DEC-17: AcknowledgeViolations goes through propose like any command, and
/// a key naming no violation present after the proposal is refused.
#[test]
fn acknowledging_a_violation_that_is_not_there_is_refused() {
    let dir = fresh_dir("acknowledge");
    let new = format!(
        r#"{{"name":"Shop","building":"Main","project_id":"{PROJECT}","building_id":"{BUILDING}"}}"#
    );
    assert_eq!(archviz("new", &dir, &new).1, 0);
    let wall = "33333333-3333-4333-8333-333333333333";
    let ack = command(
        1,
        "acknowledge_violations",
        &format!(
            r#"{{"keys":[{{"kind":"wall_length","entities":["{wall}"]}}],"acknowledged":true}}"#
        ),
    );
    let (out, status) = archviz(
        "propose",
        &dir,
        &format!(r#"{{"action":{{"kind":"commands","commands":[{ack}]}}}}"#),
    );
    assert_eq!(status, 7, "{out}");
    assert_eq!(json(&out)["error"]["code"], "COMMAND_FAILED");
    assert_eq!(
        json(&out)["error"]["message"],
        format!(
            "command 0: no wall_length violation of {wall} is present after this proposal's commands"
        )
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// DEC-18: SetOpeningSize goes through propose like any command; an opening
/// that does not exist is refused, and so is a request that names no size.
#[test]
fn resizing_an_opening_that_is_not_there_is_refused() {
    let dir = fresh_dir("set-opening-size");
    let new = format!(
        r#"{{"name":"Shop","building":"Main","project_id":"{PROJECT}","building_id":"{BUILDING}"}}"#
    );
    assert_eq!(archviz("new", &dir, &new).1, 0);
    let opening = "44444444-4444-4444-8444-444444444444";
    for (args, message) in [
        (
            format!(r#"{{"opening":"{opening}","width":914400000,"height":null,"sill":null}}"#),
            format!("command 0: no entity {opening}"),
        ),
        (
            format!(r#"{{"opening":"{opening}","width":null,"height":null,"sill":null}}"#),
            "command 0: invalid arguments: none of width, height and sill is given".to_string(),
        ),
    ] {
        let size = command(1, "set_opening_size", &args);
        let (out, status) = archviz(
            "propose",
            &dir,
            &format!(r#"{{"action":{{"kind":"commands","commands":[{size}]}}}}"#),
        );
        assert_eq!(status, 7, "{out}");
        assert_eq!(json(&out)["error"]["code"], "COMMAND_FAILED");
        let got = json(&out)["error"]["message"]
            .as_str()
            .unwrap_or("")
            .to_string();
        assert!(got.starts_with(&message), "{got}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// DEC-19: SetSpace, SetSlab and SetCeiling go through propose like any
/// command; an entity that does not exist is refused, and so is a request
/// that names no field or a non-positive thickness.
#[test]
fn editing_a_room_that_is_not_there_is_refused() {
    let dir = fresh_dir("set-room");
    let new = format!(
        r#"{{"name":"Shop","building":"Main","project_id":"{PROJECT}","building_id":"{BUILDING}"}}"#
    );
    assert_eq!(archviz("new", &dir, &new).1, 0);
    let id = "44444444-4444-4444-8444-444444444444";
    for (kind, args, message) in [
        (
            "set_space",
            format!(r#"{{"space":"{id}","name":"Office","seed":null}}"#),
            format!("command 0: no entity {id}"),
        ),
        (
            "set_space",
            format!(r#"{{"space":"{id}","name":null,"seed":null}}"#),
            "command 0: invalid arguments: none of name, seed and finishes is given".to_string(),
        ),
        (
            "set_slab",
            format!(r#"{{"slab":"{id}","thickness":0,"elevation":null}}"#),
            "command 0: invalid arguments: thickness must be more than 0".to_string(),
        ),
        (
            "set_ceiling",
            format!(r#"{{"ceiling":"{id}","thickness":null,"elevation":914400000}}"#),
            format!("command 0: no entity {id}"),
        ),
        // DEC-22: a top on a wall that is not there.
        (
            "set_wall_top",
            format!(r#"{{"wall":"{id}","top":{{"kind":"storey"}}}}"#),
            format!("command 0: no entity {id}"),
        ),
        // DEC-23: a roof that is not there, and one edit that names no field.
        (
            "set_roof",
            format!(
                r#"{{"roof":"{id}","high_edge_height":null,"low_edge_height":null,"pitch":null,"overhang":null,"thickness":914400000,"fascia_depth":null}}"#
            ),
            format!("command 0: no entity {id}"),
        ),
    ] {
        let edit = command(1, kind, &args);
        let (out, status) = archviz(
            "propose",
            &dir,
            &format!(r#"{{"action":{{"kind":"commands","commands":[{edit}]}}}}"#),
        );
        assert_eq!(status, 7, "{out}");
        assert_eq!(json(&out)["error"]["code"], "COMMAND_FAILED");
        let got = json(&out)["error"]["message"]
            .as_str()
            .unwrap_or("")
            .to_string();
        assert!(got.starts_with(&message), "{got}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}
