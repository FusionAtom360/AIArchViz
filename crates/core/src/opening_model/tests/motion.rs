//! A door model split into its fixed parts and moving leaves (T-626).

use serde_json::json;

use super::*;
use crate::defaults::doors::*;
use crate::document::WallSide;

const WALL: i64 = 4 * IN + IN / 2;

fn style(value: serde_json::Value) -> OpeningStyle {
    serde_json::from_value(value).unwrap()
}

fn hinged(hinge: &str, swing_to: &str, angle: u32) -> OpeningStyle {
    let v = |value: serde_json::Value| json!({"value": value, "source": "proposed"});
    style(json!({"kind": "hinged", "hinge": v(json!(hinge)),
        "swing_to": v(json!(swing_to)), "swing_angle": v(json!(angle))}))
}

fn barn(slide_toward: &str) -> OpeningStyle {
    let v = |value: serde_json::Value| json!({"value": value, "source": "proposed"});
    style(
        json!({"kind": "barn", "slide_toward": v(json!(slide_toward)),
        "mount_face": v(json!("left")), "overlap": v(json!(2 * IN)),
        "standoff": v(json!(IN / 2)), "rail_height": v(json!(6 * IN))}),
    )
}

fn garage(open_to: &str) -> OpeningStyle {
    let v = |value: serde_json::Value| json!({"value": value, "source": "proposed"});
    style(json!({"kind": "garage", "panel_count": v(json!(4)), "open_to": v(json!(open_to))}))
}

/// The style's model at `width` by `height` (a barn door without its rail,
/// which needs no wall around it) and its parts.
fn split(style: &OpeningStyle, width: i64, height: i64) -> (OpeningModel, Option<OpeningParts>) {
    let document = document();
    let input = OpeningInput {
        document: &document,
        id: Uuid::from_bytes([3; 16]),
        width: len(width),
        height: len(height),
        sill: len(0),
        wall_thickness: len(WALL),
        style,
    };
    let model = match style {
        OpeningStyle::Barn { .. } => barn_without_rail(&input).unwrap(),
        _ => opening_model(OPENING_GENERATORS, &input).unwrap().unwrap(),
    };
    let parts = opening_parts(&input, &model);
    (model, parts)
}

fn count(models: &[&OpeningModel], name: &str) -> usize {
    models
        .iter()
        .flat_map(|m| &m.slots)
        .filter(|s| s.name == name)
        .map(|s| s.solids.len())
        .sum()
}

/// Every solid of `model` is in exactly one part.
fn assert_complete(model: &OpeningModel, parts: &OpeningParts) {
    let mut all: Vec<&OpeningModel> = parts.leaves.iter().map(|l| &l.model).collect();
    all.push(&parts.fixed);
    for name in model.slot_names() {
        assert_eq!(count(&all, name), count(&[model], name), "{name}");
    }
    assert!(
        all.iter()
            .all(|m| m.slots.iter().all(|s| !s.solids.is_empty()))
    );
}

#[test]
fn a_hinged_leaf_and_levers_swing_and_the_knuckles_and_frame_stay() {
    let (model, parts) = split(&hinged("node_a", "left", 90), 36 * IN, 80 * IN);
    let parts = parts.unwrap();
    assert_complete(&model, &parts);
    assert_eq!(parts.fixed.slot_names(), ["frame", "hardware"]);
    assert_eq!(count(&[&parts.fixed], "hardware"), 3);
    let [leaf] = parts.leaves.as_slice() else {
        panic!("one leaf");
    };
    assert_eq!(leaf.model.slot_names(), ["leaf", "hardware"]);
    // The box is the leaf itself, flush with the face it swings toward.
    let gap = LEAF_GAP.nanometers();
    let jamb = DOOR_JAMB_THICKNESS.nanometers();
    assert_eq!(leaf.min[0].nanometers(), -18 * IN + jamb + gap);
    assert_eq!(leaf.max[1].nanometers(), WALL - WALL / 2);
}

#[test]
fn the_swing_turns_about_the_knuckles_toward_the_swing_face() {
    // Counterclockwise seen from above, the wall running along local +x.
    for (hinge, face, sign) in [
        ("node_a", "left", 1),
        ("node_a", "right", -1),
        ("node_b", "left", -1),
        ("node_b", "right", 1),
    ] {
        let (_, parts) = split(&hinged(hinge, face, 110), 36 * IN, 80 * IN);
        let OpeningMotion::Swing { pivot, degrees } = parts.unwrap().motion else {
            panic!("a swing");
        };
        assert_eq!(degrees, sign * 110, "{hinge} {face}");
        assert_eq!(pivot[0].nanometers() < 0, hinge == "node_a");
        assert_eq!(pivot[1].nanometers() > 0, face == "left");
        // Out from the wall face, in the middle of the knuckle.
        assert!(pivot[1].nanometers().abs() >= WALL / 2);
    }
}

#[test]
fn a_barn_leaf_slides_its_width_and_one_overlap() {
    for (toward, sign) in [("node_a", -1), ("node_b", 1)] {
        let (model, parts) = split(&barn(toward), 36 * IN, 80 * IN);
        let parts = parts.unwrap();
        assert_complete(&model, &parts);
        assert_eq!(parts.leaves.len(), 1);
        assert_eq!(parts.fixed.slots.len(), 0);
        let OpeningMotion::Slide { by } = parts.motion else {
            panic!("a slide");
        };
        // The slid leaf starts at the slide-side jamb (DEC-62).
        assert_eq!(by.nanometers(), sign * (36 * IN + 2 * IN));
    }
}

#[test]
fn a_garage_door_moves_each_panel_and_leaves_its_tracks() {
    for (open_to, side) in [("left", WallSide::Left), ("right", WallSide::Right)] {
        let (model, parts) = split(&garage(open_to), 108 * IN, 84 * IN);
        let parts = parts.unwrap();
        assert_complete(&model, &parts);
        assert_eq!(parts.fixed.slot_names(), ["track", "hardware"]);
        assert_eq!(parts.leaves.len(), 4);
        assert_eq!(
            parts.leaves[0].model.slot_names(),
            ["panel", "track", "hardware"]
        );
        assert!(parts.leaves.windows(2).all(|w| w[0].max[2] <= w[1].min[2]));
        assert_eq!(parts.leaves[3].max[2].nanometers(), 84 * IN);
        let OpeningMotion::Overhead {
            toward,
            top,
            radius,
        } = parts.motion
        else {
            panic!("overhead");
        };
        assert_eq!((toward, top.nanometers()), (side, 84 * IN));
        assert_eq!(radius.nanometers(), 12 * IN);
    }
}

#[test]
fn a_window_has_no_leaves() {
    let (_, parts) = split(&OpeningStyle::Slider2, 36 * IN, 48 * IN);
    assert_eq!(parts, None);
}
