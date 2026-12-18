use super::*;
use serde_json::{Value, json};

const ID: &str = "01010101-0101-0101-0101-010101010101";
/// 240 in: on the grid.
const ON: i64 = 6_096_000_000;

/// Builds a command with the given value in the field under test.
type Make = Box<dyn Fn(i64) -> Action>;

fn user(v: i64) -> Value {
    json!({ "source": "user_stated", "value": v })
}

fn action(kind: &str, args: Value) -> Action {
    serde_json::from_value(json!({ "kind": kind, "args": args }))
        .unwrap_or_else(|e| panic!("{kind}: {e}"))
}

fn reference() -> Value {
    json!({ "kind": "node", "node": ID })
}

fn layers(v: Value) -> Value {
    json!([{ "material": ID, "thickness": v, "core": true }])
}

fn element_type(authority: &str, v: i64) -> Value {
    json!({
        "name": "Bench",
        "declared_dimensions": { "width": v, "depth": ON, "height": ON, "authority": authority },
        "source": "G-2",
        "license": "n/a",
    })
}

/// A create_material with `field` of its tile size set to `v`.
fn tile(field: &str, v: i64, authority: &str) -> Action {
    let mut size = json!({ "width": ON, "height": ON, "authority": authority });
    size[field] = json!(v);
    action(
        "create_material",
        json!({ "name": "Tile", "tile_size": size }),
    )
}

fn constraint(source: &str, v: i64) -> Value {
    json!({
        "kind": { "kind": "distance", "a": reference(), "b": reference(), "axis": "x", "value": v, "tolerance": null },
        "source": source,
    })
}

fn wall(field: &str, v: Value) -> Value {
    let mut args = json!({
        "storey": ID, "node_a": ID, "node_b": ID, "direction": "pos_x", "function": "new",
        "layers": layers(user(ON)), "left_extent": user(ON),
    });
    args[field] = v;
    args
}

fn roof(field: &str, v: Value) -> Value {
    let mut args = json!({
        "storey": ID,
        "footprint": { "kind": "from_space", "space": ID },
        "slope_direction": "neg_y",
    });
    args[field] = v;
    args
}

fn mv(kind: &str, motion: &str, v: i64) -> Action {
    let field = match kind {
        "move_wall" => json!({ "wall": ID, "reference": reference() }),
        "move_opening" => json!({ "opening": ID }),
        _ => json!({ "occurrence": ID, "axis": "x" }),
    };
    let mut args = field;
    args["motion"] = json!({ "kind": motion, motion: v });
    args["edit"] = Value::Null;
    args["absorb"] = json!([]);
    action(kind, args)
}

/// (pointer, command with value `v` there), one per user-stated field
/// kind of every command.
fn cases() -> Vec<(&'static str, Make)> {
    let storey = |field: &'static str| {
        move |v: i64| {
            let mut args = json!({
                "storey": null, "name": "Ground", "elevation": user(0),
                "floor_to_floor": user(ON), "default_ceiling_height": user(ON),
            });
            args[field] = user(v);
            action("set_storey", args)
        }
    };
    let opening = |field: &'static str| {
        move |v: i64| {
            let mut args = json!({
                "kind": "door", "host": ID, "reference": reference(), "anchor": "start",
                "offset": user(ON), "width": null, "height": null, "sill": null,
            });
            args[field] = user(v);
            action("create_opening", args)
        }
    };
    let occurrence = |placement: Value, clearance: Value| {
        action(
            "place_occurrence",
            json!({ "storey": ID, "element_type": ID, "placement": placement, "clearance": clearance }),
        )
    };
    let floor = |field: &'static str| {
        move |v: i64| {
            let mut p = json!({ "kind": "floor", "x": user(ON), "y": user(ON), "rotation": 0, "elevation": user(0) });
            p[field] = user(v);
            occurrence(p, Value::Null)
        }
    };
    let slab = |kind: &'static str, field: &'static str| {
        move |v: i64| {
            let mut args =
                json!({ "storey": ID, "boundary": { "kind": "from_space", "space": ID } });
            args[field] = user(v);
            action(kind, args)
        }
    };
    let roof_field =
        |field: &'static str| move |v: i64| action("create_roof", roof(field, user(v)));
    let overhang = |v: i64| {
        let o = json!({ "pos_x": user(0), "neg_x": user(0), "pos_y": user(0), "neg_y": user(v) });
        action("create_roof", roof("overhang", o))
    };
    vec![
        ("/args/elevation", Box::new(storey("elevation"))),
        ("/args/floor_to_floor", Box::new(storey("floor_to_floor"))),
        (
            "/args/default_ceiling_height",
            Box::new(storey("default_ceiling_height")),
        ),
        (
            "/args/layers/0/thickness",
            Box::new(|v| action("create_wall", wall("layers", layers(user(v))))),
        ),
        (
            "/args/left_extent",
            Box::new(|v| action("create_wall", wall("left_extent", user(v)))),
        ),
        (
            "/args/base_offset",
            Box::new(|v| action("create_wall", wall("base_offset", user(v)))),
        ),
        (
            "/args/top/height",
            Box::new(|v| {
                action(
                    "create_wall",
                    wall("top", json!({ "kind": "height", "height": user(v) })),
                )
            }),
        ),
        (
            "/args/layers/0/thickness",
            Box::new(|v| {
                action(
                    "set_wall_layers",
                    json!({ "wall": ID, "layers": layers(user(v)), "left_extent": user(ON) }),
                )
            }),
        ),
        (
            "/args/left_extent",
            Box::new(|v| {
                action(
                    "set_wall_layers",
                    json!({ "wall": ID, "layers": layers(user(ON)), "left_extent": user(v) }),
                )
            }),
        ),
        (
            "/args/motion/delta",
            Box::new(|v| mv("move_wall", "delta", v)),
        ),
        (
            "/args/motion/target",
            Box::new(|v| mv("move_wall", "target", v)),
        ),
        (
            "/args/motion/delta",
            Box::new(|v| mv("move_opening", "delta", v)),
        ),
        (
            "/args/motion/target",
            Box::new(|v| mv("move_occurrence", "target", v)),
        ),
        ("/args/offset", Box::new(opening("offset"))),
        ("/args/width", Box::new(opening("width"))),
        ("/args/height", Box::new(opening("height"))),
        ("/args/sill", Box::new(opening("sill"))),
        ("/args/placement/x", Box::new(floor("x"))),
        ("/args/placement/y", Box::new(floor("y"))),
        ("/args/placement/elevation", Box::new(floor("elevation"))),
        (
            "/args/placement/offset",
            Box::new(move |v| {
                occurrence(
                    json!({ "kind": "wall_mounted", "wall": ID, "side": "left", "reference": reference(), "offset": user(v), "elevation": user(ON) }),
                    Value::Null,
                )
            }),
        ),
        (
            "/args/placement/elevation",
            Box::new(move |v| {
                occurrence(
                    json!({ "kind": "wall_mounted", "wall": ID, "side": "left", "reference": reference(), "offset": user(ON), "elevation": user(v) }),
                    Value::Null,
                )
            }),
        ),
        (
            "/args/placement/y",
            Box::new(move |v| {
                occurrence(
                    json!({ "kind": "ceiling_mounted", "x": user(ON), "y": user(v) }),
                    Value::Null,
                )
            }),
        ),
        (
            "/args/clearance/right",
            Box::new(move |v| {
                occurrence(
                    json!({ "kind": "ceiling_mounted", "x": user(ON), "y": user(ON) }),
                    json!({ "front": user(0), "back": user(0), "left": user(0), "right": user(v) }),
                )
            }),
        ),
        (
            "/args/kind/value",
            Box::new(|v| action("add_constraint", constraint("user_stated", v))),
        ),
        (
            "/args/kind/value",
            Box::new(|v| {
                action(
                    "add_constraint",
                    json!({ "kind": { "kind": "fixed", "reference": reference(), "axis": "y", "value": v }, "source": "user_stated" }),
                )
            }),
        ),
        (
            "/args/kind/value",
            Box::new(|v| {
                action(
                    "add_constraint",
                    json!({ "kind": { "kind": "min_clearance", "object": ID, "other": ID, "value": v }, "source": "user_stated" }),
                )
            }),
        ),
        (
            "/args/value",
            Box::new(|v| {
                action(
                    "set_constraint_value",
                    json!({ "target": { "kind": "constraint", "constraint": ID }, "value": v }),
                )
            }),
        ),
        (
            "/args/value",
            Box::new(|v| {
                action(
                    "set_constraint_value",
                    json!({ "target": { "kind": "node_coordinate", "node": ID, "axis": "x" }, "value": v }),
                )
            }),
        ),
        (
            "/args/tile_size/width",
            Box::new(|v| tile("width", v, "user_stated_exact")),
        ),
        (
            "/args/tile_size/height",
            Box::new(|v| tile("height", v, "user_stated_exact")),
        ),
        (
            "/args/thickness",
            Box::new(slab("create_slab", "thickness")),
        ),
        (
            "/args/elevation",
            Box::new(slab("create_slab", "elevation")),
        ),
        (
            "/args/thickness",
            Box::new(slab("create_ceiling", "thickness")),
        ),
        (
            "/args/elevation",
            Box::new(slab("create_ceiling", "elevation")),
        ),
        (
            "/args/high_edge_height",
            Box::new(roof_field("high_edge_height")),
        ),
        (
            "/args/low_edge_height",
            Box::new(roof_field("low_edge_height")),
        ),
        ("/args/thickness", Box::new(roof_field("thickness"))),
        ("/args/fascia_depth", Box::new(roof_field("fascia_depth"))),
        ("/args/overhang/neg_y", Box::new(overhang)),
        (
            "/args/declared_dimensions/width",
            Box::new(|v| action("create_element_type", element_type("user_stated_exact", v))),
        ),
    ]
}

#[test]
fn off_grid_user_stated_values_are_rejected_with_the_nearest_grid_value() {
    for (at, make) in cases() {
        let a = make(ON + 1);
        assert_eq!(
            check_user_grid(&a),
            Err(CommandError::OffGrid {
                argument: at.to_string(),
                value: Length::from_nanometers(ON + 1),
                nearest: Length::from_nanometers(ON),
            }),
            "{} {at}",
            a.kind()
        );
        assert_eq!(check_user_grid(&make(ON)), Ok(()), "{} {at}", a.kind());
        // Negative values too (a move to the west, a signed distance).
        assert_eq!(check_user_grid(&make(-ON)), Ok(()), "{} {at}", a.kind());
        assert!(
            check_user_grid(&make(-ON - 1)).is_err(),
            "{} {at}",
            a.kind()
        );
    }
}

#[test]
fn the_message_names_the_argument_and_echoes_the_nearest_grid_value() {
    let e = check_user_grid(&action("add_constraint", constraint("user_stated", ON + 1)));
    assert_eq!(
        e.map_err(|e| e.to_string()),
        Err(
            "/args/kind/value is 6096000001 nm, finer than 1/16 in; nearest grid value is 20'-0\""
                .to_string()
        )
    );
}

#[test]
fn values_that_are_not_user_stated_are_exempt() {
    let off = ON + 1;
    let sourced = |source: &str| json!({ "source": source, "value": off });
    for source in ["measured", "derived", "imported", "proposed"] {
        assert_eq!(
            check_user_grid(&action("add_constraint", constraint(source, off))),
            Ok(()),
            "{source}"
        );
        assert_eq!(
            check_user_grid(&action("create_wall", wall("base_offset", sourced(source)))),
            Ok(()),
            "{source}"
        );
    }
    for authority in [
        "manufacturer_spec",
        "cad_derived",
        "measured_with_tolerance",
        "proposed_default",
        "mesh_derived",
    ] {
        assert_eq!(
            check_user_grid(&action("create_element_type", element_type(authority, off))),
            Ok(()),
            "{authority}"
        );
    }
    // Node positions are provisional; datums carry no source.
    assert_eq!(
        check_user_grid(&action("create_node", json!({ "x": off, "y": off }))),
        Ok(())
    );
    assert_eq!(
        check_user_grid(&action(
            "create_datum",
            json!({ "name": "A", "geometry": { "kind": "x_line", "x": off } })
        )),
        Ok(())
    );
}

#[test]
fn a_tile_size_is_on_the_grid_only_when_user_stated_exact() {
    let off = ON + 1;
    for field in ["width", "height"] {
        assert!(check_user_grid(&tile(field, off, "user_stated_exact")).is_err());
        for authority in [
            "manufacturer_spec",
            "measured_with_tolerance",
            "proposed_default",
        ] {
            assert_eq!(check_user_grid(&tile(field, off, authority)), Ok(()));
        }
    }
    // The old one-length form is a user-stated square.
    let old = action(
        "create_material",
        json!({ "name": "T", "tile_size": user(off) }),
    );
    assert!(check_user_grid(&old).is_err());
}

#[test]
fn the_first_off_grid_field_is_reported() {
    let a = action("create_wall", wall("base_offset", user(ON + 2)));
    let a = match a {
        Action::CreateWall(mut w) => {
            w.left_extent = Some(Sourced {
                value: Length::from_nanometers(ON + 1),
                source: Source::UserStated,
            });
            Action::CreateWall(w)
        }
        other => other,
    };
    assert!(matches!(
        check_user_grid(&a),
        Err(CommandError::OffGrid { argument, .. }) if argument == "/args/left_extent"
    ));
}

#[test]
fn nearest_grid_rounds_half_to_even_and_stays_in_range() {
    let g = GRID_NM;
    for (v, nearest) in [
        (1, 0),
        (g / 2, 0),
        (g / 2 + 1, g),
        (g + g / 2, 2 * g),
        (-1, 0),
        (-(g + g / 2), -2 * g),
        (i64::MAX, (i64::MAX / g) * g),
        (i64::MIN, (i64::MIN / g) * g),
    ] {
        assert_eq!(
            nearest_grid(Length::from_nanometers(v)),
            Length::from_nanometers(nearest),
            "{v}"
        );
    }
}
