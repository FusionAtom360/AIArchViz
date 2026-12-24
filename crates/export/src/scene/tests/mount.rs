//! Fixtures in a room with no ceiling hang from the roof (T-608, DEC-296).

use super::*;

const ROOF: u8 = 30;
const CAN: u8 = 9;

/// `scene_doc` with no ceiling, a 6 in can at (100, 60) in and a roof over
/// 0 to 160 in that falls toward +X from `high` to `low` in.
fn doc(high: i64, low: i64) -> Document {
    let mut doc = scene_doc();
    doc.ceilings.clear();
    doc.roofs.clear();
    let p = |x: i64, y: i64| Point {
        x: len(x * IN),
        y: len(y * IN),
    };
    doc.roofs.insert(
        uid(16, ROOF),
        Roof {
            storey: uid(8, 0),
            footprint: Boundary::Explicit {
                points: vec![p(0, 0), p(160, 0), p(160, 160), p(0, 160)],
            },
            slope_direction: fixtures::proposed(Direction::PosX),
            high_edge_height: user(high * IN),
            low_edge_height: Some(user(low * IN)),
            pitch: None,
            ledger: None,
            overhang: Overhang {
                pos_x: user(0),
                neg_x: user(0),
                pos_y: user(0),
                neg_y: user(0),
            },
            thickness: user(8 * IN),
            fascia_depth: user(6 * IN),
            material_slots: Default::default(),
        },
    );
    let fixture = Fixture::can_light(len(6 * IN)).unwrap_or_else(|e| panic!("{e}"));
    let t = fixture
        .element_type("Fixture", Authority::ProposedDefault)
        .unwrap_or_else(|e| panic!("{e}"));
    doc.element_types.insert(uid(13, CAN), t);
    let mut o = doc.occurrences[&uid(14, 1)].clone();
    o.label = Label::try_from("EQ-009".to_string()).unwrap_or_else(|e| panic!("{e}"));
    o.element_type = uid(13, CAN);
    o.center = p(100, 60);
    o.placement = Placement::CeilingMounted {
        x: user(100 * IN),
        y: user(60 * IN),
        rotation: Default::default(),
    };
    o.light = Some(fixture.default_light());
    doc.occurrences.insert(uid(14, CAN), o);
    doc.variant_slots.clear();
    doc
}

fn check(doc: &Document, underside: i64, tilt: Option<Value>) {
    let scene = scene_json(&package(doc));
    let e = element(&scene, uid(14, CAN));
    let storey = doc.storeys[&uid(8, 0)].elevation.value.nanometers();
    let bottom = storey + underside - IN / 4;
    assert_eq!(e["translation"], json!([100 * IN, 60 * IN, bottom]));
    assert_eq!(e.get("tilt"), tilt.as_ref());
    let light = scene["lights"]
        .as_array()
        .and_then(|a| a.iter().find(|l| l["id"] == uid(14, CAN).to_string()))
        .unwrap_or_else(|| panic!("no light"));
    assert_eq!(light["position"], e["translation"]);
}

#[test]
fn a_fixture_hangs_from_a_flat_roof() {
    for underside in [96 * IN, 130 * IN] {
        check(&doc(underside / IN, underside / IN), underside, None);
    }
}

#[test]
fn a_fixture_lies_on_a_sloped_roof() {
    // 40 in over 160 in: at x = 100 the underside is 105 in up.
    let doc = doc(130, 90);
    let storey = doc.storeys[&uid(8, 0)].elevation.value.nanometers();
    let tilt = json!({
        "toward": "pos_x",
        "rise": 40 * IN,
        "run": 160 * IN,
        "about": [100 * IN, 60 * IN, storey + 105 * IN],
    });
    check(&doc, 105 * IN, Some(tilt));
}
