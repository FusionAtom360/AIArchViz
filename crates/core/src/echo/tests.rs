use super::*;
use crate::canonical::to_canonical_json;
use crate::command::tests::cmd;
use crate::command::{
    CreateNode, CreateOpening, MoveOccurrence, MoveOpening, MoveWall, RemoveConstraint,
    SetProjectUnits, SetStorey, SetVariantSelection, SetWallFunction, SetWallLayers, apply,
};
use crate::create::{
    CreateCeiling, CreateDatum, CreateElementType, CreateMaterial, CreateSlab, CreateSpace,
};
use crate::document::*;
use crate::edit::tests::{EAST, IN, STOREY, center, chain, datum, uid};
use crate::import_material::ImportMaterial;
use crate::import_model::ImportModel;
use crate::room_edit::{SetCeiling, SetSlab};
use crate::set_material::SetMaterial;
use crate::underlay::{CreateUnderlay, SetUnderlayCalibration};
use crate::variant_slot::SetVariantSlot;

fn texture_set() -> Asset {
    let maps = BTreeMap::from([(
        MapKind::BaseColor,
        TextureMap {
            content_hash: ContentHash::from_digest([7; 32]),
            width_px: 4,
            height_px: 4,
            color_space: ColorSpace::Srgb,
        },
    )]);
    Asset {
        content_hash: crate::asset::texture_set_hash(&maps),
        source_url: None,
        license: "CC0 1.0".into(),
        fidelity: Fidelity::Library,
        converter_log: Vec::new(),
        license_class: LicenseClass::PublicDomainCc0,
        license_override_note: None,
        may_package: Some(true),
        provenance: Default::default(),
        kind: AssetKind::TextureSet,
        maps,
    }
}

fn model_asset() -> Asset {
    Asset {
        content_hash: ContentHash::from_digest([9; 32]),
        kind: AssetKind::Model,
        maps: BTreeMap::new(),
        ..texture_set()
    }
}

fn l(nm: i64) -> Length {
    Length::from_nanometers(nm)
}

fn user(nm: i64) -> Sourced<Length> {
    Sourced {
        value: l(nm),
        source: Source::UserStated,
    }
}

fn prop(nm: i64) -> Sourced<Length> {
    Sourced {
        value: l(nm),
        source: Source::Proposed,
    }
}

fn turns(n: u8) -> QuarterTurns {
    QuarterTurns::new(n).unwrap_or_else(|| unreachable!())
}

const STUD: Uuid = Uuid::from_bytes([6, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
const OAK: Uuid = Uuid::from_bytes([6, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1]);
const SAW: Uuid = Uuid::from_bytes([11, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1]);
const SLOT: Uuid = Uuid::from_bytes([12, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1]);
const SHOP: Uuid = Uuid::from_bytes([13, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1]);
const EVENING: Uuid = Uuid::from_bytes([21, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1]);
const DAY: Uuid = Uuid::from_bytes([21, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 2]);
const SCAN: Uuid = Uuid::from_bytes([14, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1]);
const FLOOR: Uuid = Uuid::from_bytes([15, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1]);
const ROOF: Uuid = Uuid::from_bytes([17, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1]);
const LID: Uuid = Uuid::from_bytes([16, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1]);
const SCAN_IMAGE: Uuid = Uuid::from_bytes([15, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1]);

fn scan_hash() -> ContentHash {
    ContentHash::parse(&format!("sha256:{}", "c".repeat(64))).unwrap_or_else(|| unreachable!())
}

fn pixels(a: (i64, i64), b: (i64, i64), nm: i64) -> KnownDistance {
    KnownDistance {
        pixel_a: PixelPoint { x: a.0, y: a.1 },
        pixel_b: PixelPoint { x: b.0, y: b.1 },
        distance: Sourced {
            value: l(nm),
            source: Source::Measured,
        },
    }
}
const DOOR: Uuid = Uuid::from_bytes([10, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 2]);

fn prop_value<T>(value: T) -> Sourced<T> {
    Sourced {
        value,
        source: Source::Proposed,
    }
}
const SAW_TYPE: Uuid = Uuid::from_bytes([7, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1]);

/// The 8.7 chain (west datum -120- W-001 -96- W-002 -72- W-003, a window
/// on W-003) with distinct wall labels, the layer materials, a band saw
/// EQ-001 with a material slot, and a space "Shop".
pub(crate) fn labeled_chain() -> (Document, [Uuid; 3], [Uuid; 3], Uuid) {
    let (mut doc, walls, constraints, window) = chain();
    for w in walls {
        let label = doc.labels.allocate("W");
        if let (Some(wall), Ok(label)) = (doc.walls.get_mut(&w), label) {
            wall.label = label;
        }
    }
    for (id, name) in [(STUD, "Stud"), (OAK, "Oak")] {
        doc.materials.insert(
            id,
            Material {
                name: name.into(),
                asset: None,
                tile_size: None,
                fidelity: Fidelity::Proxy,
                proxy: Default::default(),
                transparency: None,
                properties: Properties::new(),
            },
        );
    }
    doc.element_types.insert(
        SAW_TYPE,
        ElementType {
            name: "Band saw".into(),
            declared_dimensions: DeclaredDimensions {
                width: l(30 * IN),
                depth: l(26 * IN),
                height: l(68 * IN),
                authority: Authority::ProposedDefault,
            },
            fidelity: Fidelity::Proxy,
            model: None,
            properties: Properties::new(),
            source: String::new(),
            license: String::new(),
        },
    );
    let label = doc.labels.allocate("EQ").unwrap_or_else(|_| unreachable!());
    doc.occurrences.insert(
        SAW,
        Occurrence {
            label,
            name: None,
            storey: STOREY,
            element_type: SAW_TYPE,
            placement: Placement::Floor {
                x: user(60 * IN),
                y: user(36 * IN),
                rotation: turns(0),
                elevation: user(0),
            },
            clearance: Clearance {
                front: user(0),
                back: user(0),
                left: user(0),
                right: user(0),
            },
            fixed: false,
            overlap_allowed: false,
            light: None,
            center: Point {
                x: l(60 * IN),
                y: l(36 * IN),
            },
        },
    );
    for (id, name) in [(EVENING, "Evening"), (DAY, "Day")] {
        doc.lighting_presets.insert(
            id,
            LightingPreset {
                name: name.into(),
                entries: Vec::new(),
            },
        );
    }
    doc.variant_slots.insert(
        SLOT,
        VariantSlot {
            owner: SAW,
            kind: VariantKind::Material,
            face: None,
            options: vec![STUD, OAK],
            selected: STUD,
        },
    );
    doc.assets.insert(
        SCAN_IMAGE,
        Asset {
            content_hash: scan_hash(),
            source_url: None,
            license: "client-provided".into(),
            fidelity: Fidelity::Proxy,
            converter_log: Vec::new(),
            license_class: LicenseClass::Unknown,
            license_override_note: None,
            may_package: None,
            provenance: AssetProvenance::default(),
            kind: Default::default(),
            maps: Default::default(),
        },
    );
    doc.underlays.insert(
        SCAN,
        Underlay {
            name: "Paper plan".into(),
            storey: STOREY,
            image: SCAN_IMAGE,
            calibration: pixels((0, 0), (100, 0), 120 * IN),
            origin: Point { x: l(0), y: l(0) },
            heading: Millidegrees::of_direction(Direction::PosX),
            check: None,
        },
    );
    doc.spaces.insert(
        SHOP,
        Space {
            storey: STOREY,
            name: "Shop".into(),
            seed: Point {
                x: l(60 * IN),
                y: l(36 * IN),
            },
            boundary: Vec::new(),
            finishes: Finishes {
                floor: None,
                walls: None,
                ceiling: None,
            },
        },
    );
    doc.slabs.insert(
        FLOOR,
        crate::document::Slab {
            storey: STOREY,
            boundary: ceiling_outline(),
            thickness: prop(4 * IN),
            elevation: user(0),
            material: None,
        },
    );
    doc.ceilings.insert(
        LID,
        crate::document::Ceiling {
            storey: STOREY,
            boundary: ceiling_outline(),
            thickness: prop(IN / 2),
            elevation: Some(prop(96 * IN)),
            material: None,
        },
    );
    doc.roofs.insert(
        ROOF,
        crate::document::Roof {
            storey: STOREY,
            footprint: ceiling_outline(),
            slope_direction: Sourced {
                value: Direction::PosY,
                source: Source::UserStated,
            },
            high_edge_height: prop(108 * IN),
            // Already derived (3:12 over an 8 ft run is 2 ft), so that
            // committing derives nothing.
            low_edge_height: Some(Sourced {
                value: l(84 * IN),
                source: Source::Derived,
            }),
            pitch: Some(Sourced {
                value: Pitch { rise: 3, run: 12 },
                source: Source::Proposed,
            }),
            ledger: None,
            overhang: crate::document::Overhang {
                pos_x: prop(12 * IN),
                neg_x: prop(12 * IN),
                pos_y: prop(12 * IN),
                neg_y: prop(12 * IN),
            },
            thickness: prop(6 * IN),
            fascia_depth: prop(6 * IN),
            material_slots: BTreeMap::new(),
        },
    );
    table_d::second_type(&mut doc);
    (doc, walls, constraints, window)
}

/// Renders `action` against `doc` and the document it gives (or `doc`
/// itself for a command that cannot apply yet).
fn echo(doc: &Document, action: Action) -> (String, Command, Document) {
    let c = cmd(1, action);
    let after = apply(doc, &c).unwrap_or_else(|_| doc.clone());
    (render(doc, &after, &c), c, after)
}

/// Every `kind` the command schema lists.
fn all_kinds() -> BTreeSet<String> {
    let schema = serde_json::to_value(schemars::schema_for!(Action)).unwrap_or_default();
    let mut kinds = BTreeSet::new();
    for branch in schema["oneOf"].as_array().into_iter().flatten() {
        let kind = &branch["properties"]["kind"];
        for k in kind["enum"]
            .as_array()
            .into_iter()
            .flatten()
            .chain([&kind["const"]])
        {
            if let Some(k) = k.as_str() {
                kinds.insert(k.to_string());
            }
        }
    }
    kinds
}

/// Every substring of `json` shaped like a UUID (8-4-4-4-12 hex digits).
fn uuids(json: &str) -> BTreeSet<String> {
    let b = json.as_bytes();
    let mut out = BTreeSet::new();
    for s in b.windows(36) {
        let shaped = s.iter().enumerate().all(|(i, c)| match i {
            8 | 13 | 18 | 23 => *c == b'-',
            _ => c.is_ascii_hexdigit(),
        });
        if shaped {
            out.insert(String::from_utf8_lossy(s).into_owned());
        }
    }
    out
}

fn ceiling_outline() -> Boundary {
    Boundary::Explicit {
        points: [(0, 0), (120, 0), (120, 96), (0, 96)]
            .iter()
            .map(|(x, y)| Point {
                x: l(x * IN),
                y: l(y * IN),
            })
            .collect(),
    }
}

mod asset_import;
mod table_a;
mod table_b;
mod table_c;
mod table_d;

use table_a::table;
use table_b::table_b;
use table_c::table_c;

/// Done when: a table test covers one rendering per command kind, and
/// the text uses labels, never ids, where a label exists.
#[test]
fn one_rendering_per_command_kind() {
    let (mut doc, walls, constraints, window) = labeled_chain();
    // A hinged door beside the window, for the swing row. Only this test
    // has it: other tests that use the chain list what a wall holds.
    if let Some(window) = doc.openings.get(&window).cloned() {
        doc.openings.insert(
            DOOR,
            Opening {
                kind: OpeningKind::Door,
                host: walls[0],
                style: Some(OpeningStyle::Hinged {
                    hinge: prop_value(HostEnd::NodeA),
                    swing_to: prop_value(WallSide::Left),
                    swing_angle: prop_value(90),
                }),
                ..window
            },
        );
    }
    let mut rows = table(walls, constraints, window);
    rows.extend(table_b(walls, constraints));
    rows.extend(table_c(walls, window));
    rows.extend(table_d::table_d(&mut doc));
    let covered: BTreeSet<String> = rows.iter().map(|(a, _)| a.kind().to_string()).collect();
    assert_eq!(covered, all_kinds());
    assert_eq!(covered.len(), 51);
    for (action, expected) in rows {
        let (text, c, after) = echo(&doc, action);
        assert_eq!(text, expected, "{}", c.action.kind());
        // No id of either document or of the command appears in the text.
        let mut ids = uuids(&to_canonical_json(&doc).unwrap_or_default());
        ids.extend(uuids(&to_canonical_json(&after).unwrap_or_default()));
        ids.extend(uuids(&to_canonical_json(&c).unwrap_or_default()));
        assert!(ids.len() > 20, "{}", ids.len());
        for id in ids {
            assert!(!text.contains(&id), "{text} contains {id}");
        }
    }
}

/// Unlabeled things are described; a reference cycle cannot recurse forever.
#[test]
fn unlabeled_entities_are_described() {
    let (mut doc, _, [c1, _, _], window) = labeled_chain();
    let n = Names {
        before: &doc,
        after: &doc,
    };
    assert_eq!(
        n.entity(c1, 0),
        r#"the distance from datum "West" to W-001 center along X"#
    );
    assert_eq!(
        n.entity(window, 0),
        r#"the window in W-003 at 2'-0" from node at (24'-0", 0'-0")"#
    );
    assert_eq!(n.entity(SLOT, 0), "the material slot of EQ-001");
    assert_eq!(n.entity(uid(99, 99), 0), "an unknown entity");
    let looped = uid(3, 50);
    doc.constraints.insert(
        looped,
        Constraint {
            kind: ConstraintKind::Equal {
                first: looped,
                second: c1,
            },
            status: ConstraintStatus::Driving,
            source: Source::UserStated,
            provenance: None,
        },
    );
    let n = Names {
        before: &doc,
        after: &doc,
    };
    assert!(n.entity(looped, 0).contains("another entity"));
}

/// The app names a constraint, committed or only proposed, in the echo's
/// words (T-203).
#[test]
fn a_constraint_is_described_as_the_echo_names_it() {
    let (doc, _, [c1, _, _], _) = labeled_chain();
    let kind = doc
        .constraints
        .get(&c1)
        .map(|c| c.kind.clone())
        .unwrap_or_else(|| unreachable!());
    assert_eq!(
        describe_constraint(&doc, &kind),
        r#"the distance from datum "West" to W-001 center along X"#
    );
}

/// One reference of a constraint is named alone, as inside the
/// constraint's own sentence (T-226).
#[test]
fn a_reference_is_described_alone_as_the_echo_names_it() {
    let (doc, _, [c1, _, _], _) = labeled_chain();
    let ConstraintKind::Distance { a, b, .. } = doc
        .constraints
        .get(&c1)
        .map(|c| c.kind.clone())
        .unwrap_or_else(|| unreachable!())
    else {
        unreachable!()
    };
    assert_eq!(describe_reference(&doc, &a), r#"datum "West""#);
    assert_eq!(describe_reference(&doc, &b), "W-001 center");
}

/// Off-grid lengths keep their leading ~ (CLAUDE.md).
#[test]
fn off_grid_values_show_the_tilde() {
    let (doc, _, [_, c2, _], _) = labeled_chain();
    let (text, _, _) = echo(
        &doc,
        Action::SetConstraintValue(SetConstraintValue {
            target: DimensionTarget::Constraint { constraint: c2 },
            value: l(108 * IN + 1),
            status: None,
            source: None,
        }),
    );
    assert_eq!(
        text,
        r#"Set the distance from W-001 center to W-002 center along X from 8'-0" to ~9'-0""#
    );
}
