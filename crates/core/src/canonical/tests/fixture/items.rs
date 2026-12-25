//! The space, the assets, the element types and the occurrences of the fixture.

use super::*;

pub(super) fn space_assets_and_items(doc: &mut Document, labels: &mut LabelAllocator) {
    let mut label = |p: &str| labels.allocate(p).unwrap_or_else(|_| unreachable!());
    let storey = id("storey", 1);
    let wall = id("wall", 1);
    let door = id("opening", 1);
    let paint = id("material", 3);
    let half_inch = IN / 2;

    let room = id("space", 1);
    let rect = vec![
        Point {
            x: len(0),
            y: len(0),
        },
        Point {
            x: len(20 * FT),
            y: len(0),
        },
        Point {
            x: len(20 * FT),
            y: len(12 * FT),
        },
        Point {
            x: len(0),
            y: len(12 * FT),
        },
    ];
    doc.spaces.insert(
        room,
        Space {
            storey,
            name: "Shop floor".into(),
            seed: Point {
                x: len(10 * FT),
                y: len(6 * FT),
            },
            boundary: rect.clone(),
            finishes: Finishes {
                floor: None,
                walls: Some(paint),
                ceiling: None,
            },
        },
    );
    doc.slabs.insert(
        id("slab", 1),
        Slab {
            storey,
            boundary: Boundary::FromSpace { space: room },
            thickness: proposed(4 * IN),
            elevation: user(0),
            material: None,
        },
    );
    doc.ceilings.insert(
        id("ceiling", 1),
        Ceiling {
            storey,
            boundary: Boundary::Explicit { points: rect },
            thickness: proposed(half_inch),
            elevation: None,
            material: None,
        },
    );

    let photo = id("asset", 1);
    let ies = id("asset", 2);
    doc.assets.insert(
        photo,
        Asset {
            content_hash: hash('a'),
            source_url: None,
            license: "client-provided".into(),
            fidelity: Fidelity::Proxy,
            converter_log: vec![],
            license_class: LicenseClass::Unknown,
            license_override_note: None,
            may_package: None,
            provenance: AssetProvenance::default(),
            kind: AssetKind::Model,
            maps: BTreeMap::new(),
        },
    );
    let maps: BTreeMap<MapKind, TextureMap> = [
        (MapKind::BaseColor, 'c', ColorSpace::Srgb),
        (MapKind::Normal, 'd', ColorSpace::Linear),
    ]
    .into_iter()
    .map(|(kind, h, color_space)| {
        (
            kind,
            TextureMap {
                content_hash: hash(h),
                width_px: 1024,
                height_px: 512,
                color_space,
            },
        )
    })
    .collect();
    doc.assets.insert(
        id("asset", 3),
        Asset {
            content_hash: crate::asset::texture_set_hash(&maps),
            source_url: None,
            license: "CC0-1.0".into(),
            fidelity: Fidelity::Library,
            converter_log: vec![],
            license_class: LicenseClass::PublicDomainCc0,
            license_override_note: None,
            may_package: Some(true),
            provenance: AssetProvenance::default(),
            kind: AssetKind::TextureSet,
            maps,
        },
    );
    doc.assets.insert(
        ies,
        Asset {
            content_hash: hash('b'),
            source_url: Some("https://example.com/fixtures/shop-light.ies".into()),
            license: "CC0-1.0".into(),
            fidelity: Fidelity::Exact,
            converter_log: vec!["validated: 1 photometric web".into()],
            license_class: LicenseClass::PublicDomainCc0,
            license_override_note: None,
            may_package: Some(true),
            provenance: AssetProvenance {
                source_urls: vec!["https://example.com/fixtures/shop-light.ies".into()],
                generator: None,
                seed: None,
                input_hash: None,
            },
            kind: AssetKind::Model,
            maps: BTreeMap::new(),
        },
    );
    let bench_type = id("element_type", 1);
    let light_type = id("element_type", 2);
    doc.element_types.insert(
        bench_type,
        ElementType {
            name: "Workbench 72 x 30".into(),
            declared_dimensions: DeclaredDimensions {
                width: len(72 * IN),
                depth: len(30 * IN),
                height: len(34 * IN),
                authority: Authority::UserStatedExact,
            },
            fidelity: Fidelity::Proxy,
            model: None,
            properties: BTreeMap::from([(
                "top_thickness".into(),
                PropertyValue::Length(len(IN + IN / 2)),
            )]),
            source: "client tape measure".into(),
            license: "n/a".into(),
        },
    );
    doc.element_types.insert(
        light_type,
        ElementType {
            name: "LED shop light 4 ft".into(),
            declared_dimensions: DeclaredDimensions {
                width: len(48 * IN),
                depth: len(3 * IN),
                height: len(2 * IN),
                authority: Authority::ManufacturerSpec,
            },
            fidelity: Fidelity::Proxy,
            model: None,
            properties: BTreeMap::new(),
            source: "https://example.com/spec-sheet".into(),
            license: "n/a".into(),
        },
    );
    let bench = id("occurrence", 1);
    let clearance = |front| Clearance {
        front: proposed(front),
        back: proposed(0),
        left: proposed(0),
        right: proposed(0),
    };
    doc.occurrences.insert(
        bench,
        Occurrence {
            label: label("EQ"),
            name: None,
            storey,
            element_type: bench_type,
            placement: Placement::Floor {
                x: src(len(10 * FT), Source::Derived),
                y: src(len(2 * FT), Source::Derived),
                rotation: quarter(2),
                elevation: user(0),
            },
            clearance: clearance(36 * IN),
            fixed: false,
            overlap_allowed: false,
            center: Point {
                x: len(10 * FT),
                y: len(2 * FT),
            },
            light: None,
        },
    );
    doc.occurrences.insert(
        id("occurrence", 2),
        Occurrence {
            label: label("L"),
            name: None,
            storey,
            element_type: light_type,
            placement: Placement::CeilingMounted {
                x: user(10 * FT),
                y: user(6 * FT),
                rotation: Default::default(),
            },
            clearance: clearance(0),
            fixed: false,
            overlap_allowed: false,
            center: Point {
                x: len(10 * FT),
                y: len(6 * FT),
            },
            light: Some(Light {
                kind: LightKind::Rect,
                lumens: src(5000, Source::Imported),
                kelvin: src(4000, Source::Imported),
                cone: None,
                ies: Some(ies),
            }),
        },
    );
    doc.occurrences.insert(
        id("occurrence", 3),
        Occurrence {
            label: label("EQ"),
            name: None,
            storey,
            element_type: bench_type,
            placement: Placement::WallMounted {
                wall,
                side: WallSide::Left,
                reference: Reference::OpeningEdge {
                    opening: door,
                    edge: OpeningEdge::End,
                },
                offset: user(2 * FT),
                elevation: user(4 * FT),
            },
            clearance: clearance(0),
            fixed: true,
            overlap_allowed: false,
            center: Point {
                // 2 ft past the door's end edge (4 ft + 3 ft); back on the
                // left face (2 1/4 in), half the 30 in depth out from it.
                x: len(9 * FT),
                y: len(IN / 2 + (3 * IN + IN / 2) / 2 + 15 * IN),
            },
            light: None,
        },
    );
}
