//! T-380: a proposal says what is wrong with it, through the real tools on
//! the `names` evaluation scene (spec 8.3, 9.8; REVIEW-3 H-1).

mod common;

use archviz_cli::tools::call;
use serde_json::{Value, json};

fn ok(r: Result<Value, archviz_cli::CliError>) -> Value {
    r.unwrap_or_else(|e| panic!("{e:?}"))
}

/// T-380 Done when: the REVIEW-3 H-1 move of EQ-001 returns the violation it
/// causes.
#[test]
fn moving_eq_001_ten_feet_east_returns_the_violation() {
    let dir = common::temp("h1-move");
    let shared = common::project(&dir, "names", None);
    let mut shared = shared.lock().unwrap_or_else(|e| panic!("{e}"));
    let found = ok(call(&mut shared, "get_entity", json!({"label": "EQ-001"})));
    let occurrence = found["id"].clone();
    let out = ok(call(
        &mut shared,
        "propose_edit",
        json!({"commands": [{
            "id": "00000000-0000-4000-8000-000000000001",
            "idempotency_key": "00000000-0000-4000-9000-000000000001",
            "kind": "move_occurrence",
            "args": {
                "occurrence": occurrence,
                "axis": "x",
                "motion": {"kind": "delta", "delta": 3_048_000_000u64},
                "edit": null,
                "absorb": [],
            },
        }]}),
    ));
    assert_eq!(out["blocked"], true, "{out}");
    assert_eq!(out["violations"], 1, "{out}");
    let violation = out["details"]
        .as_array()
        .and_then(|d| d.iter().find(|i| i["type"] == "violation"))
        .unwrap_or_else(|| panic!("no violation in {out}"));
    assert_eq!(violation["acknowledged"], false);
    assert!(
        violation["entities"]
            .as_array()
            .is_some_and(|e| e.iter().any(|x| x["label"] == "EQ-001")),
        "{violation}"
    );
    // The same list is read back by the new T0 tool.
    let page = ok(call(
        &mut shared,
        "get_proposal",
        json!({"proposal_id": out["proposal_id"]}),
    ));
    assert_eq!(page["details"], out["details"]);
}
