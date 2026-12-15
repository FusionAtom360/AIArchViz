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

pub(crate) fn id(kind: u8, n: u8) -> String {
    uid(kind, n).to_string()
}

/// New entity ids of the base history's setup commands.
fn made(n: u8, ordinal: u32) -> Uuid {
    Uuid::derive(uid(250, n), "command", &ordinal.to_string())
}

pub(crate) fn command(n: u8, kind: &str, args: Value) -> Command {
    let wire = json!({
        "id": uid(251, n),
        "idempotency_key": uid(250, n),
        "kind": kind,
        "args": args,
    });
    serde_json::from_value(wire.clone()).unwrap_or_else(|e| panic!("{kind}: {e}: {wire}"))
}

fn commit_one(history: &mut History, c: Command) {
    let action = ProposedAction::Commands { commands: vec![c] };
    let p = propose(history, &action).unwrap_or_else(|e| panic!("{e}"));
    commit(history, &p, 0, "test").unwrap_or_else(|e| panic!("{e}: {:?}", p.violations));
}

/// The L-room with a wall-mounted item (made(1, 0)) and an underlay
/// (made(2, 0)), and a material the layers name.
pub(crate) fn base(mut doc: Document) -> History {
    doc.materials.insert(
        uid(6, 0),
        Material {
            name: "Stud".into(),
            asset: None,
            tile_size: None,
            fidelity: archviz_core::Fidelity::Proxy,
            proxy: Default::default(),
            properties: Properties::new(),
        },
    );
    let mut history = History::new(doc);
    let sourced = |v: i64| json!({ "source": "derived", "value": v });
    commit_one(
        &mut history,
        command(
            1,
            "place_occurrence",
            json!({
                "storey": id(8, 0),
                "element_type": id(13, 0),
                "placement": {
                    "kind": "wall_mounted", "wall": id(2, 4), "side": "left",
                    "reference": { "kind": "node", "node": id(1, 4) },
                    "offset": sourced(24 * IN), "elevation": sourced(0),
                },
            }),
        ),
    );
    let pixel = |x: i64| json!({ "x": x, "y": 0 });
    commit_one(
        &mut history,
        command(
            2,
            "create_underlay",
            json!({
                "name": "Plan",
                "storey": id(8, 0),
                "image": format!("sha256:{}", "ab".repeat(32)),
                "calibration": {
                    "pixel_a": pixel(0), "pixel_b": pixel(100), "distance": user(100 * IN),
                },
                "origin": { "x": 0, "y": 0 },
                "heading": "pos_x",
            }),
        ),
    );
    history
}

/// Every command kind that takes a length or coordinate, with every such
/// argument marked.
fn templates() -> Vec<(&'static str, Value)> {
    let s = || json!({ "source": "derived", "value": L });
    let point = || json!({ "x": L, "y": L });
    let pixels = || json!({ "x": P, "y": P });
    let known = || json!({ "pixel_a": pixels(), "pixel_b": pixels(), "distance": s() });
    let node = |n| json!({ "kind": "node", "node": id(1, n) });
    let layers = || json!([{ "material": id(6, 0), "thickness": s(), "core": true }]);
    let rectangle =
        || json!({ "kind": "explicit", "points": [point(), point(), point(), point()] });
    let overhang = || json!({ "pos_x": s(), "neg_x": s(), "pos_y": s(), "neg_y": s() });
    let clearance = || json!({ "front": s(), "back": s(), "left": s(), "right": s() });
    let delta = || json!({ "kind": "delta", "delta": L });
    let target = || json!({ "kind": "target", "target": L });
    let storey = id(8, 0);
    let wall = id(2, 0);
    let wall_item = made(1, 0).to_string();
    let underlay = made(2, 0).to_string();
    let opening = id(10, 0);
    let floor_item = id(14, 0);
    let set = |target: Value| json!({ "target": target, "value": L });
    let constraint = |kind: Value| json!({ "kind": kind, "source": "derived" });
    let place = |placement: Value| {
        json!({
            "storey": storey, "element_type": id(13, 0),
            "placement": placement, "clearance": clearance(),
        })
    };
    let create_wall = |a: u8, b: u8| {
        json!({
            "storey": storey, "node_a": id(1, a), "node_b": id(1, b),
            "direction": "pos_x", "function": "new",
            "layers": layers(), "left_extent": s(), "base_offset": s(),
            "top": { "kind": "height", "height": s() },
        })
    };
    vec![
        ("create_node", point()),
        ("create_wall", create_wall(3, 1)),
        (
            "split_wall",
            json!({ "wall": wall, "from": "node_a", "offset": L }),
        ),
        (
            "set_wall_layers",
            json!({ "wall": wall, "layers": layers(), "left_extent": s() }),
        ),
        (
            "move_wall",
            json!({
                "wall": wall, "reference": { "kind": "wall_center", "wall": wall },
                "motion": delta(), "edit": null, "absorb": [],
            }),
        ),
        (
            "move_wall",
            json!({
                "wall": wall, "reference": { "kind": "wall_center", "wall": wall },
                "motion": target(), "edit": null, "absorb": [],
            }),
        ),
        (
            "move_opening",
            json!({ "opening": opening, "motion": delta(), "edit": null, "absorb": [] }),
        ),
        (
            "move_opening",
            json!({ "opening": opening, "motion": target(), "edit": null, "absorb": [] }),
        ),
        (
            "move_occurrence",
            json!({
                "occurrence": floor_item, "axis": "x",
                "motion": delta(), "edit": null, "absorb": [],
            }),
        ),
        (
            "move_occurrence",
            json!({
                "occurrence": floor_item, "axis": "y",
                "motion": target(), "edit": null, "absorb": [],
            }),
        ),
        (
            "create_opening",
            json!({
                "kind": "window", "host": id(2, 2), "reference": node(2), "anchor": "start",
                "offset": s(), "width": s(), "height": s(), "sill": s(),
            }),
        ),
        (
            "place_occurrence",
            place(json!({ "kind": "floor", "x": s(), "y": s(), "rotation": 1, "elevation": s() })),
        ),
        (
            "place_occurrence",
            place(json!({
                "kind": "wall_mounted", "wall": wall, "side": "right",
                "reference": node(0), "offset": s(), "elevation": s(),
            })),
        ),
        (
            "place_occurrence",
            place(json!({ "kind": "ceiling_mounted", "x": s(), "y": s() })),
        ),
        (
            "add_constraint",
            constraint(json!({
                "kind": "distance", "a": node(0), "b": node(1), "axis": "x",
                "value": L, "tolerance": L,
            })),
        ),
        (
            "add_constraint",
            constraint(json!({ "kind": "fixed", "reference": node(2), "axis": "x", "value": L })),
        ),
        (
            "add_constraint",
            constraint(json!({
                "kind": "min_clearance", "object": floor_item, "other": wall_item, "value": L,
            })),
        ),
        (
            "set_constraint_value",
            set(json!({ "kind": "constraint", "constraint": id(3, 0) })),
        ),
        (
            "set_constraint_value",
            set(json!({ "kind": "opening_offset", "opening": opening })),
        ),
        (
            "set_constraint_value",
            set(json!({ "kind": "occurrence_offset", "occurrence": wall_item })),
        ),
        (
            "set_constraint_value",
            set(json!({ "kind": "node_coordinate", "node": id(1, 3), "axis": "y" })),
        ),
        (
            "set_constraint_value",
            set(json!({ "kind": "occurrence_coordinate", "occurrence": floor_item, "axis": "x" })),
        ),
        (
            "set_storey",
            json!({
                "storey": storey, "name": "Ground", "elevation": s(),
                "floor_to_floor": s(), "default_ceiling_height": s(),
            }),
        ),
        (
            "create_datum",
            json!({ "name": "P", "geometry": { "kind": "point", "x": L, "y": L } }),
        ),
        (
            "create_datum",
            json!({ "name": "X", "geometry": { "kind": "x_line", "x": L } }),
        ),
        (
            "create_datum",
            json!({ "name": "Y", "geometry": { "kind": "y_line", "y": L } }),
        ),
        (
            "create_material",
            json!({
                "name": "Tile",
                "tile_size": { "width": L, "height": L, "authority": "manufacturer_spec" },
                "properties": { "gauge": { "length": L } }
            }),
        ),
        (
            "create_space",
            json!({ "storey": storey, "name": "Two", "seed": point() }),
        ),
        (
            "create_slab",
            json!({ "storey": storey, "boundary": rectangle(), "thickness": s(), "elevation": s() }),
        ),
        (
            "create_ceiling",
            json!({ "storey": storey, "boundary": rectangle(), "thickness": s(), "elevation": s() }),
        ),
        (
            "create_roof",
            json!({
                "storey": storey, "footprint": rectangle(), "slope_direction": "neg_y",
                "high_edge_height": s(), "low_edge_height": s(),
                "overhang": overhang(), "thickness": s(), "fascia_depth": s(),
            }),
        ),
        (
            "create_roof",
            json!({
                "storey": storey, "footprint": rectangle(), "slope_direction": "pos_x",
                "low_edge_height": s(),
                "pitch": { "source": "derived", "value": { "rise": U, "run": U } },
                "overhang": overhang(),
            }),
        ),
        (
            "create_element_type",
            json!({
                "name": "Box",
                "declared_dimensions": {
                    "width": L, "depth": L, "height": L, "authority": "proposed_default",
                },
                "properties": { "reach": { "length": L } },
                "source": "test", "license": "n/a",
            }),
        ),
        (
            "create_underlay",
            json!({
                "name": "Two", "storey": storey,
                "image": format!("sha256:{}", "cd".repeat(32)),
                "calibration": known(), "origin": point(), "heading": "pos_y",
                "check": known(),
            }),
        ),
        (
            "set_underlay_calibration",
            json!({
                "underlay": underlay, "calibration": known(), "origin": point(),
                "heading": "neg_x", "check": known(),
            }),
        ),
        (
            "set_opening_size",
            json!({ "opening": opening, "width": L, "height": L, "sill": L }),
        ),
        ("set_space", json!({ "space": id(11, 0), "seed": point() })),
        (
            "set_slab",
            json!({ "slab": id(12, 0), "thickness": L, "elevation": L }),
        ),
        (
            "set_ceiling",
            json!({ "ceiling": id(15, 0), "thickness": L, "elevation": L }),
        ),
        (
            "set_wall_top",
            json!({ "wall": wall, "top": { "kind": "height", "height": s() } }),
        ),
        (
            "set_roof",
            json!({
                "roof": id(16, 0), "high_edge_height": L, "low_edge_height": L,
                "overhang": L, "thickness": L, "fascia_depth": L,
            }),
        ),
    ]
}

/// `template` with each marker replaced by the next value of its kind, and
/// the JSON pointers of the limited arguments filled beyond the limit.
fn fill(template: &Value, values: &[i64], pitches: &[u32]) -> (Value, Vec<String>) {
    fn walk(
        v: &mut Value,
        at: String,
        values: &mut std::iter::Cycle<std::slice::Iter<'_, i64>>,
        pitches: &mut std::iter::Cycle<std::slice::Iter<'_, u32>>,
        beyond: &mut Vec<String>,
    ) {
        match v {
            Value::String(s) if s == L || s == P => {
                let limited = s == L;
                let x = *values.next().unwrap_or(&0);
                if limited && x.unsigned_abs() > MAX.unsigned_abs() {
                    beyond.push(at);
                }
                *v = json!(x);
            }
            Value::String(s) if s == U => *v = json!(pitches.next().unwrap_or(&1)),
            Value::Object(map) => {
                for (k, x) in map {
                    walk(x, format!("{at}/{k}"), values, pitches, beyond);
                }
            }
            Value::Array(items) => {
                for (i, x) in items.iter_mut().enumerate() {
                    walk(x, format!("{at}/{i}"), values, pitches, beyond);
                }
            }
            _ => {}
        }
    }
    let mut args = template.clone();
    let mut beyond = Vec::new();
    walk(
        &mut args,
        "/args".into(),
        &mut values.iter().cycle(),
        &mut pitches.iter().cycle(),
        &mut beyond,
    );
    (args, beyond)
}

/// Runs every export and read of `doc`. Errors are fine; panics are not.
fn exercise(history: &History) {
    let doc = history.document();
    let _ = write_dxf(doc);
    let _ = write_glb(doc);
    let _ = write_ifc(doc);
    let _ = write_scene_package(doc);
    let _ = solids(doc);
    let _ = scene(doc);
    let _ = validate(doc, MIN_JAMB_DISTANCE);
    let _ = get_scene_summary(doc, None);
    let _ = list_violations(doc, None);
    let _ = required_parameters(doc, None);
    let ids = (doc.walls.keys())
        .chain(doc.openings.keys())
        .chain(doc.slabs.keys())
        .chain(doc.spaces.keys())
        .chain(doc.roofs.keys())
        .chain(doc.occurrences.keys())
        .chain(doc.constraints.keys());
    for entity in ids {
        let request = json!({ "id": entity });
        if let Ok(request) = serde_json::from_value::<EntityRequest>(request) {
            let _ = get_entity(doc, &request);
        }
    }
}

pub(crate) fn commands(c: Command) -> ProposedAction {
    ProposedAction::Commands { commands: vec![c] }
}

/// Proposes a few ordinary edits, and undo, over `history`.
fn follow_ups(history: &History) {
    let _ = propose(history, &ProposedAction::Undo);
    let wall = id(2, 1);
    for c in [
        command(60, "set_project_units", json!({ "default_unit": "inches" })),
        command(
            61,
            "move_wall",
            json!({
                "wall": wall, "reference": { "kind": "wall_center", "wall": wall },
                "motion": { "kind": "delta", "delta": 16 * IN }, "edit": null, "absorb": [],
            }),
        ),
        command(
            62,
            "move_opening",
            json!({
                "opening": id(10, 0), "motion": { "kind": "delta", "delta": IN },
                "edit": null, "absorb": [],
            }),
        ),
        command(
            63,
            "move_occurrence",
            json!({
                "occurrence": id(14, 0), "axis": "x",
                "motion": { "kind": "delta", "delta": IN }, "edit": null, "absorb": [],
            }),
        ),
        command(
            64,
            "split_wall",
            json!({ "wall": wall, "from": "node_a", "offset": 12 * IN }),
        ),
        command(
            65,
            "rotate_occurrence",
            json!({ "occurrence": id(14, 0), "turns": 1 }),
        ),
    ] {
        let _ = propose(history, &commands(c));
    }
}

/// One command with arguments filled, through every way it reaches the core.
fn probe(
    history: &History,
    kind: &str,
    args: Value,
    beyond: &[String],
) -> Result<(), TestCaseError> {
    let c = command(9, kind, args);

    // Proposing it: refused beyond the limit, and never a panic.
    let proposed = propose(history, &commands(c.clone()));
    if beyond.is_empty() {
        if let Ok(p) = &proposed
            && !p.blocked()
        {
            let mut next = history.clone();
            if commit(&mut next, p, 0, "test").is_ok() {
                exercise(&next);
                follow_ups(&next);
            }
        }
    } else {
        match &proposed {
            Err(ProposeError::Command {
                error: CommandError::InvalidArguments(text),
                ..
            }) => prop_assert!(
                beyond.iter().any(|at| text.starts_with(at.as_str())),
                "{kind}: {text} names none of {beyond:?}"
            ),
            other => prop_assert!(false, "{kind} beyond the limit gave {other:?}"),
        }
    }

    // A log written before the limit replays without the check.
    let mut old = history.clone();
    let entry = LogEntry {
        sequence: old.version() + 1,
        timestamp_ms: 0,
        actor: "test".into(),
        event: Event::Commit {
            commands: vec![c],
            demoted: Vec::new(),
            group: None,
        },
    };
    if old.apply_entry(&entry).is_ok() {
        exercise(&old);
        follow_ups(&old);
    }
    Ok(())
}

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
