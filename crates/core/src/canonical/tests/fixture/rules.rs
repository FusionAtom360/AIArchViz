//! The constraints, features, roof, underlay and bookmark of the fixture.

use super::*;

pub(super) fn rules_roof_and_views(doc: &mut Document) {
    let storey = id("storey", 1);
    let (na, nb) = (id("node", 1), id("node", 2));
    let (gyp, paint) = (id("material", 1), id("material", 3));
    let wall = id("wall", 1);
    let door = id("opening", 1);
    let room = id("space", 1);
    let photo = id("asset", 1);
    let bench = id("occurrence", 1);

    let d1 = id("constraint", 1);
    let d2 = id("constraint", 2);
    doc.constraints.insert(
        d1,
        Constraint {
            kind: ConstraintKind::Distance {
                a: Reference::Datum {
                    datum: id("datum", 1),
                },
                b: Reference::WallFace {
                    wall,
                    side: WallSide::Left,
                    boundary: 0,
                },
                axis: Axis::Y,
                value: len(0),
                tolerance: None,
            },
            status: ConstraintStatus::Driving,
            source: Source::UserStated,
            provenance: None,
        },
    );
    doc.constraints.insert(
        d2,
        Constraint {
            kind: ConstraintKind::Distance {
                a: Reference::Node { node: na },
                b: Reference::Node { node: nb },
                axis: Axis::X,
                value: len(20 * FT),
                tolerance: Some(len(IN / 4)),
            },
            status: ConstraintStatus::Driving,
            source: Source::Measured,
            provenance: Some(Provenance::Transcribed),
        },
    );
    doc.constraints.insert(
        id("constraint", 3),
        Constraint {
            kind: ConstraintKind::Equal {
                first: d1,
                second: d2,
            },
            status: ConstraintStatus::Reference,
            source: Source::Proposed,
            provenance: None,
        },
    );
    doc.constraints.insert(
        id("constraint", 4),
        Constraint {
            kind: ConstraintKind::Align {
                a: Reference::ItemCenter { item: bench },
                b: Reference::WallCenter { wall },
                axis: Axis::X,
            },
            status: ConstraintStatus::Driving,
            source: Source::UserStated,
            provenance: None,
        },
    );
    doc.constraints.insert(
        id("constraint", 5),
        Constraint {
            kind: ConstraintKind::Fixed {
                reference: Reference::ItemEdge {
                    item: bench,
                    side: ItemSide::Back,
                },
                axis: Axis::Y,
                value: len(IN),
            },
            status: ConstraintStatus::Driving,
            source: Source::UserStated,
            provenance: None,
        },
    );
    doc.constraints.insert(
        id("constraint", 6),
        Constraint {
            kind: ConstraintKind::MinClearance {
                object: bench,
                other: wall,
                value: len(36 * IN),
            },
            status: ConstraintStatus::Driving,
            source: Source::UserStated,
            provenance: None,
        },
    );
    doc.features.insert(
        id("feature", 1),
        Feature {
            operator: "baseboard".into(),
            version: 1,
            parameters: BTreeMap::from([("height".into(), PropertyValue::Length(len(4 * IN)))]),
            targets: vec![wall],
            children: vec![Uuid::derive(wall, "baseboard", "left:0")],
            proposed: vec!["thickness".into()],
        },
    );
    doc.coverings.insert(
        Uuid::derive(wall, "baseboard", "left:0"),
        Covering {
            feature: id("feature", 1),
            kind: CoveringKind::Baseboard,
            storey,
            host: CoveringHost::Wall {
                wall,
                side: WallSide::Left,
                face: len(IN),
                start: len(0),
                end: len(10 * FT),
            },
            bottom: len(0),
            height: len(4 * IN),
            thickness: len(3 * IN / 4),
            material: None,
        },
    );
    doc.variant_slots.insert(
        id("variant_slot", 1),
        VariantSlot {
            owner: wall,
            kind: VariantKind::Material,
            face: Some(WallSide::Left),
            options: vec![paint, gyp],
            selected: paint,
        },
    );
    doc.roofs.insert(
        id("roof", 1),
        Roof {
            storey,
            footprint: Boundary::FromSpace { space: room },
            slope_direction: src(Direction::PosY, Source::Derived),
            high_edge_height: user(10 * FT),
            low_edge_height: Some(src(len(7 * FT), Source::Derived)),
            pitch: Some(src(Pitch { rise: 3, run: 12 }, Source::UserStated)),
            ledger: Some(Reference::WallFace {
                wall,
                side: WallSide::Left,
                boundary: 0,
            }),
            overhang: Overhang {
                pos_x: proposed(12 * IN),
                neg_x: proposed(12 * IN),
                pos_y: proposed(18 * IN),
                neg_y: proposed(0),
            },
            thickness: proposed(8 * IN),
            fascia_depth: proposed(6 * IN),
            material_slots: BTreeMap::from([("roofing".into(), paint)]),
        },
    );
    doc.underlays.insert(
        id("underlay", 1),
        Underlay {
            name: "Paper plan scan".into(),
            storey,
            image: photo,
            calibration: KnownDistance {
                pixel_a: PixelPoint { x: 120, y: 88 },
                pixel_b: PixelPoint { x: 2520, y: 88 },
                distance: src(len(20 * FT), Source::Measured),
            },
            origin: Point {
                x: len(0),
                y: len(0),
            },
            heading: heading(0),
            check: Some(CalibrationCheck {
                known: KnownDistance {
                    pixel_a: PixelPoint { x: 120, y: 88 },
                    pixel_b: PixelPoint { x: 120, y: 1528 },
                    distance: src(len(12 * FT), Source::Measured),
                },
                residual: len(-IN / 8),
            }),
        },
    );
    let start = id("camera_bookmark", 1);
    doc.camera_bookmarks.insert(
        start,
        CameraBookmark {
            name: "Front door".into(),
            storey,
            position: Point {
                x: len(5 * FT),
                y: len(-2 * FT),
            },
            eye_height: proposed(5 * FT + 4 * IN),
            heading: heading(90_000),
        },
    );
    doc.default_walk_start = Some(start);
    doc.acknowledged.insert(ViolationKey {
        kind: ViolationKind::OpeningOutsideHost,
        entities: vec![door],
    });
}
