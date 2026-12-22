use super::*;
use crate::command::tests::{cmd, with_wall};
use crate::command::{Action, CreateOpening, SetWallLayers};
use crate::defaults::interior_wall;
use crate::document::*;
use crate::length::Length;
use crate::log::History;
use crate::proposal::{ProposedAction, commit, propose};

const IN: i64 = 25_400_000;

fn uid(n: u8) -> Uuid {
    Uuid::from_bytes([n; 16])
}

/// with_wall, but its layers and left extent are catalog defaults.
fn no_wall_thickness() -> (Document, Uuid) {
    let (mut doc, wall, _) = with_wall();
    let (layers, left) = interior_wall(uid(25), uid(30));
    if let Some(set) = doc.layer_sets.get_mut(&uid(24)) {
        set.layers = layers;
    }
    if let Some(w) = doc.walls.get_mut(&wall) {
        w.left_extent = left;
    }
    (doc, wall)
}

fn fields(r: &[RequiredParameter]) -> Vec<(String, Uuid, String)> {
    r.iter()
        .map(|p| (p.collection.clone(), p.entity, p.field.clone()))
        .collect()
}

fn user(inches_times_4: i64) -> Sourced<Length> {
    Sourced {
        value: Length::from_nanometers(inches_times_4 * IN / 4),
        source: Source::UserStated,
    }
}

/// Done when: a plan with no wall thickness yields a provisional model
/// and a prompt list, and supplying the value clears its Proposed flag.
#[test]
fn no_wall_thickness_is_provisional_until_supplied() -> Result<(), String> {
    let (doc, wall) = no_wall_thickness();
    assert!(is_provisional(&doc));
    let r = required_parameters(&doc).map_err(|e| e.to_string())?;
    let set = uid(24);
    assert_eq!(
        fields(&r),
        vec![
            ("layer_sets".into(), set, "/layers/0/thickness".into()),
            ("layer_sets".into(), set, "/layers/1/thickness".into()),
            ("layer_sets".into(), set, "/layers/2/thickness".into()),
            ("walls".into(), wall, "/left_extent".into()),
        ]
    );
    let shown: Vec<Option<String>> = r.iter().map(|p| p.proposed_display.clone()).collect();
    let s = |t: &str| Some(t.to_string());
    assert_eq!(
        shown,
        vec![
            s("0'-0 1/2\""),
            s("0'-3 1/2\""),
            s("0'-0 1/2\""),
            s("0'-2 1/4\"")
        ]
    );
    assert!(
        r.iter()
            .all(|p| p.unit == Unit::Length && p.reason == Reason::ProposedDefault)
    );
    assert_eq!(r.last().and_then(|p| p.label.clone()), s("W-001"));
    assert_eq!(
        r.first().and_then(|p| p.proposed.clone()),
        Some(Value::from(12_700_000_i64))
    );
    assert_eq!(proposed_items(&doc).map_err(|e| e.to_string())?, r);

    // The user states the wall: 1/2" + 5 1/2" + 1/2", reference 3 1/4" from the left face.
    let mut history = History::new(doc.clone());
    let layers = vec![
        Layer {
            material: uid(25),
            thickness: user(2),
            core: false,
        },
        Layer {
            material: uid(30),
            thickness: user(22),
            core: true,
        },
        Layer {
            material: uid(25),
            thickness: user(2),
            core: false,
        },
    ];
    let supply = ProposedAction::Commands {
        commands: vec![cmd(
            1,
            Action::SetWallLayers(SetWallLayers {
                wall,
                layers,
                left_extent: user(13),
            }),
        )],
    };
    let before = propose(&history, &ProposedAction::Commands { commands: vec![] })
        .map_err(|e| e.to_string())?;
    assert!(before.provisional);
    let p = propose(&history, &supply).map_err(|e| e.to_string())?;
    assert!(!p.provisional);
    commit(&mut history, &p, 1_000, "user").map_err(|e| e.to_string())?;
    assert_eq!(
        required_parameters(history.document()).map_err(|e| e.to_string())?,
        vec![]
    );
    assert!(!is_provisional(history.document()));
    Ok(())
}

#[test]
fn parameters_come_in_dependency_order() -> Result<(), String> {
    let (mut doc, wall) = no_wall_thickness();
    let (storey, a) = (uid(23), uid(20));
    if let Some(st) = doc.storeys.get_mut(&storey) {
        st.default_ceiling_height.source = Source::Proposed;
    }
    let door = cmd(
        5,
        Action::CreateOpening(CreateOpening {
            kind: OpeningKind::Door,
            host: wall,
            reference: Reference::Node { node: a },
            anchor: OpeningEdge::Start,
            offset: user(16 * 4 * 3),
            width: None,
            height: None,
            sill: None,
            centered: false,
        }),
    );
    let doc = crate::command::apply(&doc, &door).map_err(|e| e.to_string())?;
    let kinds: Vec<String> = required_parameters(&doc)
        .map_err(|e| e.to_string())?
        .into_iter()
        .map(|p| p.collection)
        .collect();
    assert_eq!(
        kinds,
        [
            "storeys",
            "layer_sets",
            "layer_sets",
            "layer_sets",
            "walls",
            "openings",
            "openings",
            "openings"
        ]
    );
    Ok(())
}

#[test]
fn units_follow_the_value() {
    assert_eq!(unit_of("/light/lumens", &Value::from(800)), Unit::Lumens);
    assert_eq!(unit_of("/light/kelvin", &Value::from(4000)), Unit::Kelvin);
    assert_eq!(
        unit_of("/pitch", &serde_json::json!({"rise": 3, "run": 12})),
        Unit::Pitch
    );
    assert_eq!(
        unit_of("/slope_direction", &Value::from("pos_y")),
        Unit::None
    );
    assert_eq!(
        unit_of("/width", &Value::from(914_400_000_i64)),
        Unit::Length
    );
}

#[test]
fn set_wall_layers_copies_a_shared_set() -> Result<(), String> {
    let (mut doc, wall) = no_wall_thickness();
    let mut other = doc.walls.get(&wall).cloned().ok_or("no wall")?;
    other.node_a = uid(20);
    let other_id = uid(41);
    doc.walls.insert(other_id, other);
    let c = cmd(
        2,
        Action::SetWallLayers(SetWallLayers {
            wall,
            layers: vec![Layer {
                material: uid(30),
                thickness: user(16),
                core: true,
            }],
            left_extent: user(8),
        }),
    );
    let after = crate::command::apply(&doc, &c).map_err(|e| e.to_string())?;
    let new_set = Uuid::derive(c.idempotency_key, "command", "0");
    assert_eq!(after.walls.get(&wall).map(|w| w.layer_set), Some(new_set));
    assert_eq!(
        after.layer_sets.get(&new_set).map(|s| s.layers.len()),
        Some(1)
    );
    // The other wall keeps the shared set, unchanged.
    assert_eq!(
        after.walls.get(&other_id).map(|w| w.layer_set),
        Some(uid(24))
    );
    assert_eq!(after.layer_sets.get(&uid(24)), doc.layer_sets.get(&uid(24)));
    // A set used by one wall only is edited in place.
    let (doc, wall) = no_wall_thickness();
    let after = crate::command::apply(&doc, &c).map_err(|e| e.to_string())?;
    assert_eq!(after.walls.get(&wall).map(|w| w.layer_set), Some(uid(24)));
    assert_eq!(
        after.layer_sets.get(&uid(24)).map(|s| s.layers.len()),
        Some(1)
    );
    Ok(())
}

/// A document with material 90 (textured iff `asset`) and `tile_size`.
fn tile_doc(asset: bool, tile_size: Option<TileSize>) -> Document {
    let (mut doc, _, _) = with_wall();
    doc.materials.insert(
        uid(90),
        Material {
            name: "Oak".into(),
            asset: asset.then(|| uid(91)),
            tile_size,
            fidelity: if asset {
                Fidelity::Library
            } else {
                Fidelity::Proxy
            },
            proxy: Default::default(),
            transparency: None,
            properties: Default::default(),
        },
    );
    doc
}

fn tile_items(doc: &Document) -> Vec<RequiredParameter> {
    required_parameters(doc)
        .unwrap_or_default()
        .into_iter()
        .filter(|p| p.collection == "materials")
        .collect()
}

/// Spec 10.2: a missing tile size is a Proposed value, confirmed by the
/// user before commit.
#[test]
fn a_textured_material_without_a_tile_size_lists_a_proposed_two_feet() {
    let items = tile_items(&tile_doc(true, None));
    assert_eq!(items.len(), 1, "{items:?}");
    let p = &items[0];
    assert_eq!((p.entity, p.field.as_str()), (uid(90), "/tile_size"));
    assert_eq!(p.reason, Reason::ProposedDefault);
    assert_eq!(p.unit, Unit::Length);
    assert_eq!(p.proposed_display.as_deref(), Some("2'-0\""));
    assert_eq!(
        p.proposed,
        Some(serde_json::json!({ "width": 24 * IN, "height": 24 * IN }))
    );
    assert!(is_provisional(&tile_doc(true, None)));
}

#[test]
fn a_proposed_tile_size_is_listed_with_its_stored_values() {
    let t = TileSize {
        width: Length::from_nanometers(48 * IN),
        height: Length::from_nanometers(8 * IN),
        authority: Authority::ProposedDefault,
    };
    let items = tile_items(&tile_doc(true, Some(t)));
    assert_eq!(items.len(), 1, "{items:?}");
    assert_eq!(
        items[0].proposed_display.as_deref(),
        Some("4'-0\" by 0'-8\"")
    );
}

#[test]
fn a_tile_size_with_any_other_authority_and_an_untextured_material_are_not_listed() {
    for authority in [
        Authority::UserStatedExact,
        Authority::ManufacturerSpec,
        Authority::CadDerived,
        Authority::MeasuredWithTolerance,
        Authority::MeshDerived,
    ] {
        let t = TileSize::square(Length::from_nanometers(24 * IN), authority);
        assert_eq!(
            tile_items(&tile_doc(true, Some(t))),
            vec![],
            "{authority:?}"
        );
    }
    assert_eq!(tile_items(&tile_doc(false, None)), vec![]);
}
