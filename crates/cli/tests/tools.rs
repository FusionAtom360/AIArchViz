//! The tool surface the host serves (T-304, spec 9.1, 9.4, 9.6): the table of
//! tools and their tiers, dispatch onto core, confirmation, saving and path
//! confinement.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use archviz_cli::host::{Attached, Shared, serve};
use archviz_cli::tools::{TOOLS, Tier, call, input_schema, spec};
use archviz_cli::{ErrorCode, Host, store};
use archviz_core::{Uuid, ViewContext, ViewFrame};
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

fn fresh(name: &str) -> (PathBuf, Shared) {
    let dir = std::env::temp_dir().join(format!("archviz-tools-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let new = archviz_cli::NewRequest {
        name: "Shop".to_string(),
        building: "Main".to_string(),
        project_id: Some(Uuid::from_bytes([1; 16])),
        building_id: Some(Uuid::from_bytes([2; 16])),
    };
    archviz_cli::new_project(&dir, new, &mut Fixed(100)).unwrap_or_else(|e| panic!("{e:?}"));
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

fn code(r: Result<Value, archviz_cli::CliError>) -> ErrorCode {
    match r {
        Ok(v) => panic!("expected an error, got {v}"),
        Err(e) => e.code,
    }
}

const NAMES: [(&str, Tier); 27] = [
    ("get_proposal", Tier::T0),
    ("determining_dimensions", Tier::T0),
    ("get_scene_summary", Tier::T0),
    ("get_entity", Tier::T0),
    ("find_entities", Tier::T0),
    ("get_view_context", Tier::T0),
    ("resolve_reference", Tier::T0),
    ("resolve_direction", Tier::T0),
    ("measure", Tier::T0),
    ("list_violations", Tier::T0),
    ("required_parameters", Tier::T0),
    ("asset_access", Tier::T0),
    ("propose_edit", Tier::T1),
    ("discard_proposal", Tier::T1),
    ("commit_proposal", Tier::T2),
    ("undo", Tier::T2),
    ("redo", Tier::T2),
    ("apply_operator", Tier::T1),
    ("export_dxf", Tier::T2),
    ("export_scene_package", Tier::T2),
    ("export_ifc", Tier::T2),
    ("push_to_ue", Tier::T2),
    ("search_assets", Tier::T3),
    ("fetch_asset", Tier::T3),
    ("search_materials", Tier::T3),
    ("fetch_material", Tier::T3),
    ("request_purchase", Tier::T4),
];

/// 9.1: the table names every tool with its tier; only tools with a backend
/// have a schema and can be listed (Q-110 1 (a)).
#[test]
fn the_table_is_the_tool_set_of_9_1() {
    let names: BTreeSet<&str> = TOOLS.iter().map(|t| t.name).collect();
    assert_eq!(names.len(), TOOLS.len(), "no name twice");
    for (name, tier) in NAMES {
        let t = spec(name).unwrap_or_else(|| panic!("{name} missing"));
        assert_eq!(t.tier, tier, "{name}");
    }
    assert_eq!(TOOLS.len(), NAMES.len());
    let backed: Vec<&str> = TOOLS.iter().filter(|t| t.backed).map(|t| t.name).collect();
    // The 19 of T-304, the three of T-504, the two of T-514, T-593's one and
    // T-655's one.
    assert_eq!(backed.len(), 26);
    for t in TOOLS {
        let schema = input_schema(t.name);
        assert_eq!(schema.is_some(), t.backed, "{}", t.name);
        if let Some(schema) = schema {
            assert_eq!(schema["type"], "object", "{}", t.name);
            assert!(!t.description.is_empty());
        }
    }
    assert!(!spec("push_to_ue").is_some_and(|t| t.backed));
    let assets = ["search_assets", "fetch_asset", "request_purchase"];
    for backed in assets.iter().chain(&["search_materials", "fetch_material"]) {
        assert!(spec(backed).is_some_and(|t| t.backed), "{backed}");
    }
}

/// A resolver's view context comes from the app, never from the agent.
#[test]
fn the_view_context_schemas_do_not_ask_the_agent_for_a_camera() {
    for name in ["resolve_reference", "resolve_direction"] {
        let schema = input_schema(name).unwrap_or_else(|| panic!("{name}"));
        assert!(schema["properties"].get("context").is_none(), "{name}");
        let required = schema["required"].as_array().cloned().unwrap_or_default();
        assert!(!required.iter().any(|r| r == "context"), "{name}");
    }
}

#[test]
fn every_query_tool_answers_on_a_fresh_project() {
    let (dir, mut shared) = fresh("queries");
    shared.view = Some(ViewContext {
        frame: ViewFrame::Plan,
        selection: vec![],
        hovered: None,
    });
    for name in [
        "get_scene_summary",
        "find_entities",
        "get_view_context",
        "list_violations",
        "required_parameters",
    ] {
        let out = ok(call(&mut shared, name, json!({})));
        assert!(out.is_object(), "{name}");
    }
    let out = ok(call(
        &mut shared,
        "resolve_direction",
        json!({"term": "right"}),
    ));
    assert!(out.is_object());
    ok(call(
        &mut shared,
        "resolve_reference",
        json!({"selected": true}),
    ));
    // An agent may not supply its own camera.
    let own =
        json!({"term": "right", "context": {"frame": "plan", "selection": [], "hovered": null}});
    assert_eq!(
        code(call(&mut shared, "resolve_direction", own)),
        ErrorCode::BadRequest
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn without_a_view_from_the_app_the_view_tools_say_so() {
    let (dir, mut shared) = fresh("noview");
    for (name, args) in [
        ("get_view_context", json!({})),
        ("resolve_direction", json!({"term": "left"})),
        ("resolve_reference", json!({"pointed": true})),
    ] {
        assert_eq!(code(call(&mut shared, name, args)), ErrorCode::NotFound);
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// 9.4: commit waits for the user; once the app confirms, the entry is saved
/// T-331: a queued proposal names the nodes of the one before it, so a
/// result says which entity each command that makes one will make. The id
/// derives from the command's idempotency key, which a client cannot compute.
#[test]
fn a_proposal_says_which_entities_its_commands_will_create() {
    let (dir, mut shared) = fresh("created");
    let two = ok(call(
        &mut shared,
        "propose_edit",
        json!({"commands": [node(1), node(2)]}),
    ));
    let key = |n: u32| -> Uuid {
        serde_json::from_value(json!(format!("00000000-0000-4000-9000-{n:012}")))
            .unwrap_or_else(|e| panic!("{e}"))
    };
    let made = |n: u32| Uuid::derive(key(n), "command", "0").to_string();
    assert_eq!(
        two["created"],
        json!([
            {"kind": "node", "id": made(1)},
            {"kind": "node", "id": made(2)},
        ])
    );
    // A command that makes nothing is not listed; the entity can be named at
    // once by a proposal queued after.
    let after = two["proposal_id"].as_str().unwrap_or_default().to_string();
    let constraint = json!({
        "id": "00000000-0000-4000-8000-000000000003",
        "idempotency_key": "00000000-0000-4000-9000-000000000003",
        "kind": "add_constraint",
        "args": {"kind": {"kind": "fixed", "reference": {"kind": "node", "node": made(1)},
            "axis": "x", "value": {"at": {"x": "1 in"}}}, "source": "user_stated"}
    });
    let then = ok(call(
        &mut shared,
        "propose_edit",
        json!({"commands": [constraint], "after": after}),
    ));
    assert_eq!(then["created"], json!([]));
    let _ = std::fs::remove_dir_all(dir);
}

/// to the project files before the history moves.
#[test]
fn commit_waits_for_the_app_and_is_then_saved() {
    let (dir, mut shared) = fresh("commit");
    let proposed = ok(call(
        &mut shared,
        "propose_edit",
        json!({"commands": [node(1)]}),
    ));
    let id = proposed["proposal_id"]
        .as_str()
        .unwrap_or_default()
        .to_string();
    assert!(!proposed["echo"].as_array().is_none_or(Vec::is_empty));
    for _ in 0..2 {
        let out = ok(call(
            &mut shared,
            "commit_proposal",
            json!({"proposal_id": id}),
        ));
        assert_eq!(out["status"], "pending_confirmation");
        assert_eq!(shared.project.history.version(), 0);
    }
    let uuid: Uuid = serde_json::from_value(json!(id)).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(shared.pending_proposals().len(), 1);
    shared.edit.confirm(uuid).unwrap_or_else(|e| panic!("{e}"));
    let out = ok(call(
        &mut shared,
        "commit_proposal",
        json!({"proposal_id": id}),
    ));
    assert_eq!(out["status"], "committed");
    assert_eq!(shared.project.history.version(), 1);
    drop(shared);
    let reopened = store::open(&dir).unwrap_or_else(|e| panic!("{e:?}"));
    assert_eq!(reopened.history.version(), 1, "the entry reached log.jsonl");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn undo_and_redo_are_proposals_and_discard_forgets_them() {
    let (dir, mut shared) = fresh("undo");
    let p = ok(call(
        &mut shared,
        "propose_edit",
        json!({"commands": [node(1)]}),
    ));
    let id = p["proposal_id"].as_str().unwrap_or_default().to_string();
    let uuid: Uuid = serde_json::from_value(json!(id)).unwrap_or_else(|e| panic!("{e}"));
    shared.edit.confirm(uuid).unwrap_or_else(|e| panic!("{e}"));
    ok(call(
        &mut shared,
        "commit_proposal",
        json!({"proposal_id": id}),
    ));
    let u = ok(call(&mut shared, "undo", json!({})));
    assert!(u["proposal_id"].is_string());
    assert_eq!(shared.project.history.version(), 1, "undo only proposes");
    let uid = u["proposal_id"].as_str().unwrap_or_default().to_string();
    ok(call(
        &mut shared,
        "discard_proposal",
        json!({"proposal_id": uid}),
    ));
    assert_eq!(
        code(call(
            &mut shared,
            "discard_proposal",
            json!({"proposal_id": uid})
        )),
        ErrorCode::NotFound
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn unknown_and_unbacked_tools_and_bad_arguments_are_refused() {
    let (dir, mut shared) = fresh("refuse");
    assert_eq!(
        code(call(&mut shared, "rm_rf", json!({}))),
        ErrorCode::BadRequest
    );
    assert_eq!(
        code(call(&mut shared, "push_to_ue", json!({}))),
        ErrorCode::BadRequest
    );
    for (name, args) in [
        ("get_entity", json!({"id": 5})),
        ("find_entities", json!({"nope": 1})),
        ("propose_edit", json!({"commands": "x"})),
        ("commit_proposal", json!({})),
        ("undo", json!({"extra": 1})),
        ("get_scene_summary", json!([])),
        ("apply_operator", json!({"operator": "shell"})),
    ] {
        assert_eq!(
            code(call(&mut shared, name, args)),
            ErrorCode::BadRequest,
            "{name}"
        );
    }
    let _ = std::fs::remove_dir_all(&dir);
}

fn dxf_in(shared: &mut Shared, destination: &str) -> Result<Value, archviz_cli::CliError> {
    call(shared, "export_dxf", json!({"destination": destination}))
}

/// 9.6: file paths resolve inside the project directory.
#[test]
fn exports_stay_inside_the_project_directory() {
    let (dir, mut shared) = fresh("paths");
    // An export is written when the app confirms it (DEC-30).
    let confirm = |shared: &mut Shared, asked: Value| {
        let id: Uuid =
            serde_json::from_value(asked["proposal_id"].clone()).unwrap_or_else(|e| panic!("{e}"));
        shared.confirm(id).unwrap_or_else(|e| panic!("{e:?}"));
        ok(call(shared, "commit_proposal", json!({"proposal_id": id})))
    };
    let asked = ok(dxf_in(&mut shared, "out/plan.dxf"));
    let out = confirm(&mut shared, asked);
    assert!(dir.join("out").join("plan.dxf").is_file());
    assert_eq!(out["destination"], "out/plan.dxf");
    let asked = ok(call(
        &mut shared,
        "export_scene_package",
        json!({"destination": "package"}),
    ));
    let pkg = confirm(&mut shared, asked);
    assert_eq!(pkg["format"], "scene_package");
    let outside = dir.parent().map(Path::to_path_buf).unwrap_or_default();
    for bad in [
        "",
        "../escape.dxf",
        "a/../../escape.dxf",
        "a/./b.dxf",
        "/abs.dxf",
        "\\abs.dxf",
        "C:/abs.dxf",
        "C:abs.dxf",
        "a:b.dxf",
        "a//b.dxf",
        "con.dxf ",
        "plan.dxf.",
        "log.jsonl",
        "out/plan.dxf",
    ] {
        assert!(dxf_in(&mut shared, bad).is_err(), "accepted {bad:?}");
    }
    assert!(!outside.join("escape.dxf").exists());
    let _ = std::fs::remove_dir_all(&dir);
}

/// T-388 (REVIEW-3 M-8): a format or bidirectional control character would
/// show the confirmed path in another order than the file's.
#[test]
fn a_destination_with_a_format_or_bidi_character_is_refused() {
    let (dir, mut shared) = fresh("bidi");
    let listing = |dir: &Path| -> BTreeSet<PathBuf> {
        std::fs::read_dir(dir)
            .unwrap_or_else(|e| panic!("{e}"))
            .filter_map(|e| e.ok().map(|e| e.path()))
            .collect()
    };
    let before = listing(&dir);
    for c in [
        '\u{202e}',
        '\u{202a}',
        '\u{2066}',
        '\u{2069}',
        '\u{200e}',
        '\u{061c}',
        '\u{200b}',
        '\u{00ad}',
        '\u{feff}',
        '\u{e0001}',
    ] {
        for (tool, to) in [
            ("export_dxf", format!("plan{c}fxd.dxf")),
            ("export_dxf", format!("ou{c}t/plan.dxf")),
            ("export_scene_package", format!("pack{c}age")),
        ] {
            let out = call(&mut shared, tool, json!({"destination": to}));
            assert_eq!(code(out), ErrorCode::BadRequest, "{tool} {to:?}");
        }
    }
    assert!(shared.pending_proposals().is_empty(), "nothing to confirm");
    assert_eq!(listing(&dir), before, "nothing is written");
    // Other letters outside ASCII are still names.
    ok(dxf_in(&mut shared, "pläne/平面.dxf"));
    let _ = std::fs::remove_dir_all(&dir);
}

/// T-388 (P6): what an MCP client commits is logged as `mcp`.
#[test]
fn a_commit_over_the_pipe_is_logged_as_mcp() {
    let (dir, shared) = fresh("actor");
    let shared = Arc::new(Mutex::new(shared));
    let server = serve(&shared, &dir, Box::new(|| {})).unwrap_or_else(|e| panic!("{e:?}"));
    let attached = Attached::open(&dir).unwrap_or_else(|e| panic!("{e:?}"));
    let p = ok(attached.call("propose_edit", &json!({"commands": [node(1)]})));
    let id = p["proposal_id"].clone();
    let uuid: Uuid = serde_json::from_value(id.clone()).unwrap_or_else(|e| panic!("{e}"));
    shared
        .lock()
        .unwrap_or_else(|e| panic!("{e}"))
        .confirm(uuid)
        .unwrap_or_else(|e| panic!("{e:?}"));
    let out = ok(attached.call("commit_proposal", &json!({"proposal_id": id})));
    assert_eq!(out["status"], "committed");
    let log = std::fs::read_to_string(dir.join("log.jsonl")).unwrap_or_default();
    let last: Value =
        serde_json::from_str(log.lines().last().unwrap_or_default()).unwrap_or_default();
    assert_eq!(last["actor"], "mcp", "{log}");
    drop(attached);
    drop(server);
    let _ = std::fs::remove_dir_all(&dir);
}

/// The wire: the MCP server reaches the host over its pipe with a token.
#[test]
fn a_client_calls_tools_through_the_host_pipe() {
    let (dir, mut shared) = fresh("pipe");
    shared
        .set_confirm_wait(std::time::Duration::from_millis(200))
        .unwrap_or_else(|e| panic!("{e:?}"));
    let shared = Arc::new(Mutex::new(shared));
    let server = serve(&shared, &dir, Box::new(|| {})).unwrap_or_else(|e| panic!("{e:?}"));
    let attached = Attached::open(&dir).unwrap_or_else(|e| panic!("{e:?}"));
    let started = std::time::Instant::now();
    let out = ok(attached.call("get_scene_summary", &json!({})));
    assert!(out.is_object());
    let p = ok(attached.call("propose_edit", &json!({"commands": [node(1)]})));
    let id = p["proposal_id"].clone();
    let out = ok(attached.call("commit_proposal", &json!({"proposal_id": id})));
    assert_eq!(out["status"], "pending_confirmation");
    assert_eq!(
        code(attached.call("nope", &json!({}))),
        ErrorCode::BadRequest
    );
    // T-521: nobody confirms here, so the commit waits out the whole wait;
    // the 60 s default must not be the one it waits.
    let took = started.elapsed();
    assert!(took.as_secs() < 30, "the calls took {took:?}");
    drop(attached);
    drop(server);
    let _ = std::fs::remove_dir_all(&dir);
}
