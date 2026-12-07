//! T-286: a roof, ceiling or slab size that a command accepts must export
//! (spec 6.5, 7.7; REVIEW-2 M-2). A proptest of set_roof, set_ceiling and
//! set_slab over wide values commits what it can; every committed document
//! must give a GLB and a Scene Package.

use archviz_core::*;
use proptest::prelude::*;
use serde_json::{Value, json};

use crate::gltf::tests::{IN, l_room_under_roof};
use crate::limit_tests::{base, command, commands, id};
use crate::{write_glb, write_scene_package};

/// 1/16 in, the grid for user-stated values.
const GRID: i64 = IN / 16;
/// The largest magnitude a command may give.
const MAX: i64 = 1_000_000_000_000_000;

/// A value on the grid: small, around a building, or at the limit.
fn value() -> impl Strategy<Value = i64> {
    let top = MAX / GRID;
    prop_oneof![
        3 => (-2_000..2_000i64).prop_map(|k| k * GRID * 16),
        2 => (-top..=top).prop_map(|k| k * GRID),
        1 => Just(MAX / GRID * GRID),
        1 => Just(-(MAX / GRID * GRID)),
    ]
}

fn maybe() -> impl Strategy<Value = Value> {
    prop_oneof![1 => Just(Value::Null), 2 => value().prop_map(|v| json!(v))]
}

fn pitch() -> impl Strategy<Value = Value> {
    prop_oneof![
        2 => Just(Value::Null),
        1 => (any::<u32>(), any::<u32>()).prop_map(|(rise, run)| json!({ "rise": rise, "run": run })),
        1 => (0..24u32, 1..24u32).prop_map(|(rise, run)| json!({ "rise": rise, "run": run })),
        // Steep enough that the derived low edge passes the limit.
        2 => (0..5_000_000u32, 1..4u32).prop_map(|(rise, run)| json!({ "rise": rise, "run": run })),
    ]
}

fn edit() -> impl Strategy<Value = (&'static str, Value)> {
    prop_oneof![
        3 => pitch().prop_map(|p| (
            "set_roof",
            json!({
                "roof": id(16, 0), "high_edge_height": null, "low_edge_height": null,
                "pitch": p, "overhang": null, "thickness": null, "fascia_depth": null,
            })
        )),
        2 => (maybe(), maybe(), pitch(), maybe(), maybe(), maybe()).prop_map(|(h, l, p, o, t, f)| (
            "set_roof",
            json!({
                "roof": id(16, 0), "high_edge_height": h, "low_edge_height": l, "pitch": p,
                "overhang": o, "thickness": t, "fascia_depth": f,
            })
        )),
        1 => (maybe(), maybe()).prop_map(|(t, e)| (
            "set_ceiling",
            json!({ "ceiling": id(15, 0), "thickness": t, "elevation": e })
        )),
        1 => (maybe(), maybe()).prop_map(|(t, e)| (
            "set_slab",
            json!({ "slab": id(12, 0), "thickness": t, "elevation": e, "spaces": null })
        )),
    ]
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 64, ..ProptestConfig::default() })]

    /// Done when: every document a proptest of set_roof, set_ceiling and
    /// set_slab can commit exports.
    #[test]
    fn every_committed_roof_ceiling_and_slab_exports(
        edits in proptest::collection::vec(edit(), 1..6),
    ) {
        let mut history = base(l_room_under_roof());
        prop_assert!(write_glb(history.document()).is_ok());
        prop_assert!(write_scene_package(history.document()).is_ok());
        for (n, (kind, args)) in edits.into_iter().enumerate() {
            let c = command(100 + n as u8, kind, args);
            let Ok(p) = propose(&history, &commands(c)) else { continue };
            if p.blocked() || commit(&mut history, &p, 0, "test").is_err() {
                continue;
            }
            let doc = history.document();
            prop_assert_eq!(write_glb(doc).err().map(|e| e.to_string()), None, "{}", kind);
            prop_assert_eq!(
                write_scene_package(doc).err().map(|e| e.to_string()),
                None,
                "{}",
                kind
            );
        }
    }
}

/// A pitch that puts the derived low edge past the limit used to commit and
/// then fail every export (REVIEW-2 M-2).
#[test]
fn a_pitch_that_cannot_export_is_refused() {
    let history = base(l_room_under_roof());
    let args = json!({
        "roof": id(16, 0), "high_edge_height": null, "low_edge_height": null,
        "pitch": { "rise": 1_000_000, "run": 1 }, "overhang": null,
        "thickness": null, "fascia_depth": null,
    });
    let error = propose(&history, &commands(command(100, "set_roof", args)))
        .err()
        .map(|e| e.to_string());
    assert!(
        matches!(&error, Some(m) if m.contains("invalid arguments") && m.contains("roof")),
        "{error:?}"
    );
}
