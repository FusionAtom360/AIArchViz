//! T-384 (spec 9.8, REVIEW-3 H-4): every tool result is bounded on a
//! 500-element project, and a confirmed export is reported without its file
//! list.

use std::path::{Path, PathBuf};

use archviz_cli::host::{Confirmed, Shared};
use archviz_cli::tools::{TOOLS, call};
use archviz_cli::{ErrorCode, Host, store};
use archviz_core::{Uuid, ViewContext, ViewFrame};
use archviz_export::sha256_hex;
use serde_json::{Value, json};

/// The bound of 9.8.
const BOUND: usize = 8 * 1024;
const ITEMS: u32 = 500;
const IN: i64 = 25_400_000;

#[path = "context_budget/materials.rs"]
mod materials;

/// A page that tries to overflow a result, and a file that is a model.
struct Hostile;

impl archviz_cli::acquire::Transport for Hostile {
    fn get(
        &mut self,
        url: &str,
        _max: usize,
    ) -> Result<archviz_cli::acquire::Hop, archviz_cli::acquire::FetchError> {
        if let Some(hop) = materials::reply(url) {
            return Ok(hop);
        }
        let (content_type, body) = if url.ends_with(".step") {
            (
                "application/step",
                "ISO-10303-21;\nEND-ISO-10303-21;\n".to_string(),
            )
        } else {
            let mut html = format!("<title>{}</title>", "t".repeat(5000));
            for n in 0..300 {
                html.push_str(&format!(
                    "<a href=\"/{}{n}.step\">x</a><p>{} 12 in. {}</p>",
                    "p".repeat(250),
                    "w".repeat(400),
                    "z".repeat(400)
                ));
            }
            ("text/html", html)
        };
        Ok(archviz_cli::acquire::Hop {
            status: 200,
            location: None,
            content_type: content_type.to_string(),
            body: body.into_bytes(),
        })
    }

    fn fork(&self) -> Box<dyn archviz_cli::acquire::Transport> {
        Box::new(Hostile)
    }
}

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

fn key(n: u32) -> String {
    format!("00000000-0000-4000-9000-{n:012}")
}

/// The id of the entity command `n` creates.
fn made_by(n: u32) -> Uuid {
    let key: Uuid = serde_json::from_value(json!(key(n))).unwrap_or_else(|e| panic!("{e}"));
    Uuid::derive(key, "command", "0")
}

fn command(n: u32, kind: &str, args: Value) -> Value {
    json!({
        "id": format!("00000000-0000-4000-8000-{n:012}"),
        "idempotency_key": key(n),
        "kind": kind,
        "args": args,
    })
}

fn apply(dir: &Path, timestamp: u32, commands: Vec<Value>) {
    let args = ["apply".to_string(), dir.display().to_string()];
    let request = json!({
        "action": {"kind": "commands", "commands": commands},
        "timestamp_ms": timestamp,
        "actor": "script",
    });
    let (out, status) = archviz_cli::run(&args, &request.to_string(), &mut Fixed(0));
    assert_eq!(status, 0, "{}", &out[..out.len().min(600)]);
}

fn user(nanometers: i64) -> Value {
    json!({"value": nanometers, "source": "user_stated"})
}

fn place(n: u32, storey: Uuid, bench: Uuid, x: i64, y: i64) -> Value {
    command(
        n,
        "place_occurrence",
        json!({
            "storey": storey,
            "element_type": bench,
            "placement": {
                "kind": "floor",
                "x": user(x),
                "y": user(y),
                "rotation": 0,
                "elevation": user(0),
            },
        }),
    )
}

/// As [`place`] at x = 0, written as an agent writes it (DEC-36).
fn agent_place(n: u32, storey: Uuid, bench: Uuid, y_inches: u32) -> Value {
    command(
        n,
        "place_occurrence",
        json!({
            "storey": storey,
            "element_type": bench,
            "placement": {
                "kind": "floor",
                "position": {"at": {"x": "0 in", "y": format!("{y_inches} in")}},
                "rotation": 0,
                "elevation": {"value": "0 in", "source": "user_stated"},
            },
        }),
    )
}

/// A project with 500 occurrences in rows of 20, each overlapping its
/// neighbours by half, so there are hundreds of violations too. The last
/// commit is a single item, so that undo and redo have a short echo.
fn big_project(name: &str) -> (PathBuf, Shared) {
    let dir = std::env::temp_dir().join(format!("archviz-budget-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let new = archviz_cli::NewRequest {
        name: "Shop".to_string(),
        building: "Main".to_string(),
        project_id: Some(Uuid::from_bytes([1; 16])),
        building_id: Some(Uuid::from_bytes([2; 16])),
    };
    archviz_cli::new_project(&dir, new, &mut Fixed(100)).unwrap_or_else(|e| panic!("{e:?}"));
    apply(
        &dir,
        1,
        vec![command(
            1,
            "set_storey",
            json!({
                "storey": null,
                "name": "Ground",
                "elevation": user(0),
                "floor_to_floor": user(120 * IN),
                "default_ceiling_height": user(108 * IN),
            }),
        )],
    );
    apply(
        &dir,
        2,
        vec![command(
            2,
            "create_element_type",
            json!({
                "name": "Bench",
                "declared_dimensions": {
                    "width": 24 * IN,
                    "depth": 24 * IN,
                    "height": 30 * IN,
                    "authority": "user_stated_exact",
                },
                "source": "parametric box",
                "license": "n/a",
            }),
        )],
    );
    let (storey, bench) = (made_by(1), made_by(2));
    let mut items: Vec<Value> = (0..ITEMS - 1)
        .map(|i| {
            let x = i64::from(i % 20) * 12 * IN;
            let y = i64::from(i / 20) * 48 * IN;
            place(10 + i, storey, bench, x, y)
        })
        .collect();
    // An overlap blocks a commit until it is acknowledged.
    let overlaps: Vec<Value> = (0..ITEMS - 2)
        .filter(|i| i % 20 != 19)
        .map(|i| {
            let mut pair = [made_by(10 + i), made_by(11 + i)];
            pair.sort();
            json!({"kind": "occurrence_overlap", "entities": pair})
        })
        .collect();
    items.push(command(
        3,
        "acknowledge_violations",
        json!({"keys": overlaps, "acknowledged": true}),
    ));
    apply(&dir, 3, items);
    apply(
        &dir,
        4,
        vec![place(10 + ITEMS, storey, bench, 0, 2000 * IN)],
    );
    let project = store::open(&dir).unwrap_or_else(|e| panic!("{e:?}"));
    assert_eq!(project.history.document().occurrences.len(), ITEMS as usize);
    (dir, Shared::new(project, Box::new(Fixed(0))))
}

fn size(v: &Value) -> usize {
    v.to_string().len()
}

/// Runs a tool that must succeed, and checks its result against the bound.
fn bounded(shared: &mut Shared, name: &str, args: Value) -> Value {
    let out = call(shared, name, args).unwrap_or_else(|e| panic!("{name}: {e:?}"));
    assert!(size(&out) <= BOUND, "{name}: {} bytes", size(&out));
    out
}

/// Every page of a paged tool, each checked.
fn every_page(shared: &mut Shared, name: &str, args: Value) -> Vec<Value> {
    let mut pages = Vec::new();
    let mut args = args;
    loop {
        let page = bounded(shared, name, args.clone());
        let next = page["next"].clone();
        pages.push(page);
        if next.is_null() {
            return pages;
        }
        args["cursor"] = next;
    }
}

fn uuid(v: &Value) -> Uuid {
    serde_json::from_value(v.clone()).unwrap_or_else(|e| panic!("{e}: {v}"))
}

/// Asks for an export, confirms it as the app does, and returns what the user
/// got and what the agent is told.
fn exported(shared: &mut Shared, tool: &str, to: &str) -> (archviz_cli::ExportResult, Value) {
    let asked = bounded(shared, tool, json!({"destination": to}));
    let id = uuid(&asked["proposal_id"]);
    let full = match shared.confirm(id) {
        Ok(Confirmed::Exported(full)) => full,
        other => panic!("{tool}: {other:?}"),
    };
    let told = bounded(shared, "commit_proposal", json!({"proposal_id": id}));
    (full, told)
}

fn assert_summary(full: &archviz_cli::ExportResult, told: &Value, sha256: String, bytes: u64) {
    assert!(told.get("files").is_none(), "{told}");
    assert_eq!(told["status"], "exported");
    assert_eq!(told["destination"], full.destination.as_str());
    assert_eq!(told["file_count"], full.files.len());
    assert_eq!(told["total_bytes"], bytes);
    assert_eq!(told["sha256"], sha256.as_str());
    assert_eq!(told["provisional"], full.provisional);
    assert_eq!(told["proposed_items"], full.proposed_items);
    assert_eq!(told["notice"], json!(full.notice));
}

#[test]
fn an_export_of_500_occurrences_is_reported_without_its_file_list() {
    let (dir, mut shared) = big_project("export");

    let (full, told) = exported(&mut shared, "export_scene_package", "package");
    // The app keeps the whole list: one mesh per occurrence, scene.json and
    // the manifest.
    assert_eq!(full.files.len(), ITEMS as usize + 2);
    let on_disk: u64 = full
        .files
        .iter()
        .map(|f| {
            std::fs::metadata(dir.join("package").join(&f.path))
                .unwrap_or_else(|e| panic!("{}: {e}", f.path))
                .len()
        })
        .sum();
    let manifest = std::fs::read(dir.join("package").join("manifest.sha256"))
        .unwrap_or_else(|e| panic!("{e}"));
    assert_summary(&full, &told, sha256_hex(&manifest), on_disk);
    assert_eq!(told["format"], "scene_package");

    let (full, told) = exported(&mut shared, "export_dxf", "plan.dxf");
    let dxf = std::fs::read(dir.join("plan.dxf")).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(full.files.len(), 1);
    assert_summary(&full, &told, sha256_hex(&dxf), dxf.len() as u64);
    assert_eq!(told["format"], "dxf");
    let _ = std::fs::remove_dir_all(&dir);
}

/// 9.8: every tool of the table that has a backend, on 500 elements. A tool
/// added without a case here fails the test.
#[test]
fn every_backed_tool_stays_within_the_bound_on_500_elements() {
    let (dir, mut shared) = big_project("tools");
    let ids: Vec<Uuid> = shared
        .project
        .history
        .document()
        .occurrences
        .keys()
        .copied()
        .collect();
    shared.view = Some(ViewContext {
        frame: ViewFrame::Plan,
        selection: ids.clone(),
        hovered: None,
    });
    let (storey, bench) = (made_by(1), made_by(2));
    let mut next_command = 1000;
    let mut one_more = || {
        next_command += 1;
        let y = next_command * 48;
        json!({"commands": [agent_place(next_command, storey, bench, y)]})
    };

    for tool in TOOLS.iter().filter(|t| t.backed) {
        let name = tool.name;
        match name {
            "get_scene_summary"
            | "list_violations"
            | "required_parameters"
            | "determining_dimensions"
            | "get_view_context" => {
                every_page(&mut shared, name, json!({}));
            }
            "get_entity" => {
                every_page(&mut shared, name, json!({"id": ids[0]}));
            }
            "find_entities" => {
                let pages = every_page(&mut shared, name, json!({"kind": "occurrence"}));
                assert!(pages.len() > 1);
            }
            "resolve_reference" => {
                let pages = every_page(&mut shared, name, json!({"selected": true}));
                assert!(pages.len() > 1);
            }
            "resolve_direction" => {
                bounded(&mut shared, name, json!({"term": "right"}));
            }
            "asset_access" => {
                // More sources than a result lists, each a long domain.
                for n in 0..20 {
                    let domain = format!("{}.{}.example", "a".repeat(60), n);
                    shared
                        .allow_domain(&domain)
                        .unwrap_or_else(|e| panic!("{e:?}"));
                }
                let out = bounded(&mut shared, name, json!({}));
                assert!(out["sources_more"].as_u64().is_some_and(|n| n > 0));
            }
            "measure" => {
                bounded(
                    &mut shared,
                    name,
                    json!({"kind": "footprints", "a": ids[0], "b": ids[1]}),
                );
            }
            "propose_edit" => {
                bounded(&mut shared, name, one_more());
            }
            "get_proposal" => {
                let p = bounded(&mut shared, "propose_edit", one_more());
                every_page(&mut shared, name, json!({"proposal_id": p["proposal_id"]}));
            }
            "discard_proposal" => {
                let p = bounded(&mut shared, "propose_edit", one_more());
                bounded(&mut shared, name, json!({"proposal_id": p["proposal_id"]}));
            }
            "commit_proposal" => {
                let p = bounded(&mut shared, "propose_edit", one_more());
                let args = json!({"proposal_id": p["proposal_id"]});
                let waiting = bounded(&mut shared, name, args.clone());
                assert_eq!(waiting["status"], "pending_confirmation");
                shared
                    .confirm(uuid(&p["proposal_id"]))
                    .unwrap_or_else(|e| panic!("{e:?}"));
                assert_eq!(bounded(&mut shared, name, args)["status"], "committed");
                // The export branch has its own result.
                exported(&mut shared, "export_scene_package", "committed");
            }
            "undo" => {
                bounded(&mut shared, name, json!({}));
            }
            "redo" => {
                let u = bounded(&mut shared, "undo", json!({}));
                let id = uuid(&u["proposal_id"]);
                shared.confirm(id).unwrap_or_else(|e| panic!("{e:?}"));
                bounded(&mut shared, "commit_proposal", json!({"proposal_id": id}));
                bounded(&mut shared, name, json!({}));
            }
            "apply_operator" => {
                let first = bounded(&mut shared, "list_violations", json!({}));
                let item = &first["items"][0];
                let mut entities: Vec<Uuid> = item["entities"]
                    .as_array()
                    .unwrap_or_else(|| panic!("{item}"))
                    .iter()
                    .map(|e| uuid(&e["id"]))
                    .collect();
                entities.sort();
                bounded(
                    &mut shared,
                    name,
                    json!({
                        "operator": "clearance_resolve",
                        "movable": [entities[1]],
                        "axis": "y",
                        "violations": [{"kind": item["kind"], "entities": entities}],
                    }),
                );
            }
            "export_dxf" => {
                exported(&mut shared, name, "out/plan.dxf");
            }
            "export_scene_package" => {
                exported(&mut shared, name, "out/package");
            }
            "search_assets" => {
                // A hostile page: hundreds of long links and long lines.
                shared.transport = Box::new(Hostile);
                shared
                    .approve_domain("tormach.com")
                    .unwrap_or_else(|e| panic!("{e:?}"));
                let out = bounded(
                    &mut shared,
                    name,
                    json!({"domain": "tormach.com", "query": "q".repeat(200)}),
                );
                assert_eq!(out["candidates"].as_array().map(Vec::len), Some(10));
            }
            "fetch_asset" => {
                let out = bounded(
                    &mut shared,
                    name,
                    json!({"domain": "tormach.com", "url": "https://tormach.com/a.step"}),
                );
                assert_eq!(out["status"], "pending_confirmation");
            }
            "search_materials" => materials::search(&mut shared, name),
            "fetch_material" => materials::fetch(&mut shared, name),
            "request_purchase" => {
                shared
                    .set_cap_cents(u64::MAX)
                    .unwrap_or_else(|e| panic!("{e:?}"));
                let long = "x".repeat(200);
                let out = bounded(
                    &mut shared,
                    name,
                    json!({"name": long, "price_cents": 1, "seller": long, "license": long,
                           "url": "https://tormach.com/s"}),
                );
                assert_eq!(out["status"], "pending_confirmation");
            }
            _ => panic!("no bound case for the tool {name}"),
        }
    }

    // A refusal is a result too.
    let error = call(
        &mut shared,
        "get_entity",
        json!({"label": "n".repeat(100_000)}),
    );
    match error {
        Err(e) => {
            assert!(e.message.len() <= BOUND, "{} bytes", e.message.len());
            assert_eq!(e.code, ErrorCode::NotFound);
        }
        Ok(v) => panic!("{v}"),
    }
    let _ = std::fs::remove_dir_all(&dir);
}
