//! A door or window that does not fit its style is drawn plain and listed,
//! and the exports go on (T-651).

use archviz_core::*;
use proptest::prelude::*;
use serde_json::{Value, json};

use super::*;
use crate::gltf::tests::{IN, l_room, len, uid, user};
use crate::gltf::{opening_items, write_glb};

const SCHEMA_FILE: &str = include_str!("../../../../schemas/scene.schema.json");

fn proposed<T>(value: T) -> Sourced<T> {
    Sourced {
        value,
        source: Source::Proposed,
    }
}

fn room() -> Document {
    let mut doc = l_room(true);
    doc.materials.insert(
        uid(6, 0),
        Material {
            name: "Stud".into(),
            asset: None,
            tile_size: None,
            fidelity: Fidelity::Proxy,
            proxy: Default::default(),
            transparency: None,
            properties: Default::default(),
        },
    );
    doc
}

fn of_kind(doc: &Document, kind: OpeningKind) -> Uuid {
    doc.openings
        .iter()
        .find(|(_, o)| o.kind == kind)
        .map(|(id, _)| *id)
        .unwrap_or_else(|| panic!("no {kind:?}"))
}

fn hinged() -> OpeningStyle {
    OpeningStyle::Hinged {
        hinge: proposed(HostEnd::NodeA),
        swing_to: proposed(WallSide::Left),
        swing_angle: proposed(90),
    }
}

fn barn(overlap: i64, rail_height: i64) -> OpeningStyle {
    OpeningStyle::Barn {
        slide_toward: proposed(HostEnd::NodeB),
        mount_face: proposed(WallSide::Left),
        overlap: proposed(len(overlap)),
        standoff: proposed(len(2 * IN)),
        rail_height: proposed(len(rail_height)),
        leaf_thickness: None,
    }
}

/// [`room`] with the opening of `kind` given `style` and a size.
fn styled(kind: OpeningKind, style: OpeningStyle, width: i64, height: i64) -> (Document, Uuid) {
    let mut doc = room();
    let id = of_kind(&doc, kind);
    let o = doc.openings.get_mut(&id).unwrap();
    o.style = Some(style);
    o.width = user(width);
    o.height = user(height);
    (doc, id)
}

/// The four openings of REVIEW-5 H-6, with what each does not fit.
fn review_cases() -> Vec<(Document, Uuid, &'static str)> {
    let door = OpeningKind::Door;
    let case = |kind, style, w, h, why| {
        let (doc, id) = styled(kind, style, w, h);
        (doc, id, why)
    };
    let mut rail = room();
    let id = of_kind(&rail, door);
    let o = rail.openings.get_mut(&id).unwrap();
    // On the wall with room to slide, as barn_tests has it.
    o.host = uid(2, 0);
    o.start = len(100 * IN);
    o.style = Some(barn(2 * IN, IN / 16));
    vec![
        case(door, hinged(), 12 * IN, 80 * IN, "six panels"),
        case(door, hinged(), 32 * IN, 30 * IN, "six panels"),
        case(
            OpeningKind::Window,
            OpeningStyle::Slider2,
            4 * IN,
            4 * IN,
            "too narrow",
        ),
        (rail, id, "below the top of the leaf"),
    ]
}

fn plain_items(items: &Value) -> Vec<Value> {
    items
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or_default()
        .iter()
        .filter(|i| i["reason"] == "drawn_plain")
        .cloned()
        .collect()
}

fn glb_json(bytes: &[u8]) -> Value {
    let n = u32::from_le_bytes(bytes[12..16].try_into().unwrap()) as usize;
    serde_json::from_slice(&bytes[20..20 + n]).unwrap()
}

/// The package's element of `id` and its Proposed items drawn plain.
fn packaged(doc: &Document, id: Uuid) -> (Value, Vec<Value>) {
    let files = write_scene_package(doc).unwrap_or_else(|e| panic!("{e}"));
    let scene: Value = serde_json::from_slice(&files[SCENE_FILE]).unwrap();
    let schema: Value = serde_json::from_str(SCHEMA_FILE).unwrap();
    assert!(jsonschema::validator_for(&schema).unwrap().is_valid(&scene));
    let element = scene["elements"]
        .as_array()
        .and_then(|a| a.iter().find(|e| e["id"] == id.to_string()))
        .cloned()
        .unwrap_or_else(|| panic!("no element {id}"));
    assert!(files.contains_key(element["mesh"].as_str().unwrap()));
    (element, plain_items(&scene["proposed_items"]))
}

#[test]
fn an_opening_that_does_not_fit_its_style_is_drawn_plain_and_listed() {
    for (doc, id, why) in review_cases() {
        let (element, items) = packaged(&doc, id);
        // The unstyled opening's mesh: no model file, no turn.
        let mut unstyled = doc.clone();
        unstyled.openings.get_mut(&id).unwrap().style = None;
        let (plain, none) = packaged(&unstyled, id);
        assert_eq!(element["mesh"], plain["mesh"], "{why}");
        assert_eq!(element.get("rotation"), None, "{why}");
        assert_eq!(none, Vec::<Value>::new());

        assert_eq!(items.len(), 1, "{why}: {items:?}");
        assert_eq!(items[0]["entity"], json!(id));
        let label = describe_opening(&doc, id);
        assert_eq!(items[0]["label"], json!(label));
        let shown = items[0]["proposed_display"].as_str().unwrap();
        assert!(shown.starts_with("drawn plain: "), "{shown}");
        assert!(shown.contains(why), "{shown}");

        let whole = write_glb(&doc).unwrap_or_else(|e| panic!("{why}: {e}"));
        let listed = &glb_json(&whole)["extras"]["proposed_items"];
        assert_eq!(plain_items(listed), items);
        let counted = serde_json::to_value(opening_items(&doc).unwrap()).unwrap();
        assert_eq!(counted, json!(items));
    }
}

#[derive(Debug, Clone, Copy)]
enum Choice {
    Hinged,
    Garage(u32),
    Barn(i64, i64),
    Slider,
}

fn size() -> impl Strategy<Value = i64> {
    // Sixteenths of an inch, small sizes as often as ordinary ones.
    prop_oneof![1i64..200, 1i64..1900].prop_map(|n| n * (IN / 16))
}

fn choice() -> impl Strategy<Value = Choice> {
    prop_oneof![
        Just(Choice::Hinged),
        (2u32..=8).prop_map(Choice::Garage),
        (0i64..400, 0i64..400).prop_map(|(a, b)| Choice::Barn(a * (IN / 16), b * (IN / 16))),
        Just(Choice::Slider),
    ]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(96))]

    /// Whatever commits also exports, and what core reports is what the
    /// export draws plain.
    #[test]
    fn no_size_or_style_commits_and_then_fails_to_export(
        choice in choice(),
        width in size(),
        height in size(),
        sill in 0i64..600,
    ) {
        let (kind, style) = match choice {
            Choice::Hinged => (OpeningKind::Door, hinged()),
            Choice::Garage(n) => (
                OpeningKind::Door,
                OpeningStyle::Garage {
                    panel_count: proposed(n),
                    open_to: proposed(WallSide::Left),
                },
            ),
            Choice::Barn(overlap, rail) => (OpeningKind::Door, barn(overlap, rail)),
            Choice::Slider => (OpeningKind::Window, OpeningStyle::Slider2),
        };
        let (mut doc, id) = styled(kind, style, width, height);
        if kind == OpeningKind::Window {
            doc.openings.get_mut(&id).unwrap().sill = user(sill * (IN / 16));
        }
        let found = validate(&doc, MIN_JAMB_DISTANCE).unwrap();
        prop_assume!(!blocks_commit(&found));
        let reported = found
            .iter()
            .any(|v| v.key.kind == ViolationKind::OpeningStyle && v.key.entities == [id]);
        let glb = write_glb(&doc);
        prop_assert!(glb.is_ok(), "{:?}", glb.err());
        let package = write_scene_package(&doc);
        prop_assert!(package.is_ok(), "{:?}", package.err());
        let scene: Value = serde_json::from_slice(&package.unwrap()[SCENE_FILE]).unwrap();
        let listed = plain_items(&scene["proposed_items"]);
        prop_assert_eq!(listed.len(), usize::from(reported));
    }
}
