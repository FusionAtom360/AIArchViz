//! T-339 (c), spec 8.2, 9.1: a second item of the same type proposed behind a
//! pending one is told a row goes in one call. A hint, not a refusal.

use std::path::PathBuf;

use archviz_cli::host::Shared;
use archviz_cli::tools::call;
use archviz_cli::{Host, store};
use archviz_core::Uuid;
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

fn fresh(name: &str) -> Shared {
    let dir: PathBuf =
        std::env::temp_dir().join(format!("archviz-rowhint-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let new = archviz_cli::NewRequest {
        name: "Shop".to_string(),
        building: "Main".to_string(),
        project_id: Some(Uuid::from_bytes([1; 16])),
        building_id: Some(Uuid::from_bytes([2; 16])),
    };
    archviz_cli::new_project(&dir, new, &mut Fixed(100)).unwrap_or_else(|e| panic!("{e:?}"));
    let project = store::open(&dir).unwrap_or_else(|e| panic!("{e:?}"));
    Shared::new(project, Box::new(Fixed(0)))
}

fn command(n: u32, kind: &str, args: Value) -> Value {
    json!({"id": format!("00000000-0000-4000-8000-{n:012}"),
        "idempotency_key": format!("00000000-0000-4000-9000-{n:012}"),
        "kind": kind, "args": args})
}

fn made_by(n: u32) -> Uuid {
    let key: Uuid = serde_json::from_value(json!(format!("00000000-0000-4000-9000-{n:012}")))
        .unwrap_or_else(|e| panic!("{e}"));
    Uuid::derive(key, "command", "0")
}

fn bench(n: u32, x: &str) -> Value {
    command(
        n,
        "place_occurrence",
        json!({"storey": made_by(1), "element_type": made_by(2),
            "placement": {"kind": "floor", "rotation": 0,
                "position": {"at": {"x": x, "y": "2 ft"}},
                "elevation": {"value": "0", "source": "user_stated"}}}),
    )
}

fn propose(s: &mut Shared, commands: Vec<Value>, after: Option<&Value>) -> Value {
    let mut args = json!({"commands": commands});
    if let Some(p) = after {
        args["after"] = p["proposal_id"].clone();
    }
    call(s, "propose_edit", args).unwrap_or_else(|e| panic!("{e:?}"))
}

#[test]
fn a_second_item_behind_a_pending_one_of_the_same_type_is_told_to_send_the_row_in_one_call() {
    let mut s = fresh("row");
    let first = propose(
        &mut s,
        vec![
            command(
                1,
                "set_storey",
                json!({"storey": null, "name": "Ground",
                "elevation": {"value": "0", "source": "user_stated"},
                "floor_to_floor": {"value": "10 ft", "source": "user_stated"},
                "default_ceiling_height": {"value": "9 ft", "source": "user_stated"}}),
            ),
            command(
                2,
                "create_element_type",
                json!({"name": "Bench",
                "declared_dimensions": {"width": "3 ft", "depth": "2 ft", "height": "3 ft",
                    "authority": "user_stated_exact"},
                "source": "the user", "license": "n/a"}),
            ),
            bench(3, "1 ft"),
        ],
        None,
    );
    assert!(first.get("hint").is_none(), "{first}");
    let second = propose(&mut s, vec![bench(4, "5 ft")], Some(&first));
    let hint = second["hint"].as_str().unwrap_or_default();
    assert!(
        hint.contains("one propose_edit call") && hint.contains("each placed from the one before"),
        "{second}"
    );
    // Only a hint: the proposal stands.
    assert!(second.get("proposal_id").is_some(), "{second}");
    // An item of another kind of edit behind a pending proposal gets none.
    let node = command(
        5,
        "create_node",
        json!({"position": {"at": {"x": "0", "y": "0"}}}),
    );
    let third = propose(&mut s, vec![node], Some(&second));
    assert!(third.get("hint").is_none(), "{third}");
}
