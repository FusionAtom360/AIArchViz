//! T-283: no input, however large, panics (CLAUDE.md hard rules, REVIEW-2
//! H-3). Every command with a length or coordinate argument is a template;
//! a proptest fills its arguments from the whole i64 range.

use archviz_core::query::{
    EntityRequest, get_entity, get_scene_summary, list_violations, required_parameters,
};
use archviz_core::*;
use proptest::prelude::*;
use serde_json::{Value, json};

use crate::gltf::tests::{IN, l_room, l_room_under_roof, len, uid, user};
use crate::{
    DxfError, GltfError, SceneError, scene, solids, write_dxf, write_glb, write_ifc,
    write_scene_package, write_scene_package_dir,
};

/// The largest magnitude a command may give.
const MAX: i64 = 1_000_000_000_000_000;

/// A length or coordinate argument, limited to MAX.
const L: &str = "$length";
/// A pixel coordinate: swept over i64, with its own range (Q-83).
const P: &str = "$pixel";
/// A u32 argument (roof pitch).
const U: &str = "$u32";

mod harness;
mod templates;

pub(crate) use harness::{base, command, commands, id};
use harness::{exercise, follow_ups, made, probe};
use templates::{fill, templates};

/// Any i64, weighted to where arithmetic breaks, on and off the grid.
fn extreme() -> impl Strategy<Value = i64> {
    let on_grid = |v: i64| v / GRID_NM * GRID_NM;
    let far = 15_000_000_000_i64 * 12 * IN / 2;
    prop_oneof![
        3 => any::<i64>(),
        1 => any::<i64>().prop_map(on_grid),
        1 => prop_oneof![Just(i64::MIN), Just(i64::MAX), Just(on_grid(i64::MIN)), Just(on_grid(i64::MAX))],
        1 => prop_oneof![Just(-far), Just(far), Just(-2 * far), Just(2 * far)],
        2 => prop_oneof![Just(MAX), Just(-MAX), Just(MAX + 1), Just(-MAX - 1), Just(on_grid(MAX)), Just(-on_grid(MAX))],
        1 => (-MAX..=MAX).prop_map(on_grid),
        2 => (-1000_i64..=1000).prop_map(|n| n * IN),
        1 => prop_oneof![Just(0_i64), Just(1), Just(-1), Just(100), Just(65_535)],
    ]
}

/// The values the arguments of one case take in turn: independent, all one
/// value, or the corners of a square, which a polygon needs to be valid.
fn arguments() -> impl Strategy<Value = Vec<i64>> {
    let corners = |h: i64| {
        let n = h.saturating_neg();
        vec![n, n, h, n, h, h, n, h]
    };
    prop_oneof![
        3 => proptest::collection::vec(extreme(), 1..24),
        1 => extreme().prop_map(|v| vec![v]),
        1 => extreme().prop_map(corners),
    ]
}

fn pitch() -> impl Strategy<Value = u32> {
    prop_oneof![any::<u32>(), Just(0), Just(1), Just(12), Just(u32::MAX)]
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 32, ..ProptestConfig::default() })]

    /// Done when: no value of any command's length or coordinate argument
    /// panics propose or an export, and each beyond the limit is refused.
    #[test]
    fn no_command_argument_panics(
        values in arguments(),
        pitches in proptest::collection::vec(pitch(), 1..3),
        roofed in any::<bool>(),
    ) {
        let history = base(if roofed { l_room_under_roof() } else { l_room(true) });
        for (kind, template) in templates() {
            let (args, beyond) = fill(&template, &values, &pitches);
            probe(&history, kind, args, &beyond)?;
        }
    }
}

/// Every argument, one at a time, is refused one step beyond the limit and
/// not refused for its size at the limit.
#[test]
fn each_argument_is_limited_to_a_quadrillion_nanometers() {
    let history = base(l_room(true));
    for (kind, template) in templates() {
        let (zeroed, _) = fill(&template, &[0], &[1]);
        let mut slots = Vec::new();
        markers(&template, "/args".into(), &mut slots);
        for at in slots {
            let pointer = at.strip_prefix("/args").unwrap_or(&at);
            for (value, refused) in [
                (MAX + 1, true),
                (-MAX - 1, true),
                (i64::MIN, true),
                (MAX, false),
                (-MAX, false),
            ] {
                let mut args = zeroed.clone();
                if let Some(slot) = args.pointer_mut(pointer) {
                    *slot = json!(value);
                }
                let error = propose(&history, &commands(command(9, kind, args)))
                    .err()
                    .map(|e| e.to_string())
                    .unwrap_or_default();
                let limited = error.contains("at most");
                assert_eq!(limited, refused, "{kind} {at} = {value}: {error}");
                if refused {
                    assert!(
                        error.contains(&format!("invalid arguments: {at} is ")),
                        "{kind} {at}: {error}"
                    );
                }
            }
        }
    }
}

fn markers(v: &Value, at: String, out: &mut Vec<String>) {
    match v {
        Value::String(s) if s == L => out.push(at),
        Value::Object(map) => {
            for (k, x) in map {
                markers(x, format!("{at}/{k}"), out);
            }
        }
        Value::Array(items) => {
            for (i, x) in items.iter().enumerate() {
                markers(x, format!("{at}/{i}"), out);
            }
        }
        _ => {}
    }
}

/// A rectangle of half-size `half` about the origin.
fn square(half: i64) -> Value {
    let p = |x: i64, y: i64| json!({ "x": x, "y": y });
    json!({
        "kind": "explicit",
        "points": [p(-half, -half), p(half, -half), p(half, half), p(-half, half)],
    })
}

/// REVIEW-2 H-3, first case: a rectangle at about ±i64::MAX panicked propose.
#[test]
fn a_slab_or_roof_at_the_ends_of_i64_is_refused() {
    let history = base(l_room(true));
    let slab = json!({ "storey": id(8, 0), "boundary": square(i64::MAX) });
    let roof = json!({
        "storey": id(8, 0), "footprint": square(i64::MAX),
        "slope_direction": "neg_y",
        "low_edge_height": { "source": "derived", "value": 100 * IN },
    });
    for (kind, args) in [("create_slab", slab), ("create_roof", roof)] {
        let error = propose(&history, &commands(command(9, kind, args)))
            .map(|_| ())
            .map_err(|e| e.to_string());
        assert!(
            matches!(&error, Err(e) if e.starts_with(
                "command 0: invalid arguments: /args/")),
            "{kind}: {error:?}"
        );
    }
}

/// REVIEW-2 H-3, second case: a slab of half-size 15,000,000,000 ft was
/// committed and then panicked write_dxf. It is refused now, and a log that
/// already holds it opens and fails each export with an error.
#[test]
fn a_committed_fifteen_billion_foot_slab_cannot_panic() {
    let half = 15_000_000_000_i64 * 12 * IN / 2 * 2;
    let args = json!({ "storey": id(8, 0), "boundary": square(half) });
    let c = command(9, "create_slab", args);
    let mut history = base(l_room(true));
    let refused = propose(&history, &commands(c.clone()));
    assert!(
        matches!(
            refused,
            Err(ProposeError::Command {
                error: CommandError::InvalidArguments(_),
                ..
            })
        ),
        "{refused:?}"
    );
    let entry = LogEntry {
        sequence: history.version() + 1,
        timestamp_ms: 0,
        actor: "test".into(),
        event: Event::Commit {
            commands: vec![c],
            demoted: Vec::new(),
            group: None,
        },
    };
    history
        .apply_entry(&entry)
        .unwrap_or_else(|e| panic!("{e}"));
    assert_every_export_refuses(history.document(), "/slabs/");
    exercise(&history);
    follow_ups(&history);
}

fn assert_every_export_refuses(doc: &Document, at: &str) {
    let dir = std::env::temp_dir().join("archviz-t283-never-written");
    let errors = [
        write_dxf(doc).err().map(|e: DxfError| e.to_string()),
        write_glb(doc).err().map(|e: GltfError| e.to_string()),
        solids(doc).err().map(|e| e.to_string()),
        write_scene_package(doc)
            .err()
            .map(|e: SceneError| e.to_string()),
        write_scene_package_dir(doc, &dir)
            .err()
            .map(|e| e.to_string()),
        scene(doc).err().map(|e| e.to_string()),
    ];
    for e in errors {
        let e = e.unwrap_or_else(|| panic!("an export succeeded"));
        assert!(e.contains(at) && e.contains("at most"), "{e}");
    }
    assert!(!dir.exists());
}

/// Done when: a hand-built document outside the limit makes each export
/// return an error, whichever entity holds the value.
#[test]
fn a_document_outside_the_limit_fails_each_export() {
    let mut ok = l_room(true);
    // Every material slot must resolve to a material (10.1, T-510).
    ok.materials.insert(
        uid(6, 0),
        Material {
            name: "Stud".into(),
            asset: None,
            tile_size: None,
            fidelity: archviz_core::Fidelity::Proxy,
            proxy: Default::default(),
            transparency: None,
            properties: Properties::new(),
        },
    );
    assert!(write_dxf(&ok).is_ok() && write_glb(&ok).is_ok() && write_scene_package(&ok).is_ok());

    let mut node = ok.clone();
    if let Some(n) = node.nodes.get_mut(&uid(1, 2)) {
        n.x = len(MAX + 1);
    }
    assert_every_export_refuses(&node, "/nodes/");

    let mut wall = ok.clone();
    if let Some(w) = wall.walls.get_mut(&uid(2, 0)) {
        w.base_offset = user(i64::MIN);
    }
    assert_every_export_refuses(&wall, "/walls/");

    let mut datum = ok.clone();
    if let Some(d) = datum.datums.get_mut(&uid(4, 0)) {
        d.geometry = DatumGeometry::Point {
            x: len(i64::MAX),
            y: len(i64::MIN),
        };
    }
    assert_every_export_refuses(&datum, "/datums/");
}
