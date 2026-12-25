//! A model smaller than its box (T-616): the file keeps its size, centered on
//! the floor, against the wall, or up at the ceiling.

use super::*;

const METER: f64 = 39.370_078_740_157_48;

/// The doc's two items, their type's box 60 x 40 x 50 in around the 40 x 20 x
/// 30 in model.
fn roomy(placement: Option<Placement>) -> Document {
    let mut doc = doc();
    if let Some(t) = doc.element_types.get_mut(&uid(13, 0)) {
        t.declared_dimensions.width = len(60 * IN);
        t.declared_dimensions.depth = len(40 * IN);
        t.declared_dimensions.height = len(50 * IN);
    }
    if let (Some(placement), Some(o)) = (placement, doc.occurrences.get_mut(&uid(14, 0))) {
        o.placement = placement;
    }
    doc
}

/// Lowest, highest and farthest back of the file element `id` draws, inches.
fn drawn(files: &BTreeMap<String, Vec<u8>>, id: Uuid) -> [i64; 3] {
    let e = element(&scene_json(files), id);
    let mesh = crate::read_model_mesh(&files[e["mesh"].as_str().unwrap()]).unwrap();
    let points = || mesh.iter().flat_map(|p| p.positions.iter());
    let inches = |v: f32| (f64::from(v) * METER).round() as i64;
    [
        inches(points().map(|p| p[1]).fold(f32::MAX, f32::min)),
        inches(points().map(|p| p[1]).fold(f32::MIN, f32::max)),
        // glTF z is minus the depth.
        inches(points().map(|p| -p[2]).fold(f32::MIN, f32::max)),
    ]
}

#[test]
fn a_smaller_model_on_the_floor_is_copied_as_it_is() {
    let files = package(&roomy(None));
    let (hash, bytes) = model();
    assert_eq!(files[&model_path(&hash)], bytes);
    assert_eq!(
        element(&scene_json(&files), uid(14, 0))["mesh"],
        model_path(&hash)
    );
}

#[test]
fn a_smaller_model_of_a_ceiling_item_hangs_at_the_ceiling() {
    let ceiling = Placement::CeilingMounted {
        x: user(60 * IN),
        y: user(40 * IN),
        rotation: QuarterTurns::default(),
    };
    let files = package(&roomy(Some(ceiling)));
    // 20 in of room under it, its own 30 in height, its own back.
    assert_eq!(drawn(&files, uid(14, 0)), [20, 50, 10]);
    // The floor item keeps the file as it is.
    assert_eq!(drawn(&files, uid(14, 1)), [0, 30, 10]);
}

#[test]
fn a_smaller_model_of_a_wall_item_stands_against_the_wall() {
    let doc = l_room(true);
    let wall = Placement::WallMounted {
        wall: *doc.walls.keys().next().unwrap(),
        side: WallSide::Left,
        reference: Reference::Node {
            node: *doc.nodes.keys().next().unwrap(),
        },
        offset: user(20 * IN),
        elevation: user(10 * IN),
    };
    let files = package(&roomy(Some(wall)));
    // Its back is the box's: 20 in behind the center.
    assert_eq!(drawn(&files, uid(14, 0)), [0, 30, 20]);
}

#[test]
fn a_slot_offers_the_file_the_item_is_drawn_with() {
    let ceiling = Placement::CeilingMounted {
        x: user(60 * IN),
        y: user(40 * IN),
        rotation: QuarterTurns::default(),
    };
    let mut doc = roomy(Some(ceiling));
    let mut other = box_type("Plain");
    other.declared_dimensions = doc.element_types[&uid(13, 0)].declared_dimensions.clone();
    doc.element_types.insert(uid(13, 1), other);
    doc.variant_slots.insert(
        uid(18, 0),
        VariantSlot {
            kind: VariantKind::Model,
            face: None,
            owner: uid(14, 0),
            options: vec![uid(13, 0), uid(13, 1)],
            selected: uid(13, 0),
        },
    );
    let files = package(&doc);
    let scene = scene_json(&files);
    let offered = &scene["variant_slots"][0]["models"][uid(13, 0).to_string()];
    assert_eq!(offered, &element(&scene, uid(14, 0))["mesh"]);
}
