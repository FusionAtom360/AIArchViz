//! The catalog light fixtures in the Scene Package (T-560).

use super::*;

const CAN: u8 = 7;
const STRIP: u8 = 8;

/// `scene_doc` with a 6 in can and a hung 2-tube 4 ft strip turned a quarter,
/// both on the ceiling with their catalog lights.
fn doc() -> Document {
    let mut doc = scene_doc();
    let fixtures = [
        (CAN, Fixture::can_light(len(6 * IN)), 0, 100 * IN),
        (
            STRIP,
            Fixture::fluorescent(2, len(48 * IN), len(12 * IN)),
            1,
            150 * IN,
        ),
    ];
    for (n, fixture, turns, x) in fixtures {
        let fixture = fixture.unwrap_or_else(|e| panic!("{e}"));
        let t = fixture
            .element_type("Fixture", Authority::ProposedDefault)
            .unwrap_or_else(|e| panic!("{e}"));
        doc.element_types.insert(uid(13, n), t);
        let mut o = doc.occurrences[&uid(14, 1)].clone();
        o.label = Label::try_from(format!("EQ-00{n}")).unwrap_or_else(|e| panic!("{e}"));
        o.element_type = uid(13, n);
        o.placement = Placement::CeilingMounted {
            x: user(x),
            y: user(60 * IN),
            rotation: QuarterTurns::new(turns).unwrap_or_else(|| unreachable!()),
        };
        o.center = Point {
            x: len(x),
            y: len(60 * IN),
        };
        o.light = Some(fixture.default_light());
        doc.occurrences.insert(uid(14, n), o);
    }
    doc
}

fn light(scene: &Value, id: Uuid) -> &Value {
    scene["lights"]
        .as_array()
        .and_then(|a| a.iter().find(|l| l["id"] == id.to_string()))
        .unwrap_or_else(|| panic!("no light {id}"))
}

#[test]
fn the_light_sits_on_the_face_and_the_fixture_casts_no_shadow() {
    let scene = scene_json(&package(&doc()));
    // The ceiling is 108 in up; the can is 1/4 in deep, the strip 12 in of
    // stem and 2 1/2 in of body.
    for (n, x, bottom) in [
        (CAN, 100 * IN, 108 * IN - IN / 4),
        (STRIP, 150 * IN, 108 * IN - 12 * IN - IN * 5 / 2),
    ] {
        let e = element(&scene, uid(14, n));
        assert_eq!(e["casts_shadow"], json!(false));
        assert_eq!(e["translation"], json!([x, 60 * IN, bottom]));
        assert_eq!(
            light(&scene, uid(14, n))["position"],
            json!([x, 60 * IN, bottom])
        );
    }
    // Nothing else is marked.
    assert!(element(&scene, uid(14, 1)).get("casts_shadow").is_none());
}

#[test]
fn lights_carry_their_cone_or_size() {
    let scene = scene_json(&package(&doc()));
    let can = light(&scene, uid(14, CAN));
    assert_eq!(can["kind"], "spot");
    assert_eq!(can["lumens"], 800);
    assert_eq!(can["kelvin"], 3000);
    assert_eq!(can["cone_degrees"], 90);
    assert!(can.get("size").is_none());
    let strip = light(&scene, uid(14, STRIP));
    assert_eq!(strip["kind"], "rect");
    assert_eq!(strip["lumens"], 5000);
    assert_eq!(strip["kelvin"], 4000);
    assert!(strip.get("cone_degrees").is_none());
    // Turned a quarter, the tubes run along world Y.
    assert_eq!(strip["size"], json!([3 * IN, 47 * IN]));
    // The spot with no cone of its own says nothing new.
    let old = light(&scene, uid(14, 1));
    assert!(old.get("cone_degrees").is_none() && old.get("size").is_none());
}

#[test]
fn fixtures_are_drawn_from_their_stored_models() {
    let files = package(&doc());
    let scene = scene_json(&files);
    for (n, names, turns) in [
        (CAN, vec!["trim", "baffle", "lens"], 0),
        (STRIP, vec!["housing", "socket", "tube"], 1),
    ] {
        let e = element(&scene, uid(14, n));
        assert_eq!(e["rotation"], turns);
        let path = e["mesh"].as_str().unwrap_or("");
        let (json, _) = chunks(&files[path]);
        let materials: Vec<&str> = json["materials"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|m| m["name"].as_str())
            .collect();
        assert_eq!(materials, names);
    }
}

#[test]
fn fixtures_validate_and_repeat_byte_for_byte() {
    let files = package(&doc());
    assert_eq!(files, package(&doc()));
    let schema: Value = serde_json::from_str(SCHEMA_FILE).unwrap_or(Value::Null);
    let validator = jsonschema::validator_for(&schema).unwrap_or_else(|e| panic!("schema: {e}"));
    let errors: Vec<String> = validator
        .iter_errors(&scene_json(&files))
        .map(|e| e.to_string())
        .collect();
    assert!(errors.is_empty(), "{errors:?}");
}
