//! Every command kind with a length or coordinate, as a template.

use super::*;

/// Every command kind that takes a length or coordinate, with every such
/// argument marked.
pub(super) fn templates() -> Vec<(&'static str, Value)> {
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
        (
            "set_opening_style",
            json!({
                "opening": opening,
                "style": { "kind": "barn", "overlap": L, "standoff": L, "rail_height": L, "leaf_thickness": L },
            }),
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
pub(super) fn fill(template: &Value, values: &[i64], pitches: &[u32]) -> (Value, Vec<String>) {
    pub(super) fn walk(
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
