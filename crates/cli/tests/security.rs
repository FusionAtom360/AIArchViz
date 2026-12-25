//! Security hardening (T-307, spec 9.6; Q-113, DEC-30): agent exports wait for
//! the user's Confirm, no tool writes outside the project folder, the T3 and
//! T4 gate, and echo text marked as untrusted.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use archviz_cli::gate::{Approvals, Purchase, Refusal};
use archviz_cli::host::{Confirmed, Shared};
use archviz_cli::tools::{TOOLS, call};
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

/// A project in `<root>/project`, so everything beside it is "outside".
fn fresh(name: &str) -> (PathBuf, PathBuf, Shared) {
    let root = std::env::temp_dir().join(format!("archviz-security-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap_or_else(|e| panic!("{e}"));
    let dir = root.join("project");
    let new = archviz_cli::NewRequest {
        name: "Shop".to_string(),
        building: "Main".to_string(),
        project_id: Some(Uuid::from_bytes([1; 16])),
        building_id: Some(Uuid::from_bytes([2; 16])),
    };
    archviz_cli::new_project(&dir, new, &mut Fixed(100)).unwrap_or_else(|e| panic!("{e:?}"));
    let project = store::open(&dir).unwrap_or_else(|e| panic!("{e:?}"));
    (root, dir, Shared::new(project, Box::new(Fixed(0))))
}

/// Every file and folder under `root` except the subtree `skip`, with the
/// files' bytes.
fn outside(root: &Path, skip: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let mut found = BTreeMap::new();
    let mut todo = vec![root.to_path_buf()];
    while let Some(at) = todo.pop() {
        for entry in std::fs::read_dir(&at).unwrap_or_else(|e| panic!("{e}")) {
            let path = entry.unwrap_or_else(|e| panic!("{e}")).path();
            if path == skip {
                continue;
            }
            if path.is_dir() {
                found.insert(path.clone(), Vec::new());
                todo.push(path);
            } else {
                found.insert(path.clone(), std::fs::read(&path).unwrap_or_default());
            }
        }
    }
    found
}

#[cfg(windows)]
fn link_folder(link: &Path, target: &Path) {
    // A junction needs no privilege.
    let out = std::process::Command::new("cmd")
        .args(["/C", "mklink", "/J"])
        .arg(link)
        .arg(target)
        .stdin(std::process::Stdio::null())
        .output()
        .unwrap_or_else(|e| panic!("{e}"));
    assert!(out.status.success(), "mklink {link:?}: {out:?}");
}

#[cfg(not(windows))]
fn link_folder(link: &Path, target: &Path) {
    std::os::unix::fs::symlink(target, link).unwrap_or_else(|e| panic!("{e}"));
}

fn ok(r: Result<Value, archviz_cli::CliError>) -> Value {
    r.unwrap_or_else(|e| panic!("{e:?}"))
}

fn uuid(v: &Value) -> Uuid {
    serde_json::from_value(v.clone()).unwrap_or_else(|e| panic!("{e}: {v}"))
}

fn node(n: u32) -> Value {
    json!({
        "id": format!("00000000-0000-4000-8000-{n:012}"),
        "idempotency_key": format!("00000000-0000-4000-9000-{n:012}"),
        "kind": "create_node",
        "args": {"position": {"at": {"x": format!("{n} in"), "y": "0"}}}
    })
}

fn commit_a_node(shared: &mut Shared, n: u32) {
    let p = ok(call(shared, "propose_edit", json!({"commands": [node(n)]})));
    let id = p["proposal_id"].clone();
    shared
        .confirm(uuid(&id))
        .unwrap_or_else(|e| panic!("{e:?}"));
    let done = ok(call(shared, "commit_proposal", json!({"proposal_id": id})));
    assert_eq!(done["status"], "committed");
}

const EXPORTS: [(&str, &str); 3] = [
    ("export_dxf", "out/plan.dxf"),
    ("export_ifc", "out/model.ifc"),
    ("export_scene_package", "out/package"),
];

#[test]
fn an_agent_export_writes_nothing_until_the_user_confirms() {
    for (tool, to) in EXPORTS {
        let (root, dir, mut shared) = fresh(tool);
        let asked = ok(call(&mut shared, tool, json!({"destination": to})));
        assert_eq!(asked["status"], "pending_confirmation", "{asked}");
        assert!(
            asked["echo"][0]["untrusted"]
                .as_str()
                .is_some_and(|t| t.contains(to)),
            "{asked}"
        );
        assert!(!dir.join("out").exists(), "{tool} wrote before Confirm");
        let id = asked["proposal_id"].clone();
        let again = ok(call(
            &mut shared,
            "commit_proposal",
            json!({"proposal_id": id}),
        ));
        assert_eq!(again["status"], "pending_confirmation", "{again}");
        assert!(!dir.join("out").exists(), "{tool}: commit is not Confirm");

        let listed = shared.pending_proposals();
        assert_eq!(listed.len(), 1);
        assert!(listed[0].export && !listed[0].confirmed && !listed[0].stale);
        assert!(listed[0].echo[0].contains(to), "{listed:?}");

        let done = shared
            .confirm(uuid(&id))
            .unwrap_or_else(|e| panic!("{e:?}"));
        assert!(matches!(done, Confirmed::Exported(_)), "{done:?}");
        assert!(dir.join(to).exists(), "{tool}");
        assert!(shared.pending_proposals().is_empty());
        let after = ok(call(
            &mut shared,
            "commit_proposal",
            json!({"proposal_id": id}),
        ));
        assert_eq!(after["status"], "exported", "{after}");
        assert_eq!(after["destination"], to);
        assert!(shared.confirm(uuid(&id)).is_err(), "written once");
        let _ = std::fs::remove_dir_all(&root);
    }
}

#[test]
fn a_discarded_or_stale_export_is_never_written() {
    let (root, dir, mut shared) = fresh("stale");
    let asked = ok(call(
        &mut shared,
        "export_dxf",
        json!({"destination": "a.dxf"}),
    ));
    let id = asked["proposal_id"].clone();
    ok(call(
        &mut shared,
        "discard_proposal",
        json!({"proposal_id": id}),
    ));
    assert!(shared.confirm(uuid(&id)).is_err());

    let asked = ok(call(
        &mut shared,
        "export_dxf",
        json!({"destination": "b.dxf"}),
    ));
    let id = uuid(&asked["proposal_id"]);
    commit_a_node(&mut shared, 1);
    assert!(
        shared
            .pending_proposals()
            .iter()
            .any(|p| p.id == id && p.stale)
    );
    let refused = shared.confirm(id).map_err(|e| e.code);
    assert_eq!(refused.err(), Some(ErrorCode::Stale));
    assert!(!dir.join("a.dxf").exists() && !dir.join("b.dxf").exists());
    let _ = std::fs::remove_dir_all(&root);
}

/// Done when: no tool can write outside the project directory.
#[test]
fn no_tool_writes_outside_the_project_folder() {
    let (root, dir, mut shared) = fresh("escape");
    shared.view = Some(ViewContext {
        frame: ViewFrame::Plan,
        selection: vec![],
        hovered: None,
    });
    commit_a_node(&mut shared, 1);
    let elsewhere = root.join("elsewhere");
    std::fs::create_dir_all(&elsewhere).unwrap_or_else(|e| panic!("{e}"));
    link_folder(&dir.join("link"), &elsewhere);
    let gone = root.join("not-there");
    std::fs::create_dir_all(&gone).unwrap_or_else(|e| panic!("{e}"));
    link_folder(&dir.join("dangling"), &gone);
    std::fs::remove_dir(&gone).unwrap_or_else(|e| panic!("{e}"));
    let before = outside(&root, &dir);

    let absolute = root.join("abs.dxf").display().to_string();
    let destinations = [
        "../x.dxf",
        "a/../../x.dxf",
        "..\\x.dxf",
        absolute.as_str(),
        "\\\\?\\C:\\x.dxf",
        "link",
        "link/x.dxf",
        "link/deeper/x.dxf",
        "dangling",
        "dangling/x.dxf",
    ];
    for (tool, _) in EXPORTS {
        for to in destinations {
            if let Ok(asked) = call(&mut shared, tool, json!({"destination": to})) {
                let _ = shared.confirm(uuid(&asked["proposal_id"]));
            }
        }
    }
    // Every other tool, with a path in every place it could be taken from.
    for row in TOOLS {
        let hostile = json!({
            "destination": "../x", "path": "../x", "proposal_id": "../x",
            "label": "../x", "cursor": 0,
        });
        let _ = call(&mut shared, row.name, hostile);
        let _ = call(&mut shared, row.name, json!({}));
    }
    assert_eq!(outside(&root, &dir), before);

    // A link put there after the request, before Confirm.
    let asked = ok(call(
        &mut shared,
        "export_dxf",
        json!({"destination": "later/x.dxf"}),
    ));
    link_folder(&dir.join("later"), &elsewhere);
    assert!(shared.confirm(uuid(&asked["proposal_id"])).is_err());
    assert_eq!(outside(&root, &dir), before);

    // Removing the links first, so cleanup does not follow them.
    for link in ["link", "dangling", "later"] {
        let _ = std::fs::remove_dir(dir.join(link));
    }
    let _ = std::fs::remove_dir_all(&root);
}

const FETCH: [&str; 4] = [
    "search_assets",
    "fetch_asset",
    "search_materials",
    "fetch_material",
];

#[test]
fn a_fetch_needs_an_allowed_and_approved_domain() {
    let (root, _, mut shared) = fresh("fetch");
    let args = json!({"domain": "example.org"});
    for name in FETCH {
        let e = call(&mut shared, name, args.clone()).map_err(|e| e.code);
        assert_eq!(e.err(), Some(ErrorCode::Blocked), "{name}");
        let e = call(&mut shared, name, json!({})).map_err(|e| e.code);
        assert_eq!(e.err(), Some(ErrorCode::Blocked), "{name} without a domain");
    }
    // The allowlist ships with the manufacturer only (Q-134).
    assert_eq!(
        shared.approvals.approve_domain("example.org"),
        Err(Refusal::DomainNotAllowed)
    );
    shared.approvals.allow("example.org");
    let e = call(&mut shared, "fetch_asset", args.clone()).map_err(|e| e.code);
    assert_eq!(e.err(), Some(ErrorCode::Blocked), "allowed is not approved");
    assert_eq!(shared.approvals.approve_domain("example.org"), Ok(()));
    // Past the gate; the tool then wants a url (T-504).
    let e = call(&mut shared, "fetch_asset", args).map_err(|e| e.code);
    assert_eq!(e.err(), Some(ErrorCode::BadRequest));
    let _ = std::fs::remove_dir_all(&root);
}

fn purchase(price_cents: u64) -> Purchase {
    Purchase {
        name: "Model".to_string(),
        price_cents,
        seller: "Seller".to_string(),
        license: "Commercial".to_string(),
        url: "https://tormach.com/store".to_string(),
    }
}

#[test]
fn a_purchase_needs_the_users_approval_and_stays_under_the_cap() {
    let mut a = Approvals::default();
    assert_eq!(a.request_purchase(purchase(1)), Err(Refusal::OverCap));
    a.set_cap_cents(1000);
    let first = a
        .request_purchase(purchase(600))
        .unwrap_or_else(|e| panic!("{e:?}"));
    let second = a
        .request_purchase(purchase(600))
        .unwrap_or_else(|e| panic!("{e:?}"));
    assert_eq!(a.check_purchase(first), Err(Refusal::PurchaseNotApproved));
    assert_eq!(a.approve_purchase(first), Ok(()));
    assert_eq!(a.check_purchase(first), Ok(()));
    // The cap counts what is approved, and approving twice counts once.
    assert_eq!(a.approve_purchase(first), Ok(()));
    assert_eq!(a.spent_cents(), 600);
    assert_eq!(a.approve_purchase(second), Err(Refusal::OverCap));
    assert_eq!(a.check_purchase(second), Err(Refusal::PurchaseNotApproved));
    assert_eq!(
        a.request_purchase(purchase(u64::MAX)),
        Err(Refusal::OverCap)
    );
    assert_eq!(a.approve_purchase(99), Err(Refusal::UnknownPurchase));
    assert_eq!(
        a.approve_domain("example.org"),
        Err(Refusal::DomainNotAllowed)
    );
}

#[test]
fn the_dispatcher_lets_a_purchase_only_be_asked_for() {
    let (root, _, mut shared) = fresh("buy");
    // A bare approval number is not a request (T-504: the tool asks).
    let e = call(&mut shared, "request_purchase", json!({"purchase_id": 0})).map_err(|e| e.code);
    assert_eq!(e.err(), Some(ErrorCode::BadRequest));
    // With the cap at 0 nothing can be asked for.
    let args = json!({
        "name": "Model", "price_cents": 100, "seller": "Seller",
        "license": "Commercial", "url": "https://tormach.com/store"
    });
    let e = call(&mut shared, "request_purchase", args.clone()).map_err(|e| e.code);
    assert_eq!(e.err(), Some(ErrorCode::Blocked), "cap 0");
    shared.approvals.set_cap_cents(100);
    let out = ok(call(&mut shared, "request_purchase", args));
    assert_eq!(out["status"], "pending_confirmation");
    let n = out["purchase_id"]
        .as_u64()
        .map(|n| n as u32)
        .unwrap_or(u32::MAX);
    // Asking approved nothing; only the user's side does.
    assert_eq!(
        shared.approvals.check_purchase(n),
        Err(Refusal::PurchaseNotApproved)
    );
    assert_eq!(shared.approvals.approve_purchase(n), Ok(()));
    assert_eq!(shared.approvals.check_purchase(n), Ok(()));
    let _ = std::fs::remove_dir_all(&root);
}

/// 9.6: echo text quotes stored names, so the agent gets it marked.
#[test]
fn every_echo_a_tool_returns_is_marked_untrusted() {
    let (root, _, mut shared) = fresh("echo");
    let marked = |v: &Value| {
        let lines = v["echo"].as_array().unwrap_or_else(|| panic!("{v}"));
        assert!(!lines.is_empty(), "{v}");
        for line in lines {
            assert!(line["untrusted"].is_string(), "{v}");
        }
    };
    let p = ok(call(
        &mut shared,
        "propose_edit",
        json!({"commands": [node(1)]}),
    ));
    marked(&p);
    let id = p["proposal_id"].clone();
    marked(&ok(call(
        &mut shared,
        "commit_proposal",
        json!({"proposal_id": id}),
    )));
    commit_a_node(&mut shared, 2);
    marked(&ok(call(&mut shared, "undo", json!({}))));
    let _ = std::fs::remove_dir_all(&root);
}
